use db_layer::{hash_password, DbConfig};
use serde::{Deserialize, Serialize};
use server_core::controller::ServerController;
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::Mutex;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfigState {
    pub port: u16,
    pub db_type: String,
    pub db_url: String,
    pub jwt_secret: String,
    pub migrations_root: PathBuf,
    #[serde(default = "default_true")]
    pub allow_remote: bool,
    #[serde(default = "default_true")]
    pub auto_firewall: bool,
    #[serde(default)]
    pub trust_proxy: bool,
    #[serde(default)]
    pub public_url: String,
}

pub fn resolve_migrations_root() -> PathBuf {
    let candidates = [
        PathBuf::from("migrations"),
        PathBuf::from("../migrations"),
        PathBuf::from("../../migrations"),
    ];
    for c in &candidates {
        if c.join("sqlite").exists() {
            return c.clone();
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let near_exe = dir.join("migrations");
            if near_exe.join("sqlite").exists() {
                return near_exe;
            }
        }
    }
    PathBuf::from("migrations")
}

impl Default for AppConfigState {
    fn default() -> Self {
        Self {
            port: 8080,
            db_type: "sqlite".to_string(),
            db_url: "sqlite://data/attendance.db?mode=rwc".to_string(),
            jwt_secret: db_layer::generate_random_secret(),
            migrations_root: resolve_migrations_root(),
            allow_remote: true,
            auto_firewall: true,
            trust_proxy: false,
            public_url: String::new(),
        }
    }
}

impl AppConfigState {
    fn config_path() -> PathBuf {
        PathBuf::from("data").join("server-config.json")
    }

    pub fn load_or_default() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfigState>(&raw) {
                cfg.migrations_root = resolve_migrations_root();
                if cfg.jwt_secret.trim().len() < 16 {
                    cfg.jwt_secret = db_layer::generate_random_secret();
                    let _ = cfg.save();
                }
                return cfg;
            }
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }
}

pub struct DesktopState {
    pub controller: Arc<ServerController>,
    pub config: Mutex<AppConfigState>,
}

#[derive(Debug, Serialize)]
pub struct ServerStatusDto {
    pub running: bool,
    pub port: u16,
    pub db_type: String,
    pub db_url: String,
    pub lan_urls: Vec<String>,
    pub autostart: bool,
    pub last_error: Option<String>,
    pub allow_remote: bool,
    pub auto_firewall: bool,
    pub trust_proxy: bool,
    pub public_url: String,
    pub firewall_open: bool,
    pub firewall_message: String,
}

pub fn build_db_config(cfg: &AppConfigState) -> DbConfig {
    if cfg.db_type == "postgres" {
        DbConfig::Postgres {
            url: cfg.db_url.clone(),
        }
    } else {
        DbConfig::Sqlite {
            url: cfg.db_url.clone(),
        }
    }
}

