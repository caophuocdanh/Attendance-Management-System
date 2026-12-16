pub mod hr;
pub mod reports;
pub mod timesheets;

use anyhow::{anyhow, Result};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use shared_types::{
    AutomationScheduleDto, BackupRecordDto, CreateDeviceRequest, DeviceDto, LogCategory, LogLevel,
    NotificationDto, NotificationsListResponse, RawLogInput, Role, SystemLogDto, SystemSettingsDto,
    UpdateDeviceRequest, UserProfile,
};
use sqlx::{postgres::PgPoolOptions, sqlite::SqlitePoolOptions, PgPool, Row, SqlitePool};
use std::path::Path;
use uuid::Uuid;

/// Cấu hình kết nối Database (SQLite hoặc PostgreSQL).
#[derive(Debug, Clone)]
pub enum DbConfig {
    Sqlite { url: String },
    Postgres { url: String },
}

/// Pool trừu tượng hỗ trợ kép SQLite và PostgreSQL.
#[derive(Clone)]
pub enum DbPool {
    Sqlite(SqlitePool),
    Postgres(PgPool),
}

#[derive(Debug, Clone)]
pub struct UserRecord {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub full_name: String,
    pub role: Role,
    pub managed_department_id: Option<String>,
    pub is_active: bool,
}

impl From<UserRecord> for UserProfile {
    fn from(u: UserRecord) -> Self {
        Self {
            id: u.id,
            username: u.username,
            full_name: u.full_name,
            role: u.role,
            managed_department_id: u.managed_department_id,
            is_active: u.is_active,
        }
    }
}

/// Hash mật khẩu bằng Argon2id.
pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow!("Lỗi hash mật khẩu: {}", e))?;
    Ok(hash.to_string())
}

/// Xác minh mật khẩu Argon2id.
pub fn verify_password(password: &str, password_hash: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(password_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}

/// Hash token (SHA-256) trước khi lưu vào DB.
pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

/// Sinh chuỗi bí mật ngẫu nhiên 32 bytes (64 ký tự hex) cho JWT.
pub fn generate_random_secret() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub const DEFAULT_SHIFT_ID: &str = "default-shift";

impl DbPool {
    /// Khởi tạo kết nối và chạy migration theo loại DB.
    pub async fn connect(config: &DbConfig, migrations_root: &Path) -> Result<Self> {
        match config {
            DbConfig::Sqlite { url } => {
                let pool = init_sqlite_pool(url, &migrations_root.join("sqlite")).await?;
                let db = DbPool::Sqlite(pool);
                db.seed_defaults().await?;
                Ok(db)
            }
            DbConfig::Postgres { url } => {
                let pool = PgPoolOptions::new().max_connections(20).connect(url).await?;
                let migrator = sqlx::migrate::Migrator::new(migrations_root.join("postgres")).await?;
                migrator.run(&pool).await?;
                let db = DbPool::Postgres(pool);
                db.seed_defaults().await?;
                Ok(db)
            }
        }
    }

    /// Kiểm tra sức khỏe kết nối DB.
    pub async fn ping(&self) -> bool {
        match self {
            DbPool::Sqlite(p) => sqlx::query_scalar::<_, i64>("SELECT 1").fetch_one(p).await.is_ok(),
            DbPool::Postgres(p) => sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(p).await.is_ok(),
        }
    }

    /// Seed tài khoản Admin mặc định và cấu hình hệ thống nếu DB còn trống.
    pub async fn seed_defaults(&self) -> Result<()> {
        let admin_exists = self.find_user_by_username("admin").await?.is_some();
        if !admin_exists {
            let hash = hash_password("admin123")?;
            self.create_user("admin", &hash, "Quản trị viên Hệ thống", Role::Admin, None)
                .await?;
            tracing::info!("Đã tạo tài khoản Admin mặc định (admin / admin123)");
        }

        if self.get_settings().await?.is_none() {
            self.save_settings(&SystemSettingsDto::default(), None).await?;
        }

        self.ensure_default_shift_and_assign().await?;
        Ok(())
    }

    pub async fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        full_name: &str,
        role: Role,
        managed_department_id: Option<&str>,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO users (id, username, password_hash, full_name, role, managed_department_id, is_active) VALUES (?, ?, ?, ?, ?, ?, 1)",
                )
                .bind(&id)
                .bind(username)
                .bind(password_hash)
                .bind(full_name)
                .bind(role.as_str())
                .bind(managed_department_id)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO users (id, username, password_hash, full_name, role, managed_department_id, is_active) VALUES ($1, $2, $3, $4, $5, $6, TRUE)",
                )
                .bind(&id)
                .bind(username)
                .bind(password_hash)
                .bind(full_name)
                .bind(role.as_str())
                .bind(managed_department_id)
                .execute(p)
                .await?;
            }
        }
        Ok(id)
    }

    pub async fn find_user_by_username(&self, username: &str) -> Result<Option<UserRecord>> {
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT id, username, password_hash, full_name, role, managed_department_id, is_active FROM users WHERE username = ?",
                )
                .bind(username)
                .fetch_optional(p)
                .await?;
                Ok(row.map(|r| UserRecord {
                    id: r.get("id"),
                    username: r.get("username"),
                    password_hash: r.get("password_hash"),
                    full_name: r.get("full_name"),
                    role: Role::from_str(r.get("role")).unwrap_or(Role::Hr),
                    managed_department_id: r.get("managed_department_id"),
                    is_active: r.get::<i64, _>("is_active") != 0,
                }))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT id, username, password_hash, full_name, role, managed_department_id, is_active FROM users WHERE username = $1",
                )
                .bind(username)
                .fetch_optional(p)
                .await?;
                Ok(row.map(|r| UserRecord {
                    id: r.get("id"),
                    username: r.get("username"),
                    password_hash: r.get("password_hash"),
                    full_name: r.get("full_name"),
                    role: Role::from_str(r.get("role")).unwrap_or(Role::Hr),
                    managed_department_id: r.get("managed_department_id"),
                    is_active: r.get("is_active"),
                }))
            }
        }
    }

    pub async fn find_user_by_id(&self, id: &str) -> Result<Option<UserRecord>> {
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT id, username, password_hash, full_name, role, managed_department_id, is_active FROM users WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.map(|r| UserRecord {
                    id: r.get("id"),
                    username: r.get("username"),
                    password_hash: r.get("password_hash"),
                    full_name: r.get("full_name"),
                    role: Role::from_str(r.get("role")).unwrap_or(Role::Hr),
                    managed_department_id: r.get("managed_department_id"),
                    is_active: r.get::<i64, _>("is_active") != 0,
                }))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT id, username, password_hash, full_name, role, managed_department_id, is_active FROM users WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.map(|r| UserRecord {
                    id: r.get("id"),
                    username: r.get("username"),
                    password_hash: r.get("password_hash"),
                    full_name: r.get("full_name"),
                    role: Role::from_str(r.get("role")).unwrap_or(Role::Hr),
                    managed_department_id: r.get("managed_department_id"),
                    is_active: r.get("is_active"),
                }))
            }
        }
    }

    pub async fn update_last_login(&self, user_id: &str) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query("UPDATE users SET last_login_at = datetime('now') WHERE id = ?")
                    .bind(user_id)
                    .execute(p)
                    .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query("UPDATE users SET last_login_at = NOW() WHERE id = $1")
                    .bind(user_id)
                    .execute(p)
                    .await?;
            }
        }
        Ok(())
    }

    pub async fn update_user_password(&self, username: &str, new_password_hash: &str) -> Result<bool> {
        let affected = match self {
            DbPool::Sqlite(p) => {
                sqlx::query("UPDATE users SET password_hash = ?, updated_at = datetime('now') WHERE username = ?")
                    .bind(new_password_hash)
                    .bind(username)
                    .execute(p)
                    .await?
                    .rows_affected()
            }
            DbPool::Postgres(p) => {
                sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE username = $2")
                    .bind(new_password_hash)
                    .bind(username)
                    .execute(p)
                    .await?
                    .rows_affected()
            }
        };
        Ok(affected > 0)
    }

    pub async fn list_users(&self) -> Result<Vec<UserProfile>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT id, username, full_name, role, managed_department_id, is_active FROM users ORDER BY username ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| UserProfile {
                        id: r.get("id"),
                        username: r.get("username"),
                        full_name: r.get("full_name"),
                        role: Role::from_str(r.get::<String, _>("role").as_str()).unwrap_or(Role::Manager),
                        managed_department_id: r.get("managed_department_id"),
                        is_active: r.get::<i64, _>("is_active") != 0,
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT id, username, full_name, role, managed_department_id, is_active FROM users ORDER BY username ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| UserProfile {
                        id: r.get("id"),
                        username: r.get("username"),
                        full_name: r.get("full_name"),
                        role: Role::from_str(r.get::<String, _>("role").as_str()).unwrap_or(Role::Manager),
                        managed_department_id: r.get("managed_department_id"),
                        is_active: r.get("is_active"),
                    })
                    .collect())
            }
        }
    }

    pub async fn update_user(
        &self,
        id: &str,
        full_name: &str,
        role: Role,
        managed_department_id: Option<&str>,
        is_active: bool,
    ) -> Result<bool> {
        let affected = match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "UPDATE users SET full_name = ?, role = ?, managed_department_id = ?, is_active = ?, updated_at = datetime('now') WHERE id = ?",
                )
                .bind(full_name)
                .bind(role.as_str())
                .bind(managed_department_id)
                .bind(if is_active { 1i64 } else { 0i64 })
                .bind(id)
                .execute(p)
                .await?
                .rows_affected()
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "UPDATE users SET full_name = $1, role = $2, managed_department_id = $3, is_active = $4, updated_at = NOW() WHERE id = $5",
                )
                .bind(full_name)
                .bind(role.as_str())
                .bind(managed_department_id)
                .bind(is_active)
                .bind(id)
                .execute(p)
                .await?
                .rows_affected()
            }
        };
        Ok(affected > 0)
    }

    pub async fn update_user_password_by_id(&self, id: &str, new_password_hash: &str) -> Result<bool> {
        let affected = match self {
            DbPool::Sqlite(p) => {
                sqlx::query("UPDATE users SET password_hash = ?, updated_at = datetime('now') WHERE id = ?")
                    .bind(new_password_hash)
                    .bind(id)
                    .execute(p)
                    .await?
                    .rows_affected()
            }
            DbPool::Postgres(p) => {
                sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
                    .bind(new_password_hash)
                    .bind(id)
                    .execute(p)
                    .await?
                    .rows_affected()
            }
        };
        Ok(affected > 0)
    }

    pub async fn store_refresh_token(
        &self,
        user_id: &str,
        raw_token: &str,
        expires_at: DateTime<Utc>,
        ip_address: Option<&str>,
    ) -> Result<()> {
        let id = Uuid::new_v4().to_string();
        let token_hash = hash_token(raw_token);
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at, ip_address) VALUES (?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(user_id)
                .bind(&token_hash)
                .bind(expires_at.to_rfc3339())
                .bind(ip_address)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at, ip_address) VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(&id)
                .bind(user_id)
                .bind(&token_hash)
                .bind(expires_at)
                .bind(ip_address)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn verify_and_rotate_refresh_token(&self, raw_token: &str) -> Result<Option<String>> {
        let token_hash = hash_token(raw_token);
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT id, user_id, expires_at, revoked_at FROM refresh_tokens WHERE token_hash = ?",
                )
                .bind(&token_hash)
                .fetch_optional(p)
                .await?;

                let Some(r) = row else { return Ok(None); };
                let revoked: Option<String> = r.get("revoked_at");
                if revoked.is_some() {
                    return Ok(None);
                }
                let expires_str: String = r.get("expires_at");
                let expires_at = DateTime::parse_from_rfc3339(&expires_str)?.with_timezone(&Utc);
                if expires_at < Utc::now() {
                    return Ok(None);
                }
                let id: String = r.get("id");
                let user_id: String = r.get("user_id");
                sqlx::query("UPDATE refresh_tokens SET revoked_at = datetime('now') WHERE id = ?")
                    .bind(&id)
                    .execute(p)
                    .await?;
                Ok(Some(user_id))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT id, user_id, expires_at, revoked_at FROM refresh_tokens WHERE token_hash = $1",
                )
                .bind(&token_hash)
                .fetch_optional(p)
                .await?;

                let Some(r) = row else { return Ok(None); };
                let revoked: Option<DateTime<Utc>> = r.get("revoked_at");
                if revoked.is_some() {
                    return Ok(None);
                }
                let expires_at: DateTime<Utc> = r.get("expires_at");
                if expires_at < Utc::now() {
                    return Ok(None);
                }
                let id: String = r.get("id");
                let user_id: String = r.get("user_id");
                sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE id = $1")
                    .bind(&id)
                    .execute(p)
                    .await?;
                Ok(Some(user_id))
            }
        }
    }

    pub async fn revoke_refresh_token(&self, raw_token: &str) -> Result<()> {
        let token_hash = hash_token(raw_token);
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query("UPDATE refresh_tokens SET revoked_at = datetime('now') WHERE token_hash = ?")
                    .bind(&token_hash)
                    .execute(p)
                    .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE token_hash = $1")
                    .bind(&token_hash)
                    .execute(p)
                    .await?;
            }
        }
        Ok(())
    }

    pub async fn insert_system_log(
        &self,
        category: LogCategory,
        level: LogLevel,
        actor_user_id: Option<&str>,
        ip_address: Option<&str>,
        device_id: Option<&str>,
        message: &str,
        details: Option<serde_json::Value>,
    ) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                let details_str = details.map(|v| v.to_string());
                sqlx::query(
                    "INSERT INTO system_logs (category, level, actor_user_id, ip_address, device_id, message, details_json) VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(category.as_str())
                .bind(level.as_str())
                .bind(actor_user_id)
                .bind(ip_address)
                .bind(device_id)
                .bind(message)
                .bind(details_str)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO system_logs (category, level, actor_user_id, ip_address, device_id, message, details_json) VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(category.as_str())
                .bind(level.as_str())
                .bind(actor_user_id)
                .bind(ip_address)
                .bind(device_id)
                .bind(message)
                .bind(details)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn query_system_logs(
        &self,
        allowed_categories: &[LogCategory],
        level_filter: Option<LogLevel>,
        device_id_filter: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<SystemLogDto>, u64)> {
        if allowed_categories.is_empty() {
            return Ok((vec![], 0));
        }

        let cats: Vec<String> = allowed_categories.iter().map(|c| c.as_str().to_string()).collect();
        let level_str = level_filter.map(|l| l.as_str().to_string());

        match self {
            DbPool::Sqlite(p) => {
                let placeholders = vec!["?"; cats.len()].join(",");
                let level_clause = if level_str.is_some() { " AND level = ?" } else { "" };
                let dev_clause = if device_id_filter.is_some() { " AND device_id = ?" } else { "" };
                let count_sql = format!(
                    "SELECT COUNT(*) FROM system_logs WHERE category IN ({}){}{}",
                    placeholders, level_clause, dev_clause
                );
                let mut count_q = sqlx::query_scalar::<_, i64>(&count_sql);
                for c in &cats {
                    count_q = count_q.bind(c);
                }
                if let Some(ref lvl) = level_str {
                    count_q = count_q.bind(lvl);
                }
                if let Some(did) = device_id_filter {
                    count_q = count_q.bind(did);
                }
                let total = count_q.fetch_one(p).await? as u64;

                let list_sql = format!(
                    "SELECT id, category, level, actor_user_id, ip_address, device_id, message, details_json, created_at FROM system_logs WHERE category IN ({}){}{} ORDER BY id DESC LIMIT ? OFFSET ?",
                    placeholders, level_clause, dev_clause
                );
                let mut list_q = sqlx::query(&list_sql);
                for c in &cats {
                    list_q = list_q.bind(c);
                }
                if let Some(ref lvl) = level_str {
                    list_q = list_q.bind(lvl);
                }
                if let Some(did) = device_id_filter {
                    list_q = list_q.bind(did);
                }
                list_q = list_q.bind(limit as i64).bind(offset as i64);

                let rows = list_q.fetch_all(p).await?;
                let items = rows
                    .into_iter()
                    .map(|r| {
                        let details_str: Option<String> = r.get("details_json");
                        SystemLogDto {
                            id: r.get("id"),
                            category: r.get("category"),
                            level: r.get("level"),
                            actor_user_id: r.get("actor_user_id"),
                            ip_address: r.get("ip_address"),
                            device_id: r.get("device_id"),
                            message: r.get("message"),
                            details_json: details_str.and_then(|s| serde_json::from_str(&s).ok()),
                            created_at: r.get("created_at"),
                        }
                    })
                    .collect();

                Ok((items, total))
            }
            DbPool::Postgres(p) => {
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM system_logs WHERE category = ANY($1) AND ($2::TEXT IS NULL OR level = $2) AND ($3::TEXT IS NULL OR device_id = $3)",
                )
                .bind(&cats)
                .bind(&level_str)
                .bind(device_id_filter)
                .fetch_one(p)
                .await?;

                let rows = sqlx::query(
                    "SELECT id, category, level, actor_user_id, ip_address, device_id, message, details_json, created_at::TEXT AS created_at FROM system_logs WHERE category = ANY($1) AND ($2::TEXT IS NULL OR level = $2) AND ($3::TEXT IS NULL OR device_id = $3) ORDER BY id DESC LIMIT $4 OFFSET $5",
                )
                .bind(&cats)
                .bind(&level_str)
                .bind(device_id_filter)
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(p)
                .await?;

                let items = rows
                    .into_iter()
                    .map(|r| SystemLogDto {
                        id: r.get("id"),
                        category: r.get("category"),
                        level: r.get("level"),
                        actor_user_id: r.get("actor_user_id"),
                        ip_address: r.get("ip_address"),
                        device_id: r.get("device_id"),
                        message: r.get("message"),
                        details_json: r.get("details_json"),
                        created_at: r.get("created_at"),
                    })
                    .collect();

                Ok((items, total as u64))
            }
        }
    }

    pub async fn get_settings(&self) -> Result<Option<SystemSettingsDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let row: Option<String> =
                    sqlx::query_scalar("SELECT value_json FROM settings WHERE key = 'system'")
                        .fetch_optional(p)
                        .await?;
                Ok(row.and_then(|s| serde_json::from_str(&s).ok()))
            }
            DbPool::Postgres(p) => {
                let row: Option<serde_json::Value> =
                    sqlx::query_scalar("SELECT value_json FROM settings WHERE key = 'system'")
                        .fetch_optional(p)
                        .await?;
                Ok(row.and_then(|v| serde_json::from_value(v).ok()))
            }
        }
    }

    pub async fn save_settings(
        &self,
        settings: &SystemSettingsDto,
        updated_by: Option<&str>,
    ) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                let json_str = serde_json::to_string(settings)?;
                sqlx::query(
                    "INSERT INTO settings (key, value_json, updated_by, updated_at) VALUES ('system', ?, ?, datetime('now'))
                     ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_by = excluded.updated_by, updated_at = datetime('now')",
                )
                .bind(json_str)
                .bind(updated_by)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let json_val = serde_json::to_value(settings)?;
                sqlx::query(
                    "INSERT INTO settings (key, value_json, updated_by, updated_at) VALUES ('system', $1, $2, NOW())
                     ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_by = excluded.updated_by, updated_at = NOW()",
                )
                .bind(json_val)
                .bind(updated_by)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn create_notification(
        &self,
        title: &str,
        message: &str,
        level: LogLevel,
        category: &str,
    ) -> Result<NotificationDto> {
        let id = Uuid::new_v4().to_string();
        let created_at = Utc::now().to_rfc3339();
        let level_str = match level {
            LogLevel::Info => "info",
            LogLevel::Warn => "warning",
            LogLevel::Error => "error",
        };
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO notifications (id, title, message, level, category, created_at) VALUES (?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(title)
                .bind(message)
                .bind(level_str)
                .bind(category)
                .bind(&created_at)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO notifications (id, title, message, level, category) VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(&id)
                .bind(title)
                .bind(message)
                .bind(level_str)
                .bind(category)
                .execute(p)
                .await?;
            }
        }
        Ok(NotificationDto {
            id,
            title: title.to_string(),
            message: message.to_string(),
            level: level_str.to_string(),
            category: category.to_string(),
            is_read: false,
            created_at,
        })
    }

    pub async fn list_notifications_for_user(
        &self,
        user_id: &str,
        limit: u32,
    ) -> Result<NotificationsListResponse> {
        match self {
            DbPool::Sqlite(p) => {
                let unread_count: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM notifications n WHERE NOT EXISTS (
                        SELECT 1 FROM notification_reads nr WHERE nr.notification_id = n.id AND nr.user_id = ?
                    )",
                )
                .bind(user_id)
                .fetch_one(p)
                .await?;

                let rows = sqlx::query(
                    "SELECT n.id, n.title, n.message, n.level, n.category, n.created_at,
                            CASE WHEN nr.user_id IS NOT NULL THEN 1 ELSE 0 END AS is_read
                     FROM notifications n
                     LEFT JOIN notification_reads nr ON nr.notification_id = n.id AND nr.user_id = ?
                     ORDER BY n.created_at DESC
                     LIMIT ?",
                )
                .bind(user_id)
                .bind(limit as i64)
                .fetch_all(p)
                .await?;

                let items = rows
                    .into_iter()
                    .map(|r| NotificationDto {
                        id: r.get("id"),
                        title: r.get("title"),
                        message: r.get("message"),
                        level: r.get("level"),
                        category: r.get("category"),
                        is_read: r.get::<i64, _>("is_read") != 0,
                        created_at: r.get("created_at"),
                    })
                    .collect();

                Ok(NotificationsListResponse {
                    unread_count: unread_count.max(0) as u64,
                    items,
                })
            }
            DbPool::Postgres(p) => {
                let unread_count: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM notifications n WHERE NOT EXISTS (
                        SELECT 1 FROM notification_reads nr WHERE nr.notification_id = n.id AND nr.user_id = $1
                    )",
                )
                .bind(user_id)
                .fetch_one(p)
                .await?;

                let rows = sqlx::query(
                    "SELECT n.id, n.title, n.message, n.level, n.category, n.created_at::TEXT AS created_at,
                            (nr.user_id IS NOT NULL) AS is_read
                     FROM notifications n
                     LEFT JOIN notification_reads nr ON nr.notification_id = n.id AND nr.user_id = $1
                     ORDER BY n.created_at DESC
                     LIMIT $2",
                )
                .bind(user_id)
                .bind(limit as i64)
                .fetch_all(p)
                .await?;

                let items = rows
                    .into_iter()
                    .map(|r| NotificationDto {
                        id: r.get("id"),
                        title: r.get("title"),
                        message: r.get("message"),
                        level: r.get("level"),
                        category: r.get("category"),
                        is_read: r.get("is_read"),
                        created_at: r.get("created_at"),
                    })
                    .collect();

                Ok(NotificationsListResponse {
                    unread_count: unread_count.max(0) as u64,
                    items,
                })
            }
        }
    }

    pub async fn mark_notifications_read(
        &self,
        user_id: &str,
        notification_ids: &[String],
        mark_all: bool,
    ) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                if mark_all {
                    sqlx::query(
                        "INSERT OR IGNORE INTO notification_reads (notification_id, user_id)
                         SELECT id, ? FROM notifications",
                    )
                    .bind(user_id)
                    .execute(p)
                    .await?;
                } else {
                    for nid in notification_ids {
                        sqlx::query(
                            "INSERT OR IGNORE INTO notification_reads (notification_id, user_id) VALUES (?, ?)",
                        )
                        .bind(nid)
                        .bind(user_id)
                        .execute(p)
                        .await?;
                    }
                }
            }
            DbPool::Postgres(p) => {
                if mark_all {
                    sqlx::query(
                        "INSERT INTO notification_reads (notification_id, user_id)
                         SELECT id, $1 FROM notifications
                         ON CONFLICT (notification_id, user_id) DO NOTHING",
                    )
                    .bind(user_id)
                    .execute(p)
                    .await?;
                } else {
                    for nid in notification_ids {
                        sqlx::query(
                            "INSERT INTO notification_reads (notification_id, user_id) VALUES ($1, $2)
                             ON CONFLICT (notification_id, user_id) DO NOTHING",
                        )
                        .bind(nid)
                        .bind(user_id)
                        .execute(p)
                        .await?;
                    }
                }
            }
        }
        Ok(())
    }

    // --- Devices (MCC) & Raw Logs ---

    pub async fn list_devices(&self) -> Result<Vec<DeviceDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes, status, last_sync_at, last_error, is_active FROM devices ORDER BY created_at DESC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows.iter().map(map_sqlite_device).collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes, status, last_sync_at::TEXT AS last_sync_at, last_error, is_active FROM devices ORDER BY created_at DESC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows.iter().map(map_pg_device).collect())
            }
        }
    }

    pub async fn get_device(&self, id: &str) -> Result<Option<DeviceDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes, status, last_sync_at, last_error, is_active FROM devices WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_sqlite_device))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes, status, last_sync_at::TEXT AS last_sync_at, last_error, is_active FROM devices WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_pg_device))
            }
        }
    }

    pub async fn get_device_by_serial(&self, sn: &str) -> Result<Option<DeviceDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes, status, last_sync_at, last_error, is_active FROM devices WHERE serial_number = ?",
                )
                .bind(sn)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_sqlite_device))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes, status, last_sync_at::TEXT AS last_sync_at, last_error, is_active FROM devices WHERE serial_number = $1",
                )
                .bind(sn)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_pg_device))
            }
        }
    }

    pub async fn create_device(&self, req: &CreateDeviceRequest) -> Result<DeviceDto> {
        let id = Uuid::new_v4().to_string();
        let auto_code = format!("MCC-{}", &id[..6].to_uppercase());
        let device_code = req
            .device_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&auto_code);
        let port = req.port.unwrap_or(4370);
        let offset = req.time_offset_minutes.unwrap_or(0);
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO devices (id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(device_code)
                .bind(&req.name)
                .bind(&req.serial_number)
                .bind(&req.ip_address)
                .bind(port)
                .bind(&req.mac_address)
                .bind(&req.driver_type)
                .bind(&req.comm_password)
                .bind(&req.location_area)
                .bind(offset)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO devices (id, device_code, name, serial_number, ip_address, port, mac_address, driver_type, comm_password, location_area, time_offset_minutes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                )
                .bind(&id)
                .bind(device_code)
                .bind(&req.name)
                .bind(&req.serial_number)
                .bind(&req.ip_address)
                .bind(port as i32)
                .bind(&req.mac_address)
                .bind(&req.driver_type)
                .bind(&req.comm_password)
                .bind(&req.location_area)
                .bind(offset as i32)
                .execute(p)
                .await?;
            }
        }
        self.get_device(&id)
            .await?
            .ok_or_else(|| anyhow!("Không thể đọc lại thiết bị vừa tạo"))
    }

    pub async fn update_device(&self, id: &str, req: &UpdateDeviceRequest) -> Result<Option<DeviceDto>> {
        let Some(cur) = self.get_device(id).await? else {
            return Ok(None);
        };
        let name = req.name.as_deref().unwrap_or(&cur.name);
        let sn = req.serial_number.as_ref().or(cur.serial_number.as_ref());
        let ip = req.ip_address.as_deref().unwrap_or(&cur.ip_address);
        let port = req.port.unwrap_or(cur.port);
        let mac = req.mac_address.as_ref().or(cur.mac_address.as_ref());
        let driver = req.driver_type.as_deref().unwrap_or(&cur.driver_type);
        let pass = req.comm_password.as_ref().or(cur.comm_password.as_ref());
        let area = req.location_area.as_ref().or(cur.location_area.as_ref());
        let offset = req.time_offset_minutes.unwrap_or(cur.time_offset_minutes);
        let active = req.is_active.unwrap_or(cur.is_active);

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "UPDATE devices SET name=?, serial_number=?, ip_address=?, port=?, mac_address=?, driver_type=?, comm_password=?, location_area=?, time_offset_minutes=?, is_active=?, updated_at=datetime('now') WHERE id=?",
                )
                .bind(name).bind(sn).bind(ip).bind(port).bind(mac).bind(driver).bind(pass).bind(area).bind(offset).bind(if active { 1 } else { 0 }).bind(id)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "UPDATE devices SET name=$1, serial_number=$2, ip_address=$3, port=$4, mac_address=$5, driver_type=$6, comm_password=$7, location_area=$8, time_offset_minutes=$9, is_active=$10, updated_at=NOW() WHERE id=$11",
                )
                .bind(name).bind(sn).bind(ip).bind(port as i32).bind(mac).bind(driver).bind(pass).bind(area).bind(offset as i32).bind(active).bind(id)
                .execute(p)
                .await?;
            }
        }
        self.get_device(id).await
    }

    pub async fn delete_device(&self, id: &str) -> Result<bool> {
        let rows = match self {
            DbPool::Sqlite(p) => sqlx::query("DELETE FROM devices WHERE id = ?").bind(id).execute(p).await?.rows_affected(),
            DbPool::Postgres(p) => sqlx::query("DELETE FROM devices WHERE id = $1").bind(id).execute(p).await?.rows_affected(),
        };
        Ok(rows > 0)
    }

    pub async fn update_device_status(
        &self,
        id: &str,
        status: &str,
        last_error: Option<&str>,
        synced_now: bool,
    ) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                if synced_now {
                    sqlx::query("UPDATE devices SET status=?, last_error=?, last_sync_at=datetime('now'), updated_at=datetime('now') WHERE id=?")
                        .bind(status).bind(last_error).bind(id).execute(p).await?;
                } else {
                    sqlx::query("UPDATE devices SET status=?, last_error=?, updated_at=datetime('now') WHERE id=?")
                        .bind(status).bind(last_error).bind(id).execute(p).await?;
                }
            }
            DbPool::Postgres(p) => {
                if synced_now {
                    sqlx::query("UPDATE devices SET status=$1, last_error=$2, last_sync_at=NOW(), updated_at=NOW() WHERE id=$3")
                        .bind(status).bind(last_error).bind(id).execute(p).await?;
                } else {
                    sqlx::query("UPDATE devices SET status=$1, last_error=$2, updated_at=NOW() WHERE id=$3")
                        .bind(status).bind(last_error).bind(id).execute(p).await?;
                }
            }
        }
        Ok(())
    }

    pub async fn insert_raw_logs_batch(
        &self,
        device_id: &str,
        logs: &[RawLogInput],
    ) -> Result<(u64, u64)> {
        if logs.is_empty() {
            return Ok((0, 0));
        }
        let mut added = 0u64;
        let mut skipped = 0u64;
        match self {
            DbPool::Sqlite(p) => {
                let mut tx = p.begin().await?;
                for log in logs {
                    let res = sqlx::query(
                        "INSERT OR IGNORE INTO raw_attendance_logs (device_id, enroll_id, punch_time, verify_mode, in_out_state) VALUES (?, ?, ?, ?, ?)",
                    )
                    .bind(device_id)
                    .bind(log.enroll_id)
                    .bind(&log.punch_time)
                    .bind(&log.verify_mode)
                    .bind(log.in_out_state)
                    .execute(&mut *tx)
                    .await?;
                    if res.rows_affected() > 0 {
                        added += 1;
                    } else {
                        skipped += 1;
                    }
                }
                tx.commit().await?;
            }
            DbPool::Postgres(p) => {
                let mut tx = p.begin().await?;
                for log in logs {
                    let punch_dt = DateTime::parse_from_rfc3339(&log.punch_time)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now());
                    let res = sqlx::query(
                        "INSERT INTO raw_attendance_logs (device_id, enroll_id, punch_time, verify_mode, in_out_state) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (device_id, enroll_id, punch_time) DO NOTHING",
                    )
                    .bind(device_id)
                    .bind(log.enroll_id as i32)
                    .bind(punch_dt)
                    .bind(&log.verify_mode)
                    .bind(log.in_out_state.map(|v| v as i32))
                    .execute(&mut *tx)
                    .await?;
                    if res.rows_affected() > 0 {
                        added += 1;
                    } else {
                        skipped += 1;
                    }
                }
                tx.commit().await?;
            }
        }
        Ok((added, skipped))
    }

    // --- Automation Schedules & Backups ---

    pub async fn get_automation_schedule(&self) -> Result<AutomationScheduleDto> {
        match self {
            DbPool::Sqlite(p) => {
                let row: Option<String> = sqlx::query_scalar(
                    "SELECT value_json FROM settings WHERE key = 'automation_schedule'",
                )
                .fetch_optional(p)
                .await?;
                Ok(row
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default())
            }
            DbPool::Postgres(p) => {
                let row: Option<serde_json::Value> = sqlx::query_scalar(
                    "SELECT value_json FROM settings WHERE key = 'automation_schedule'",
                )
                .fetch_optional(p)
                .await?;
                Ok(row
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default())
            }
        }
    }

    pub async fn save_automation_schedule(
        &self,
        schedule: &AutomationScheduleDto,
        updated_by: Option<&str>,
    ) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                let json_str = serde_json::to_string(schedule)?;
                sqlx::query(
                    "INSERT INTO settings (key, value_json, updated_by, updated_at) VALUES ('automation_schedule', ?, ?, datetime('now'))
                     ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_by = excluded.updated_by, updated_at = datetime('now')",
                )
                .bind(json_str)
                .bind(updated_by)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let json_val = serde_json::to_value(schedule)?;
                sqlx::query(
                    "INSERT INTO settings (key, value_json, updated_by, updated_at) VALUES ('automation_schedule', $1, $2, NOW())
                     ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_by = excluded.updated_by, updated_at = NOW()",
                )
                .bind(json_val)
                .bind(updated_by)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn list_backups(&self) -> Result<Vec<BackupRecordDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT id, backup_type, device_id, file_name, file_path, file_size_bytes, created_by, created_at FROM backups ORDER BY created_at DESC, rowid DESC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows.iter().map(map_sqlite_backup).collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT id, backup_type, device_id, file_name, file_path, file_size_bytes, created_by, created_at::TEXT AS created_at FROM backups ORDER BY created_at DESC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows.iter().map(map_pg_backup).collect())
            }
        }
    }

    pub async fn get_backup(&self, id: &str) -> Result<Option<BackupRecordDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT id, backup_type, device_id, file_name, file_path, file_size_bytes, created_by, created_at FROM backups WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_sqlite_backup))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT id, backup_type, device_id, file_name, file_path, file_size_bytes, created_by, created_at::TEXT AS created_at FROM backups WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_pg_backup))
            }
        }
    }

    pub async fn insert_backup(
        &self,
        backup_type: &str,
        device_id: Option<&str>,
        file_name: &str,
        file_path: &str,
        file_size_bytes: i64,
        created_by: Option<&str>,
    ) -> Result<BackupRecordDto> {
        let id = Uuid::new_v4().to_string();
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO backups (id, backup_type, device_id, file_name, file_path, file_size_bytes, created_by) VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(backup_type)
                .bind(device_id)
                .bind(file_name)
                .bind(file_path)
                .bind(file_size_bytes)
                .bind(created_by)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO backups (id, backup_type, device_id, file_name, file_path, file_size_bytes, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(&id)
                .bind(backup_type)
                .bind(device_id)
                .bind(file_name)
                .bind(file_path)
                .bind(file_size_bytes)
                .bind(created_by)
                .execute(p)
                .await?;
            }
        }
        self.get_backup(&id)
            .await?
            .ok_or_else(|| anyhow!("Không thể đọc lại bản ghi backup vừa tạo"))
    }

    pub async fn delete_backup(&self, id: &str) -> Result<Option<BackupRecordDto>> {
        let existing = self.get_backup(id).await?;
        let Some(rec) = existing else {
            return Ok(None);
        };
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query("DELETE FROM backups WHERE id = ?").bind(id).execute(p).await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query("DELETE FROM backups WHERE id = $1").bind(id).execute(p).await?;
            }
        }
        Ok(Some(rec))
    }

    pub async fn prune_old_backups(&self, keep_count: u32) -> Result<Vec<BackupRecordDto>> {
        if keep_count == 0 {
            return Ok(Vec::new());
        }
        let all = self.list_backups().await?;
        if all.len() <= keep_count as usize {
            return Ok(Vec::new());
        }
        let mut removed = Vec::new();
        for rec in all.into_iter().skip(keep_count as usize) {
            if let Some(del) = self.delete_backup(&rec.id).await? {
                removed.push(del);
            }
        }
        Ok(removed)
    }

    /// Tạo bản snapshot SQLite nhất quán (an toàn khi đang bật WAL mode).
    pub async fn vacuum_sqlite_into(&self, dest_path: &Path) -> Result<bool> {
        match self {
            DbPool::Sqlite(p) => {
                let escaped = dest_path
                    .to_string_lossy()
                    .replace('\'', "''");
                let sql = format!("VACUUM INTO '{}'", escaped);
                sqlx::query(&sql).execute(p).await?;
                Ok(true)
            }
            DbPool::Postgres(_) => Ok(false),
        }
    }

    /// Trả về đường dẫn file SQLite nếu đang dùng SQLite file (không phải :memory:).
    pub async fn sqlite_file_path(&self) -> Option<String> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query("PRAGMA database_list").fetch_all(p).await.ok()?;
                for r in rows {
                    let name: String = r.get("name");
                    let file: String = r.get("file");
                    if name == "main" && !file.is_empty() {
                        return Some(file);
                    }
                }
                None
            }
            DbPool::Postgres(_) => None,
        }
    }
}