#[tauri::command]
pub async fn get_server_status(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<ServerStatusDto, String> {
    let running = state.controller.is_running().await;
    let cfg = state.config.lock().await.clone();
    let mut lan_urls = vec![format!("http://localhost:{}", cfg.port)];
    if cfg.allow_remote {
        if let Ok(ip) = local_ip_address::local_ip() {
            lan_urls.push(format!("http://{}:{}", ip, cfg.port));
        }
    }
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let last_error = state.controller.last_error().await;
    let fw = server_core::firewall::check_port_rule(cfg.port);

    Ok(ServerStatusDto {
        running,
        port: cfg.port,
        db_type: cfg.db_type,
        db_url: cfg.db_url,
        lan_urls,
        autostart,
        last_error,
        allow_remote: cfg.allow_remote,
        auto_firewall: cfg.auto_firewall,
        trust_proxy: cfg.trust_proxy,
        public_url: cfg.public_url,
        firewall_open: fw.is_open,
        firewall_message: fw.message,
    })
}

#[tauri::command]
pub async fn toggle_api_server(state: State<'_, DesktopState>) -> Result<bool, String> {
    if state.controller.is_running().await {
        state.controller.stop().await;
        Ok(false)
    } else {
        let cfg = state.config.lock().await.clone();
        if cfg.allow_remote && cfg.auto_firewall {
            let _ = server_core::firewall::ensure_port_allowed(cfg.port, false);
        }
        state
            .controller
            .start_with_options(
                build_db_config(&cfg),
                cfg.migrations_root.clone(),
                cfg.port,
                cfg.jwt_secret.clone(),
                cfg.allow_remote,
                cfg.trust_proxy,
            )
            .await
            .map_err(|e| format!("Không thể khởi động Server: {}", e))?;
        Ok(true)
    }
}

#[tauri::command]
pub async fn update_server_config(
    state: State<'_, DesktopState>,
    port: u16,
    db_type: String,
    db_url: String,
    allow_remote: Option<bool>,
    auto_firewall: Option<bool>,
    trust_proxy: Option<bool>,
    public_url: Option<String>,
) -> Result<(), String> {
    if port < 1024 {
        return Err("Cổng (Port) nên >= 1024 để tránh xung đột quyền hệ thống".to_string());
    }
    let cfg = {
        let mut cfg = state.config.lock().await;
        cfg.port = port;
        cfg.db_type = db_type;
        cfg.db_url = db_url;
        if let Some(v) = allow_remote {
            cfg.allow_remote = v;
        }
        if let Some(v) = auto_firewall {
            cfg.auto_firewall = v;
        }
        if let Some(v) = trust_proxy {
            cfg.trust_proxy = v;
        }
        if let Some(v) = public_url {
            cfg.public_url = v.trim().trim_end_matches('/').to_string();
        }
        if let Err(e) = cfg.save() {
            return Err(format!("Không thể lưu file cấu hình: {}", e));
        }
        cfg.clone()
    };
    if cfg.allow_remote && cfg.auto_firewall {
        let _ = server_core::firewall::ensure_port_allowed(cfg.port, false);
    }
    state.controller.stop().await;
    if let Err(e) = state
        .controller
        .start_with_options(
            build_db_config(&cfg),
            cfg.migrations_root.clone(),
            cfg.port,
            cfg.jwt_secret.clone(),
            cfg.allow_remote,
            cfg.trust_proxy,
        )
        .await
    {
        let msg = format!("Khởi động lại Server thất bại: {}", e);
        state.controller.set_error(Some(msg.clone())).await;
        return Err(msg);
    }
    Ok(())
}

#[tauri::command]
pub async fn open_firewall_port(
    state: State<'_, DesktopState>,
    port: Option<u16>,
) -> Result<server_core::firewall::FirewallStatus, String> {
    let target_port = match port {
        Some(p) if p >= 1024 => p,
        _ => state.config.lock().await.port,
    };
    let res = tokio::task::spawn_blocking(move || {
        server_core::firewall::ensure_port_allowed(target_port, true)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ Firewall: {}", e))?;
    Ok(res)
}

#[tauri::command]
pub async fn close_firewall_port(
    state: State<'_, DesktopState>,
    port: Option<u16>,
) -> Result<server_core::firewall::FirewallStatus, String> {
    let target_port = match port {
        Some(p) if p >= 1024 => p,
        _ => state.config.lock().await.port,
    };
    let res = tokio::task::spawn_blocking(move || {
        server_core::firewall::remove_port_rule(target_port, true)
    })
    .await
    .map_err(|e| format!("Lỗi tác vụ Firewall: {}", e))?;
    Ok(res)
}

#[tauri::command]
pub async fn reset_admin_password(
    state: State<'_, DesktopState>,
    new_password: String,
) -> Result<(), String> {
    if new_password.len() < 6 {
        return Err("Mật khẩu mới phải có ít nhất 6 ký tự".to_string());
    }
    let db = state
        .controller
        .db_pool()
        .await
        .ok_or_else(|| "Server đang dừng hoặc chưa kết nối DB".to_string())?;
    let hash = hash_password(&new_password).map_err(|e| e.to_string())?;
    let ok = db
        .update_user_password("admin", &hash)
        .await
        .map_err(|e| e.to_string())?;
    if !ok {
        return Err("Không tìm thấy tài khoản admin".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn open_webapp(port: u16) -> Result<(), String> {
    let url = format!("http://localhost:{}", port);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Không thể mở trình duyệt: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Không thể mở trình duyệt: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Không thể mở trình duyệt: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn test_db_connection(
    state: State<'_, DesktopState>,
    db_type: String,
    db_url: String,
) -> Result<String, String> {
    if db_url.trim().is_empty() {
        return Err("Vui lòng nhập Database URL".to_string());
    }
    let cfg = if db_type == "postgres" {
        DbConfig::Postgres { url: db_url }
    } else {
        DbConfig::Sqlite { url: db_url }
    };
    let migrations_root = state.config.lock().await.migrations_root.clone();
    match db_layer::DbPool::connect(&cfg, &migrations_root).await {
        Ok(pool) => {
            if pool.ping().await {
                Ok(format!(
                    "Kết nối {} thành công & schema đã sẵn sàng!",
                    if db_type == "postgres" { "PostgreSQL" } else { "SQLite" }
                ))
            } else {
                Err("Đã kết nối nhưng không phản hồi ping".to_string())
            }
        }
        Err(e) => Err(format!("Kết nối thất bại: {}", e)),
    }
}