fn map_sqlite_backup(r: &sqlx::sqlite::SqliteRow) -> BackupRecordDto {
    BackupRecordDto {
        id: r.get("id"),
        backup_type: r.get("backup_type"),
        device_id: r.get("device_id"),
        file_name: r.get("file_name"),
        file_path: r.get("file_path"),
        file_size_bytes: r.get("file_size_bytes"),
        created_by: r.get("created_by"),
        created_at: r.get("created_at"),
    }
}

fn map_pg_backup(r: &sqlx::postgres::PgRow) -> BackupRecordDto {
    BackupRecordDto {
        id: r.get("id"),
        backup_type: r.get("backup_type"),
        device_id: r.get("device_id"),
        file_name: r.get("file_name"),
        file_path: r.get("file_path"),
        file_size_bytes: r.get("file_size_bytes"),
        created_by: r.get("created_by"),
        created_at: r.get("created_at"),
    }
}

fn map_sqlite_device(r: &sqlx::sqlite::SqliteRow) -> DeviceDto {
    DeviceDto {
        id: r.get("id"),
        device_code: r.get("device_code"),
        name: r.get("name"),
        serial_number: r.get("serial_number"),
        ip_address: r.get("ip_address"),
        port: r.get("port"),
        mac_address: r.get("mac_address"),
        driver_type: r.get("driver_type"),
        comm_password: r.get("comm_password"),
        location_area: r.get("location_area"),
        time_offset_minutes: r.get("time_offset_minutes"),
        status: r.get("status"),
        last_sync_at: r.get("last_sync_at"),
        last_error: r.get("last_error"),
        is_active: r.get::<i64, _>("is_active") != 0,
    }
}

fn map_pg_device(r: &sqlx::postgres::PgRow) -> DeviceDto {
    DeviceDto {
        id: r.get("id"),
        device_code: r.get("device_code"),
        name: r.get("name"),
        serial_number: r.get("serial_number"),
        ip_address: r.get("ip_address"),
        port: r.get::<i32, _>("port") as i64,
        mac_address: r.get("mac_address"),
        driver_type: r.get("driver_type"),
        comm_password: r.get("comm_password"),
        location_area: r.get("location_area"),
        time_offset_minutes: r.get::<i32, _>("time_offset_minutes") as i64,
        status: r.get("status"),
        last_sync_at: r.get("last_sync_at"),
        last_error: r.get("last_error"),
        is_active: r.get("is_active"),
    }
}

/// Khởi tạo SqlitePool và chạy migrations tự động.
pub async fn init_sqlite_pool(url: &str, migrations_dir: &Path) -> Result<SqlitePool> {
    if let Some(raw_path) = url.strip_prefix("sqlite://") {
        let file_part = raw_path.split('?').next().unwrap_or(raw_path);
        if file_part != ":memory:" {
            if let Some(parent) = Path::new(file_part).parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
        }
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(10)
        .connect(url)
        .await?;

    sqlx::query("PRAGMA foreign_keys = ON;")
        .execute(&pool)
        .await?;
    sqlx::query("PRAGMA journal_mode = WAL;")
        .execute(&pool)
        .await?;

    let migrator = sqlx::migrate::Migrator::new(migrations_dir).await?;
    migrator.run(&pool).await?;

    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_tc_s1_05_sqlite_dual_db_operations() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("db_layer_test.db");
        let db_url = format!("sqlite://{}?mode=rwc", db_path.to_string_lossy().replace('\\', "/"));
        let migrations_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("migrations");

        let db = DbPool::connect(&DbConfig::Sqlite { url: db_url }, &migrations_root)
            .await
            .unwrap();

        assert!(db.ping().await);

        // Kiểm tra seed admin & verify Argon2id
        let admin = db.find_user_by_username("admin").await.unwrap().unwrap();
        assert_eq!(admin.role, Role::Admin);
        assert!(verify_password("admin123", &admin.password_hash));
        assert!(!verify_password("wrong", &admin.password_hash));

        // Kiểm tra lưu và truy vấn system_logs
        db.insert_system_log(
            LogCategory::Ddos,
            LogLevel::Warn,
            None,
            Some("192.168.1.99"),
            None,
            "Phát hiện spam API",
            None,
        )
        .await
        .unwrap();

        let (logs, total) = db
            .query_system_logs(&[LogCategory::Ddos], None, None, 10, 0)
            .await
            .unwrap();
        assert_eq!(total, 1);
        assert_eq!(logs[0].category, "ddos");
    }

    #[tokio::test]
    async fn test_tc_s1_05_postgres_optional_integration() {
        // Chỉ chạy nếu có TEST_POSTGRES_URL trong môi trường
        let Ok(pg_url) = std::env::var("TEST_POSTGRES_URL") else {
            return;
        };
        let migrations_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("migrations");
        let db = DbPool::connect(&DbConfig::Postgres { url: pg_url }, &migrations_root)
            .await
            .unwrap();
        assert!(db.ping().await);
    }
}
