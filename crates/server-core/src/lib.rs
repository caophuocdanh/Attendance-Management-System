pub mod attendance;
pub mod auth;
pub mod backups;
pub mod controller;
pub mod devices;
pub mod employees;
pub mod firewall;
pub mod rate_limit;
pub mod reports;
pub mod scheduler;
pub mod sse;
pub mod static_host;
pub mod timesheets;
pub mod users;

use auth::{create_access_token, AuthUser};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    middleware,
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use db_layer::{verify_password, DbPool};
use std::net::SocketAddr;
use rate_limit::{rate_limit_middleware, RateLimiter};
use serde::Serialize;
use shared_types::{
    ApiResponse, LogCategory, LogLevel, LogQuery, LoginRequest, LoginResponse, LogoutRequest,
    MarkReadRequest, NotificationsListResponse, PaginationMeta, RefreshRequest, Role,
    SseEventPayload, SystemLogDto, SystemSettingsDto, UserProfile,
};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub jwt_secret: String,
    pub jwt_access_expires_minutes: i64,
    pub jwt_refresh_expires_days: i64,
    pub rate_limiter: RateLimiter,
    pub event_tx: broadcast::Sender<SseEventPayload>,
    pub job_manager: devices::JobManager,
    pub backup_dir: PathBuf,
}

#[derive(Debug, Serialize)]
pub struct HealthStatus {
    pub status: String,
    pub database: String,
    pub version: String,
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/auth/login", post(login_handler))
        .route("/api/v1/auth/refresh", post(refresh_handler))
        .route("/api/v1/auth/logout", post(logout_handler))
        .route("/api/v1/auth/me", get(me_handler))
        .route("/api/v1/logs", get(get_logs_handler))
        .route("/api/v1/notifications", get(get_notifications_handler))
        .route("/api/v1/notifications/mark-read", post(mark_notifications_read_handler))
        .route("/api/v1/events", get(sse::sse_events_handler))
        .route(
            "/api/v1/devices",
            get(devices::list_devices_handler).post(devices::create_device_handler),
        )
        .route("/api/v1/devices/test-all", post(devices::test_all_devices_handler))
        .route("/api/v1/devices/network-subnets", get(devices::list_network_subnets_handler))
        .route("/api/v1/devices/scan", post(devices::scan_devices_handler))
        .route(
            "/api/v1/devices/:id",
            axum::routing::put(devices::update_device_handler).delete(devices::delete_device_handler),
        )
        .route("/api/v1/devices/:id/test", post(devices::test_device_handler))
        .route("/api/v1/devices/:id/info", get(devices::get_device_info_handler))
        .route("/api/v1/devices/:id/sync-time", post(devices::sync_device_time_handler))
        .route("/api/v1/devices/:id/pull-logs", post(devices::pull_device_logs_handler))
        .route("/api/v1/devices/:id/reboot", post(devices::reboot_device_handler))
        .route("/api/v1/devices/:id/clear-logs", post(devices::clear_device_logs_handler))
        .route("/api/v1/devices/:id/clear-admins", post(devices::clear_device_admins_handler))
        .route("/api/v1/devices/:id/backup-dat", post(devices::backup_device_dat_handler))
        .route("/api/v1/devices/pull-all-logs", post(devices::pull_all_logs_handler))
        .route("/api/v1/jobs/:job_id/cancel", post(devices::cancel_job_handler))
        .route(
            "/api/v1/backups",
            get(backups::list_backups_handler).post(backups::create_backup_handler),
        )
        .route("/api/v1/backups/inspect-zip", post(backups::inspect_zip_handler))
        .route("/api/v1/backups/restore-to-device", post(backups::restore_to_device_handler))
        .route(
            "/api/v1/backups/:id",
            axum::routing::delete(backups::delete_backup_handler),
        )
        .route("/api/v1/backups/:id/download", get(backups::download_backup_handler))
        .route("/api/v1/backups/:id/restore", post(backups::restore_db_backup_handler))
        .route(
            "/api/v1/schedules",
            get(scheduler::get_schedule_handler).put(scheduler::update_schedule_handler),
        )
        .route("/api/v1/schedules/run-now", post(scheduler::run_schedule_now_handler))
        .route(
            "/api/v1/departments",
            get(employees::list_departments_handler).post(employees::create_department_handler),
        )
        .route(
            "/api/v1/departments/:id",
            axum::routing::put(employees::update_department_handler)
                .delete(employees::delete_department_handler),
        )
        .route(
            "/api/v1/employees",
            get(employees::list_employees_handler).post(employees::create_employee_handler),
        )
        .route("/api/v1/employees/bulk-action", post(employees::bulk_action_employees_handler))
        .route("/api/v1/employees/bulk-delete", post(employees::bulk_delete_employees_handler))
        .route("/api/v1/employees/trash", get(employees::list_trash_employees_handler))
        .route("/api/v1/employees/trash/restore", post(employees::restore_trash_employees_handler))
        .route("/api/v1/employees/trash/purge-mcc", post(employees::purge_mcc_employees_handler))
        .route("/api/v1/employees/trash/delete-permanent", post(employees::hard_delete_trash_employees_handler))
        .route("/api/v1/employees/import", post(employees::import_employees_csv_handler))
        .route("/api/v1/employees/import-template", get(employees::import_template_csv_handler))
        .route("/api/v1/employees/export", get(employees::export_employees_csv_handler))
        .route(
            "/api/v1/employees/:id",
            get(employees::get_employee_detail_handler).put(employees::update_employee_handler),
        )
        .route("/api/v1/devices/:id/sync-employees", post(employees::sync_device_employees_handler))
        .route("/api/v1/attendance/raw", get(attendance::list_raw_attendance_handler))
        .route("/api/v1/attendance/raw/export", get(attendance::export_raw_attendance_csv_handler))
        .route("/api/v1/dashboard/summary", get(reports::dashboard_summary_handler))
        .route("/api/v1/reports/attendance", get(reports::attendance_report_handler))
        .route("/api/v1/reports/attendance/export", get(reports::export_attendance_report_handler))
        .route("/api/v1/reports/monthly-matrix", get(reports::monthly_matrix_report_handler))
        .route("/api/v1/reports/monthly-matrix/export-xlsx", get(reports::export_monthly_matrix_xlsx_handler))
        .route(
            "/api/v1/shifts",
            get(timesheets::list_shifts_handler).post(timesheets::create_shift_handler),
        )
        .route(
            "/api/v1/shifts/:id",
            axum::routing::put(timesheets::update_shift_handler)
                .delete(timesheets::delete_shift_handler),
        )
        .route("/api/v1/shift-schedules", get(timesheets::list_shift_schedules_handler))
        .route("/api/v1/shift-schedules/bulk", post(timesheets::create_shift_schedules_bulk_handler))
        .route(
            "/api/v1/shift-schedules/:id",
            axum::routing::delete(timesheets::delete_shift_schedule_handler),
        )
        .route(
            "/api/v1/holidays",
            get(timesheets::list_holidays_handler).post(timesheets::create_holiday_handler),
        )
        .route(
            "/api/v1/holidays/:id",
            axum::routing::delete(timesheets::delete_holiday_handler),
        )
        .route("/api/v1/timesheets/calculate", post(timesheets::calculate_timesheets_handler))
        .route("/api/v1/timesheets/daily", get(timesheets::list_daily_timesheets_handler))
        .route("/api/v1/timesheets/daily/:id/adjust", post(timesheets::adjust_daily_timesheet_handler))
        .route(
            "/api/v1/leaves",
            get(timesheets::list_leaves_handler).post(timesheets::create_leave_handler),
        )
        .route("/api/v1/leaves/:id/decide", post(timesheets::decide_leave_handler))
        .route(
            "/api/v1/monthly-closures",
            get(timesheets::list_monthly_closures_handler).post(timesheets::close_month_handler),
        )
        .route(
            "/api/v1/monthly-closures/:year_month",
            axum::routing::delete(timesheets::reopen_month_handler),
        )
        .route("/iclock/cdata", get(devices::adms_cdata_handler).post(devices::adms_cdata_handler))
        .route("/iclock/getrequest", get(devices::adms_getrequest_handler))
        .route("/api/v1/settings", get(get_settings_handler).put(update_settings_handler))
        .route("/api/v1/users", get(users::list_users_handler).post(users::create_user_handler))
        .route("/api/v1/users/:id", axum::routing::put(users::update_user_handler))
        .route("/api/v1/users/:id/reset-password", post(users::reset_user_password_handler))
        .route("/api/v1/security/ips", get(users::list_security_ips_handler))
        .route("/api/v1/security/ips/block", post(users::block_ip_handler))
        .route("/api/v1/security/ips/unblock", post(users::unblock_ip_handler))
        .fallback(static_host::static_handler)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn health_handler(
    State(state): State<Arc<AppState>>,
) -> (StatusCode, Json<ApiResponse<HealthStatus>>) {
    let db_ok = state.db.ping().await;
    let payload = HealthStatus {
        status: if db_ok { "ok".into() } else { "degraded".into() },
        database: if db_ok { "ok".into() } else { "error".into() },
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let status_code = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status_code, Json(ApiResponse::ok(payload)))
}

async fn login_handler(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    connect_info: Option<axum::extract::ConnectInfo<SocketAddr>>,
    Json(req): Json<LoginRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = rate_limit::extract_ip_from_parts(
        &headers,
        connect_info.as_ref().map(|c| &c.0),
        state.rate_limiter.trust_proxy,
    );
    if let Some(blocked) = state.rate_limiter.is_ip_blocked(&ip) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::to_value(ApiResponse::err(
                "IP_BLOCKED",
                format!(
                    "IP {} đã bị tạm khóa ({}, vui lòng thử lại sau {} phút)",
                    ip, blocked.reason, blocked.remaining_minutes
                ),
                None,
            )).unwrap()),
        );
    }

    let user_opt = match state.db.find_user_by_username(&req.username).await {
        Ok(u) => u,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
            );
        }
    };

    let Some(user) = user_opt else {
        let (cnt, newly_blocked) = state.rate_limiter.record_login_failure(&ip);
        let msg = if newly_blocked.is_some() {
            format!(
                "IP {} đăng nhập sai 5 lần ('{}') -> đã bị khóa 30 phút",
                ip, req.username
            )
        } else {
            format!(
                "Đăng nhập thất bại từ IP {}: không tìm thấy tài khoản '{}' (lần {}/5)",
                ip, req.username, cnt
            )
        };
        let _ = state
            .db
            .insert_system_log(
                LogCategory::Login,
                if newly_blocked.is_some() { LogLevel::Error } else { LogLevel::Warn },
                None,
                Some(&ip),
                None,
                &msg,
                None,
            )
            .await;
        sse::emit_event(
            &state,
            SseEventPayload::ErrorLog {
                time: chrono::Local::now().format("%H:%M:%S").to_string(),
                category: LogCategory::Login,
                message: msg.clone(),
            },
        );
        if newly_blocked.is_some() {
            devices::emit_notification(&state, "Khóa IP đăng nhập sai", &msg, LogLevel::Error, "security").await;
        }
        return (
            if newly_blocked.is_some() { StatusCode::TOO_MANY_REQUESTS } else { StatusCode::UNAUTHORIZED },
            Json(serde_json::to_value(ApiResponse::err(
                if newly_blocked.is_some() { "IP_BLOCKED" } else { "INVALID_CREDENTIALS" },
                if newly_blocked.is_some() {
                    format!("IP {} đã nhập sai 5 lần và bị khóa 30 phút", ip)
                } else {
                    format!("Tên đăng nhập hoặc mật khẩu không chính xác (còn {} lần thử)", 5 - cnt)
                },
                None,
            )).unwrap()),
        );
    };

    if !user.is_active || !verify_password(&req.password, &user.password_hash) {
        let (cnt, newly_blocked) = state.rate_limiter.record_login_failure(&ip);
        let msg = if newly_blocked.is_some() {
            format!(
                "IP {} đăng nhập sai 5 lần cho tài khoản '{}' -> đã bị khóa 30 phút",
                ip, req.username
            )
        } else {
            format!(
                "Đăng nhập thất bại từ IP {} cho tài khoản '{}' (lần {}/5)",
                ip, req.username, cnt
            )
        };
        let _ = state
            .db
            .insert_system_log(
                LogCategory::Login,
                if newly_blocked.is_some() { LogLevel::Error } else { LogLevel::Warn },
                Some(&user.id),
                Some(&ip),
                None,
                &msg,
                None,
            )
            .await;
        sse::emit_event(
            &state,
            SseEventPayload::ErrorLog {
                time: chrono::Local::now().format("%H:%M:%S").to_string(),
                category: LogCategory::Login,
                message: msg.clone(),
            },
        );
        if newly_blocked.is_some() {
            devices::emit_notification(&state, "Khóa IP đăng nhập sai", &msg, LogLevel::Error, "security").await;
        }
        return (
            if newly_blocked.is_some() { StatusCode::TOO_MANY_REQUESTS } else { StatusCode::UNAUTHORIZED },
            Json(serde_json::to_value(ApiResponse::err(
                if newly_blocked.is_some() { "IP_BLOCKED" } else { "INVALID_CREDENTIALS" },
                if newly_blocked.is_some() {
                    format!("IP {} đã nhập sai 5 lần và bị khóa 30 phút", ip)
                } else {
                    format!("Tên đăng nhập hoặc mật khẩu không chính xác (còn {} lần thử)", 5 - cnt)
                },
                None,
            )).unwrap()),
        );
    }

    state.rate_limiter.reset_login_failures(&ip);
    let _ = state
        .db
        .insert_system_log(
            LogCategory::Login,
            LogLevel::Info,
            Some(&user.id),
            Some(&ip),
            None,
            &format!("Đăng nhập thành công '{}' từ IP {}", req.username, ip),
            None,
        )
        .await;

    let access_token = match create_access_token(
        &user.id,
        &user.username,
        user.role,
        user.managed_department_id.clone(),
        &state.jwt_secret,
        state.jwt_access_expires_minutes,
    ) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::to_value(ApiResponse::err("JWT_ERROR", e.to_string(), None)).unwrap()),
            );
        }
    };

    let refresh_token = Uuid::new_v4().to_string();
    let expires_at = Utc::now() + Duration::days(state.jwt_refresh_expires_days);
    let _ = state
        .db
        .store_refresh_token(&user.id, &refresh_token, expires_at, None)
        .await;
    let _ = state.db.update_last_login(&user.id).await;
    let _ = state
        .db
        .insert_system_log(
            LogCategory::Login,
            LogLevel::Info,
            Some(&user.id),
            None,
            None,
            &format!("Tài khoản '{}' đăng nhập thành công", user.username),
            None,
        )
        .await;

    let res = LoginResponse {
        access_token,
        refresh_token,
        expires_in_seconds: state.jwt_access_expires_minutes * 60,
        user: user.into(),
    };
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(res)).unwrap()),
    )
}

async fn refresh_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RefreshRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(Some(user_id)) = state.db.verify_and_rotate_refresh_token(&req.refresh_token).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::to_value(ApiResponse::err(
                "REFRESH_INVALID",
                "Refresh token không hợp lệ hoặc đã hết hạn",
                None,
            )).unwrap()),
        );
    };

    let Ok(Some(user)) = state.db.find_user_by_id(&user_id).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::to_value(ApiResponse::err("USER_NOT_FOUND", "Không tìm thấy người dùng", None)).unwrap()),
        );
    };

    let access_token = match create_access_token(
        &user.id,
        &user.username,
        user.role,
        user.managed_department_id.clone(),
        &state.jwt_secret,
        state.jwt_access_expires_minutes,
    ) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::to_value(ApiResponse::err("JWT_ERROR", e.to_string(), None)).unwrap()),
            );
        }
    };
    let new_refresh = Uuid::new_v4().to_string();
    let expires_at = Utc::now() + Duration::days(state.jwt_refresh_expires_days);
    let _ = state
        .db
        .store_refresh_token(&user.id, &new_refresh, expires_at, None)
        .await;

    let res = LoginResponse {
        access_token,
        refresh_token: new_refresh,
        expires_in_seconds: state.jwt_access_expires_minutes * 60,
        user: user.into(),
    };
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(res)).unwrap()),
    )
}

async fn logout_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
    Json(req): Json<LogoutRequest>,
) -> (StatusCode, Json<ApiResponse<serde_json::Value>>) {
    let _ = state.db.revoke_refresh_token(&req.refresh_token).await;
    (
        StatusCode::OK,
        Json(ApiResponse::ok(serde_json::json!({ "logged_out": true }))),
    )
}

async fn me_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.find_user_by_id(&auth.user_id).await {
        Ok(Some(u)) => {
            let profile: UserProfile = u.into();
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(profile)).unwrap()),
            )
        }
        _ => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("USER_NOT_FOUND", "Không tìm thấy tài khoản", None)).unwrap()),
        ),
    }
}

async fn get_logs_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<LogQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let allowed_categories: Vec<LogCategory> = match query.category {
        Some(cat) => {
            if auth.role != Role::Admin && !cat.is_allowed_for_non_admin() {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::to_value(ApiResponse::err(
                        "FORBIDDEN",
                        "Chỉ Admin mới có quyền xem loại nhật ký hệ thống / bảo mật này",
                        None,
                    )).unwrap()),
                );
            }
            vec![cat]
        }
        None => {
            if auth.role == Role::Admin {
                vec![
                    LogCategory::Attendance,
                    LogCategory::DeviceError,
                    LogCategory::Login,
                    LogCategory::Ddos,
                    LogCategory::System,
                ]
            } else {
                vec![LogCategory::Attendance, LogCategory::DeviceError]
            }
        }
    };

    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = (page - 1) * limit;

    match state
        .db
        .query_system_logs(&allowed_categories, query.level, query.device_id.as_deref(), limit, offset)
        .await
    {
        Ok((items, total)) => {
            let resp: ApiResponse<Vec<SystemLogDto>> =
                ApiResponse::ok_paginated(items, PaginationMeta { page, limit, total });
            (StatusCode::OK, Json(serde_json::to_value(resp).unwrap()))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

async fn get_settings_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<ApiResponse<SystemSettingsDto>>) {
    let settings = state
        .db
        .get_settings()
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    (StatusCode::OK, Json(ApiResponse::ok(settings)))
}

async fn update_settings_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(new_settings): Json<SystemSettingsDto>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin {
        let current = state
            .db
            .get_settings()
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        if new_settings.log_retention_days != current.log_retention_days {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::to_value(ApiResponse::err(
                    "FORBIDDEN",
                    "Chỉ Admin mới có quyền thay đổi thời gian lưu trữ Log",
                    None,
                )).unwrap()),
            );
        }
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin mới có quyền cập nhật cài đặt hệ thống",
                None,
            )).unwrap()),
        );
    }

    if let Err(e) = state
        .db
        .save_settings(&new_settings, Some(&auth.user_id))
        .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        );
    }

    let _ = state
        .db
        .insert_system_log(
            LogCategory::System,
            LogLevel::Info,
            Some(&auth.user_id),
            None,
            None,
            "Admin đã cập nhật cài đặt hệ thống",
            None,
        )
        .await;

    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(new_settings)).unwrap()),
    )
}

async fn get_notifications_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.list_notifications_for_user(&auth.user_id, 50).await {
        Ok(res) => {
            let resp: ApiResponse<NotificationsListResponse> = ApiResponse::ok(res);
            (StatusCode::OK, Json(serde_json::to_value(resp).unwrap()))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

async fn mark_notifications_read_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<MarkReadRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let mark_all = req.mark_all.unwrap_or(false);
    match state
        .db
        .mark_notifications_read(&auth.user_id, &req.notification_ids, mark_all)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "marked": true }))).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{header, Method, Request},
    };
    use db_layer::{hash_password, DbConfig};
    use http_body_util::BodyExt;
    use std::path::Path;
    use tower::ServiceExt;

    async fn setup_test_state(per_second: u32, burst: u32) -> (Arc<AppState>, tempfile::TempDir) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_s1.db");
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

        // Tạo thêm tài khoản HR để test phân quyền
        let hr_hash = hash_password("hr123456").unwrap();
        db.create_user("hr_user", &hr_hash, "Chuyên viên Nhân sự", Role::Hr, None)
            .await
            .unwrap();

        let (event_tx, _) = broadcast::channel::<SseEventPayload>(64);
        let state = Arc::new(AppState {
            db,
            jwt_secret: "test-secret-key-for-stage-1-integration-tests".to_string(),
            jwt_access_expires_minutes: 30,
            jwt_refresh_expires_days: 7,
            rate_limiter: RateLimiter::new(per_second, burst),
            event_tx,
            job_manager: devices::JobManager::default(),
            backup_dir: temp_dir.path().join("backups"),
        });
        (state, temp_dir)
    }

    async fn login_as(app: &Router, username: &str, password: &str) -> (StatusCode, serde_json::Value) {
        let req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "username": username, "password": password }).to_string(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        (status, json)
    }

    #[tokio::test]
    async fn test_tc_s1_01_02_03_auth_rbac_logs_settings() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let app = build_router(state.clone());

        // TC-S1-01: Đăng nhập sai -> 401 + ghi login log; Đăng nhập đúng -> 200 + JWT + ghi login log
        let (st_fail, _) = login_as(&app, "admin", "sai_pass").await;
        assert_eq!(st_fail, StatusCode::UNAUTHORIZED);

        let (st_admin, admin_json) = login_as(&app, "admin", "admin123").await;
        assert_eq!(st_admin, StatusCode::OK);
        let admin_token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        let (st_hr, hr_json) = login_as(&app, "hr_user", "hr123456").await;
        assert_eq!(st_hr, StatusCode::OK);
        let hr_token = hr_json["data"]["access_token"].as_str().unwrap().to_string();

        // TC-S1-02: Phân quyền xem Log (Admin vs HR)
        let hr_req_login_log = Request::builder()
            .uri("/api/v1/logs?category=login")
            .header(header::AUTHORIZATION, format!("Bearer {}", hr_token))
            .body(Body::empty())
            .unwrap();
        let hr_resp = app.clone().oneshot(hr_req_login_log).await.unwrap();
        assert_eq!(hr_resp.status(), StatusCode::FORBIDDEN);

        let admin_req_login_log = Request::builder()
            .uri("/api/v1/logs?category=login")
            .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
            .body(Body::empty())
            .unwrap();
        let admin_resp = app.clone().oneshot(admin_req_login_log).await.unwrap();
        assert_eq!(admin_resp.status(), StatusCode::OK);
        let admin_logs_body: serde_json::Value =
            serde_json::from_slice(&admin_resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert!(admin_logs_body["data"].as_array().unwrap().len() >= 3);

        // TC-S1-03: HR không được sửa log_retention_days trong Settings
        let mut settings = SystemSettingsDto::default();
        settings.log_retention_days = 7;
        let hr_put_settings = Request::builder()
            .method(Method::PUT)
            .uri("/api/v1/settings")
            .header(header::AUTHORIZATION, format!("Bearer {}", hr_token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_string(&settings).unwrap()))
            .unwrap();
        let hr_settings_resp = app.clone().oneshot(hr_put_settings).await.unwrap();
        assert_eq!(hr_settings_resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn test_tc_s1_04_anti_ddos_rate_limiter() {
        let (state, _dir) = setup_test_state(1, 3).await;
        let app = build_router(state.clone());

        let mut got_429 = false;
        for _ in 0..10 {
            let mut req = Request::builder()
                .uri("/api/v1/health")
                .header("x-forwarded-for", "1.2.3.4")
                .body(Body::empty())
                .unwrap();
            req.extensions_mut().insert(axum::extract::ConnectInfo(
                std::net::SocketAddr::from(([10, 0, 0, 55], 12345)),
            ));
            let resp = app.clone().oneshot(req).await.unwrap();
            if resp.status() == StatusCode::TOO_MANY_REQUESTS {
                got_429 = true;
                break;
            }
        }
        assert!(got_429, "Phải kích hoạt 429 Too Many Requests khi vượt burst");

        // Kiểm tra DB đã ghi log category = 'ddos' với IP thật từ ConnectInfo (không bị spoof bởi x-forwarded-for)
        let (ddos_logs, total) = state
            .db
            .query_system_logs(&[LogCategory::Ddos], None, None, 10, 0)
            .await
            .unwrap();
        assert!(total >= 1);
        assert_eq!(ddos_logs[0].ip_address.as_deref(), Some("10.0.0.55"));
    }

    #[tokio::test]
    async fn test_tc_s2_01_03_04_controller_static_and_reset_admin() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_s2.db");
        let db_url = format!("sqlite://{}?mode=rwc", db_path.to_string_lossy().replace('\\', "/"));
        let migrations_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("migrations");

        // Tìm một port trống
        let tmp_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = tmp_listener.local_addr().unwrap().port();
        drop(tmp_listener);

        let ctrl = controller::ServerController::new(port);
        assert!(!ctrl.is_running().await);

        // TC-S2-01: Start server từ controller
        ctrl.start(
            DbConfig::Sqlite { url: db_url },
            migrations_root,
            port,
            "test-secret-s2".to_string(),
        )
        .await
        .unwrap();
        assert!(ctrl.is_running().await);

        // TC-S2-04: Kiểm tra Webapp tĩnh nhúng qua rust-embed tại /
        let (event_tx, _) = broadcast::channel::<SseEventPayload>(64);
        let app = build_router(Arc::new(AppState {
            db: ctrl.db_pool().await.unwrap(),
            jwt_secret: "test-secret-s2".to_string(),
            jwt_access_expires_minutes: 30,
            jwt_refresh_expires_days: 7,
            rate_limiter: RateLimiter::new(100, 100),
            event_tx,
            job_manager: devices::JobManager::default(),
            backup_dir: temp_dir.path().join("backups"),
        }));
        let html_resp = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(html_resp.status(), StatusCode::OK);
        let html_bytes = html_resp.into_body().collect().await.unwrap().to_bytes();
        let html_str = String::from_utf8_lossy(&html_bytes);
        assert!(html_str.contains("Phần mềm Chấm công"));

        // TC-S2-03: Đổi mật khẩu Admin gốc từ ServerController DB & đăng nhập lại
        let db = ctrl.db_pool().await.unwrap();
        let new_hash = db_layer::hash_password("new_admin_pass_999").unwrap();
        assert!(db.update_user_password("admin", &new_hash).await.unwrap());
        let (st_login, _) = login_as(&app, "admin", "new_admin_pass_999").await;
        assert_eq!(st_login, StatusCode::OK);

        // TC-S2-01: Stop server từ controller
        ctrl.stop().await;
        assert!(!ctrl.is_running().await);
    }

    #[tokio::test]
    async fn test_tc_s3_03_sse_and_notifications_rbac() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let app = build_router(state.clone());

        // Tạo thông báo và kiểm tra danh sách + đánh dấu đã đọc
        let notif = state
            .db
            .create_notification(
                "Lỗi kết nối MCC",
                "MCC Kho B mất kết nối",
                LogLevel::Error,
                "device_error",
            )
            .await
            .unwrap();

        let (_, hr_json) = login_as(&app, "hr_user", "hr123456").await;
        let hr_token = hr_json["data"]["access_token"].as_str().unwrap().to_string();

        let list_req = Request::builder()
            .uri("/api/v1/notifications")
            .header(header::AUTHORIZATION, format!("Bearer {}", hr_token))
            .body(Body::empty())
            .unwrap();
        let list_resp = app.clone().oneshot(list_req).await.unwrap();
        assert_eq!(list_resp.status(), StatusCode::OK);
        let list_body: serde_json::Value =
            serde_json::from_slice(&list_resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(list_body["data"]["unread_count"], 1);

        let mark_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/notifications/mark-read")
            .header(header::AUTHORIZATION, format!("Bearer {}", hr_token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "notification_ids": [notif.id], "mark_all": false }).to_string(),
            ))
            .unwrap();
        let mark_resp = app.clone().oneshot(mark_req).await.unwrap();
        assert_eq!(mark_resp.status(), StatusCode::OK);

        // Kiểm tra lọc SSE payload theo Role (TC-S3-03)
        let ddos_evt = SseEventPayload::ErrorLog {
            time: "12:00:00".to_string(),
            category: LogCategory::Ddos,
            message: "DDoS detected".to_string(),
        };
        let device_evt = SseEventPayload::ErrorLog {
            time: "12:00:01".to_string(),
            category: LogCategory::DeviceError,
            message: "MCC offline".to_string(),
        };
        assert!(ddos_evt.is_allowed_for_role(Role::Admin));
        assert!(!ddos_evt.is_allowed_for_role(Role::Hr));
        assert!(device_evt.is_allowed_for_role(Role::Hr));
    }

    #[tokio::test]
    async fn test_tc_s4_01_02_03_devices_crud_sync_time_pull_and_cancel() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let app = build_router(state.clone());

        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // TC-S4-01: Tạo Mock MCC & Test kết nối thành công
        let create_mock = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/devices")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "device_code": "MCC-01",
                    "name": "Cổng chính (Mock)",
                    "ip_address": "mock",
                    "port": 4370,
                    "driver_type": "zkteco_tcp",
                    "location_area": "Tầng 1"
                })
                .to_string(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(create_mock).await.unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        let dev_json: serde_json::Value =
            serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let mock_id = dev_json["data"]["id"].as_str().unwrap().to_string();

        let test_mock = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/test", mock_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let test_resp = app.clone().oneshot(test_mock).await.unwrap();
        assert_eq!(test_resp.status(), StatusCode::OK);

        // Kiểm tra endpoint /devices/:id/info trả về đủ thông số phần cứng Mock MCC
        let info_req = Request::builder()
            .method(Method::GET)
            .uri(format!("/api/v1/devices/{}/info", mock_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let info_resp = app.clone().oneshot(info_req).await.unwrap();
        assert_eq!(info_resp.status(), StatusCode::OK);
        let info_json: serde_json::Value =
            serde_json::from_slice(&info_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(info_json["data"]["name"], "Cổng chính (Mock)");
        assert!(info_json["data"]["user_count"].as_u64().unwrap() > 0);
        assert!(info_json["data"]["fingerprint_count"].as_u64().unwrap() > 0);
        assert!(info_json["data"]["attendance_log_capacity"].as_u64().unwrap() > 0);

        // TC-S4-01b: Tạo MCC với IP không tồn tại -> test lỗi & ghi device_error log
        let create_bad = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/devices")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "device_code": "MCC-ERR",
                    "name": "Kho B (Lỗi)",
                    "ip_address": "127.0.0.1",
                    "port": 59999,
                    "driver_type": "zkteco_tcp"
                })
                .to_string(),
            ))
            .unwrap();
        let bad_resp = app.clone().oneshot(create_bad).await.unwrap();
        let bad_json: serde_json::Value =
            serde_json::from_slice(&bad_resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        let bad_id = bad_json["data"]["id"].as_str().unwrap().to_string();

        let test_bad = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/test", bad_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let bad_test_resp = app.clone().oneshot(test_bad).await.unwrap();
        assert_eq!(bad_test_resp.status(), StatusCode::BAD_GATEWAY);
        let (_, err_total) = state
            .db
            .query_system_logs(&[LogCategory::DeviceError], None, None, 10, 0)
            .await
            .unwrap();
        assert!(err_total >= 1);

        // TC-S4-02: Đồng bộ giờ thực ± phút (-5 phút)
        let sync_time_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/sync-time", mock_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "offset_minutes": -5 }).to_string()))
            .unwrap();
        let sync_time_resp = app.clone().oneshot(sync_time_req).await.unwrap();
        assert_eq!(sync_time_resp.status(), StatusCode::OK);
        let sync_time_json: serde_json::Value = serde_json::from_slice(
            &sync_time_resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(sync_time_json["data"]["offset_minutes"], -5);

        // TC-S4-03: Tải công từ Mock MCC & Hủy giữa chừng
        let pull_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/pull-logs", mock_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let pull_resp = app.clone().oneshot(pull_req).await.unwrap();
        assert_eq!(pull_resp.status(), StatusCode::ACCEPTED);
        let pull_json: serde_json::Value =
            serde_json::from_slice(&pull_resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        let job_id = pull_json["data"]["job_id"].as_str().unwrap().to_string();

        let cancel_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/jobs/{}/cancel", job_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let cancel_resp = app.clone().oneshot(cancel_req).await.unwrap();
        assert_eq!(cancel_resp.status(), StatusCode::OK);

        // Kiểm tra endpoint test-all và network-subnets
        let test_all_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/devices/test-all")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let test_all_resp = app.clone().oneshot(test_all_req).await.unwrap();
        assert_eq!(test_all_resp.status(), StatusCode::OK);
        let test_all_json: serde_json::Value = serde_json::from_slice(
            &test_all_resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(test_all_json["data"]["total"], 2);
        assert_eq!(test_all_json["data"]["online"], 1);
        assert_eq!(test_all_json["data"]["offline"], 1);

        let subnets_req = Request::builder()
            .uri("/api/v1/devices/network-subnets")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let subnets_resp = app.clone().oneshot(subnets_req).await.unwrap();
        assert_eq!(subnets_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_tc_s5_backups_zip_retention_schedules_and_two_phase_reverse_sync() {
        let (state, _dir) = setup_test_state(200, 200).await;
        let app = build_router(state.clone());
        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // 1. Tạo 2 Mock MCC (nguồn & đích) và 1 MCC lỗi (offline)
        let create_dev = |code: &str, name: &str, ip: &str, port: u16| {
            let app_c = app.clone();
            let tok = token.clone();
            let body = serde_json::json!({
                "device_code": code,
                "name": name,
                "ip_address": ip,
                "port": port,
                "driver_type": "zkteco_tcp"
            })
            .to_string();
            async move {
                let req = Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/devices")
                    .header(header::AUTHORIZATION, format!("Bearer {}", tok))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body))
                    .unwrap();
                let resp = app_c.oneshot(req).await.unwrap();
                assert_eq!(resp.status(), StatusCode::CREATED);
                let j: serde_json::Value =
                    serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
                j["data"]["id"].as_str().unwrap().to_string()
            }
        };

        let src_id = create_dev("MCC-SRC", "Máy Cổng 1", "mock", 4370).await;
        let dst_id = create_dev("MCC-DST", "Máy Dự Phòng", "mock", 4370).await;
        let bad_id = create_dev("MCC-BAD", "Máy Lỗi", "127.0.0.1", 59998).await;

        // 2. Cấu hình Lịch tự động (Schedule tải công & backup .zip)
        let put_sched = Request::builder()
            .method(Method::PUT)
            .uri("/api/v1/schedules")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "pull_enabled": true,
                    "pull_interval_minutes": 15,
                    "backup_enabled": true,
                    "backup_frequency": "daily",
                    "backup_time_hhmm": "23:45",
                    "backup_weekday": 6,
                    "backup_include_attlog": true,
                    "backup_include_user_finger": true,
                    "backup_include_db": true,
                    "retention_count": 5
                })
                .to_string(),
            ))
            .unwrap();
        let sched_resp = app.clone().oneshot(put_sched).await.unwrap();
        assert_eq!(sched_resp.status(), StatusCode::OK);

        let get_sched = Request::builder()
            .uri("/api/v1/schedules")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let get_sched_resp = app.clone().oneshot(get_sched).await.unwrap();
        assert_eq!(get_sched_resp.status(), StatusCode::OK);
        let sched_json: serde_json::Value =
            serde_json::from_slice(&get_sched_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(sched_json["data"]["pull_interval_minutes"], 15);
        assert_eq!(sched_json["data"]["retention_count"], 5);

        // 3. Tạo thủ công backup.zip cho Máy Cổng 1 (tên file: Máy_Cổng_1_mock_<time>.zip)
        let create_bkp = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/backups")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "device_id": src_id,
                    "include_attlog": true,
                    "include_user_finger": true,
                    "include_db": true
                })
                .to_string(),
            ))
            .unwrap();
        let bkp_resp = app.clone().oneshot(create_bkp).await.unwrap();
        assert_eq!(bkp_resp.status(), StatusCode::CREATED);
        let bkp_json: serde_json::Value =
            serde_json::from_slice(&bkp_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let bkp_id = bkp_json["data"]["id"].as_str().unwrap().to_string();
        let bkp_name = bkp_json["data"]["file_name"].as_str().unwrap().to_string();
        assert!(bkp_name.starts_with("Máy_Cổng_1_mock_"));
        assert!(bkp_name.ends_with(".zip"));

        // Tải về file backup.zip
        let dl_req = Request::builder()
            .uri(format!("/api/v1/backups/{}/download", bkp_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let dl_resp = app.clone().oneshot(dl_req).await.unwrap();
        assert_eq!(dl_resp.status(), StatusCode::OK);
        let zip_bytes = dl_resp.into_body().collect().await.unwrap().to_bytes();
        assert!(zip_bytes.starts_with(b"PK"));

        // 4. Đồng bộ ngược 2 giai đoạn lên Máy Dự Phòng (GĐ1 tạo pre_sync_Máy_Dự_Phòng_mock_*.zip -> GĐ2 đẩy)
        let rev_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/backups/restore-to-device")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "target_device_id": dst_id,
                    "backup_id": bkp_id,
                    "conflict_mode": "skip"
                })
                .to_string(),
            ))
            .unwrap();
        let rev_resp = app.clone().oneshot(rev_req).await.unwrap();
        assert_eq!(rev_resp.status(), StatusCode::ACCEPTED);

        // Chờ tác vụ nền hoàn tất
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;

        let list_req = Request::builder()
            .uri("/api/v1/backups")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let list_resp = app.clone().oneshot(list_req).await.unwrap();
        let list_json: serde_json::Value =
            serde_json::from_slice(&list_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let items = list_json["data"].as_array().unwrap();
        assert!(
            items
                .iter()
                .any(|x| x["file_name"].as_str().unwrap_or("").starts_with("pre_sync_Máy_Dự_Phòng_mock_")),
            "GĐ 1 phải tạo file pre_sync cho MCC đích trước khi đồng bộ ngược"
        );

        // 5. Nếu MCC đích lỗi ở GĐ 1 -> dừng an toàn, ghi log device_error
        let bad_rev = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/backups/restore-to-device")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "target_device_id": bad_id,
                    "backup_id": bkp_id,
                    "conflict_mode": "overwrite"
                })
                .to_string(),
            ))
            .unwrap();
        let bad_rev_resp = app.clone().oneshot(bad_rev).await.unwrap();
        assert_eq!(bad_rev_resp.status(), StatusCode::ACCEPTED);

        let mut err_logs = Vec::new();
        for _ in 0..30 {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let (logs, _) = state
                .db
                .query_system_logs(&[LogCategory::DeviceError], None, Some(&bad_id), 10, 0)
                .await
                .unwrap();
            if !logs.is_empty() {
                err_logs = logs;
                break;
            }
        }
        assert!(!err_logs.is_empty());
        assert!(err_logs[0].message.contains("GĐ 1"));

        // 6. Xóa file backup
        let del_req = Request::builder()
            .method(Method::DELETE)
            .uri(format!("/api/v1/backups/{}", bkp_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let del_resp = app.clone().oneshot(del_req).await.unwrap();
        assert_eq!(del_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_tc_s6_departments_employees_sync_trash_attendance_and_autobackup_log() {
        let (state, _dir) = setup_test_state(200, 200).await;
        let app = build_router(state.clone());
        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // 1. AutoBackup không có MCC & include_db=false -> phải ghi được LogCategory::System / Error (không bị lỗi FK)
        let sched = shared_types::AutomationScheduleDto {
            backup_include_attlog: true,
            backup_include_user_finger: false,
            backup_include_db: false,
            ..Default::default()
        };
        scheduler::run_auto_backup_job(&state, &sched, None, "AutoBackupTest", true).await;
        let (sys_err_logs, _) = state
            .db
            .query_system_logs(&[LogCategory::System], Some(LogLevel::Error), None, 10, 0)
            .await
            .unwrap();
        assert!(
            sys_err_logs
                .iter()
                .any(|l| l.message.contains("AutoBackupTest") && l.message.contains("Lỗi sao lưu tự động")),
            "AutoBackup khi lỗi phải ghi log System Error thành công vào DB"
        );

        // 2. Tạo Phòng ban
        let dept_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/departments")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "code": "IT",
                    "name": "Phòng Kỹ Thuật",
                    "description": "Đội ngũ kỹ thuật"
                })
                .to_string(),
            ))
            .unwrap();
        let dept_resp = app.clone().oneshot(dept_req).await.unwrap();
        assert_eq!(dept_resp.status(), StatusCode::CREATED);
        let dept_json: serde_json::Value =
            serde_json::from_slice(&dept_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let dept_id = dept_json["data"]["id"].as_str().unwrap().to_string();

        // 3. Tạo Nhân viên (enroll_id = 1 khớp với MockDeviceDriver pull_logs 1..=25)
        let emp_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "employee_code": "NV001",
                    "enroll_id": 1,
                    "full_name": "Nguyễn Văn Test",
                    "department_id": dept_id,
                    "position": "Kỹ sư",
                    "status": "active"
                })
                .to_string(),
            ))
            .unwrap();
        let emp_resp = app.clone().oneshot(emp_req).await.unwrap();
        assert_eq!(emp_resp.status(), StatusCode::CREATED);
        let emp_json: serde_json::Value =
            serde_json::from_slice(&emp_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let emp_id = emp_json["data"]["id"].as_str().unwrap().to_string();

        // 4. Tạo Mock MCC và đồng bộ nhân viên 2 chiều (pull & push)
        let dev_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/devices")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "device_code": "MCC_HR_TEST",
                    "name": "Máy HR Test",
                    "driver_type": "zkteco_tcp",
                    "ip_address": "mock",
                    "port": 4370
                })
                .to_string(),
            ))
            .unwrap();
        let dev_resp = app.clone().oneshot(dev_req).await.unwrap();
        assert_eq!(dev_resp.status(), StatusCode::CREATED);
        let dev_json: serde_json::Value =
            serde_json::from_slice(&dev_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let dev_id = dev_json["data"]["id"].as_str().unwrap().to_string();

        let pull_emp_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/sync-employees", dev_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "direction": "pull", "conflict": "skip" }).to_string(),
            ))
            .unwrap();
        let pull_emp_resp = app.clone().oneshot(pull_emp_req).await.unwrap();
        assert_eq!(pull_emp_resp.status(), StatusCode::OK);

        let push_emp_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/sync-employees", dev_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "direction": "push" }).to_string(),
            ))
            .unwrap();
        let push_emp_resp = app.clone().oneshot(push_emp_req).await.unwrap();
        assert_eq!(push_emp_resp.status(), StatusCode::OK);

        // 4b. Cập nhật đầy đủ hồ sơ nhân viên: Họ tên, Tên trên MCC, thông tin cá nhân & sinh trắc học
        let upd_emp_req = Request::builder()
            .method(Method::PUT)
            .uri(format!("/api/v1/employees/{}", emp_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "full_name": "Nguyễn Văn Đầy Đủ",
                    "mcc_name": "NGUYEN VAN A",
                    "email": "nva@company.vn",
                    "joined_at": "2026-01-15",
                    "card_number": "00998877",
                    "fingerprint_count": 3,
                    "has_face": true,
                    "privilege": "admin"
                })
                .to_string(),
            ))
            .unwrap();
        let upd_emp_resp = app.clone().oneshot(upd_emp_req).await.unwrap();
        assert_eq!(upd_emp_resp.status(), StatusCode::OK);

        let det_req = Request::builder()
            .method(Method::GET)
            .uri(format!("/api/v1/employees/{}", emp_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let det_resp = app.clone().oneshot(det_req).await.unwrap();
        assert_eq!(det_resp.status(), StatusCode::OK);
        let det_json: serde_json::Value =
            serde_json::from_slice(&det_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(det_json["data"]["employee"]["full_name"], "Nguyễn Văn Đầy Đủ");
        assert_eq!(det_json["data"]["employee"]["mcc_name"], "NGUYEN VAN A");
        assert_eq!(det_json["data"]["employee"]["email"], "nva@company.vn");
        assert_eq!(det_json["data"]["employee"]["joined_at"], "2026-01-15");
        assert_eq!(det_json["data"]["biometrics"]["card_number"], "00998877");
        assert_eq!(det_json["data"]["biometrics"]["fingerprint_count"], 3);
        assert_eq!(det_json["data"]["biometrics"]["has_face"], true);
        assert_eq!(det_json["data"]["biometrics"]["privilege"], "admin");

        // 5. Kéo công từ Mock MCC và kiểm tra GET /api/v1/attendance/raw join thông tin NV
        let pull_logs_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/pull-logs", dev_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let pull_logs_resp = app.clone().oneshot(pull_logs_req).await.unwrap();
        assert_eq!(pull_logs_resp.status(), StatusCode::ACCEPTED);

        let mut att_items = Vec::new();
        for _ in 0..30 {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let att_req = Request::builder()
                .method(Method::GET)
                .uri("/api/v1/attendance/raw")
                .header(header::AUTHORIZATION, format!("Bearer {}", token))
                .body(Body::empty())
                .unwrap();
            let att_resp = app.clone().oneshot(att_req).await.unwrap();
            assert_eq!(att_resp.status(), StatusCode::OK);
            let att_json: serde_json::Value =
                serde_json::from_slice(&att_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
            let rows = att_json["data"].as_array().cloned().unwrap_or_default();
            if !rows.is_empty() {
                att_items = rows;
                break;
            }
        }
        assert!(!att_items.is_empty(), "Phải lấy được dữ liệu công thô từ Mock MCC");
        assert!(
            att_items.iter().any(|r| {
                r["enroll_id"] == 1
                    && r["employee_code"] == "NV001"
                    && r["full_name"] == "Nguyễn Văn Đầy Đủ"
                    && r["mcc_name"] == "NGUYEN VAN A"
            }),
            "Attendance raw phải join được mã NV001, Họ tên và Tên trên MCC theo enroll_id=1"
        );

        // Kiểm tra lọc verify_mode=fingerprint & limit=50 + export CSV
        let att_fp_req = Request::builder()
            .uri("/api/v1/attendance/raw?page=1&limit=50&verify_mode=fingerprint")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let att_fp_resp = app.clone().oneshot(att_fp_req).await.unwrap();
        assert_eq!(att_fp_resp.status(), StatusCode::OK);
        let att_fp_json: serde_json::Value =
            serde_json::from_slice(&att_fp_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(att_fp_json["meta"]["limit"], 50);
        assert!(att_fp_json["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["verify_mode"] == "fingerprint"));

        let att_exp_req = Request::builder()
            .uri("/api/v1/attendance/raw/export?verify_mode=fingerprint")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let att_exp_resp = app.clone().oneshot(att_exp_req).await.unwrap();
        assert_eq!(att_exp_resp.status(), StatusCode::OK);
        let att_csv = String::from_utf8_lossy(&att_exp_resp.into_body().collect().await.unwrap().to_bytes()).to_string();
        assert!(att_csv.contains("Thời gian chấm"));

        // 6. Soft-delete -> Trash -> Purge MCC -> Restore
        let del_emp_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees/bulk-delete")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "employee_ids": [emp_id] }).to_string()))
            .unwrap();
        assert_eq!(app.clone().oneshot(del_emp_req).await.unwrap().status(), StatusCode::OK);

        let trash_req = Request::builder()
            .method(Method::GET)
            .uri("/api/v1/employees/trash")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let trash_resp = app.clone().oneshot(trash_req).await.unwrap();
        assert_eq!(trash_resp.status(), StatusCode::OK);
        let trash_json: serde_json::Value =
            serde_json::from_slice(&trash_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert!(trash_json["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == emp_id));

        let purge_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees/trash/purge-mcc")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "employee_ids": [emp_id], "device_ids": [dev_id] }).to_string(),
            ))
            .unwrap();
        assert_eq!(app.clone().oneshot(purge_req).await.unwrap().status(), StatusCode::OK);

        let restore_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees/trash/restore")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "employee_ids": [emp_id] }).to_string()))
            .unwrap();
        assert_eq!(app.clone().oneshot(restore_req).await.unwrap().status(), StatusCode::OK);

        // 7. Kiểm tra import-template, lọc has_biometric=true, và xóa vĩnh viễn trong Thùng rác
        let tpl_req = Request::builder()
            .uri("/api/v1/employees/import-template")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let tpl_resp = app.clone().oneshot(tpl_req).await.unwrap();
        assert_eq!(tpl_resp.status(), StatusCode::OK);
        let tpl_text = String::from_utf8_lossy(&tpl_resp.into_body().collect().await.unwrap().to_bytes()).to_string();
        assert!(tpl_text.contains("Tên trên MCC"));

        let bio_req = Request::builder()
            .uri("/api/v1/employees?has_biometric=true")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let bio_resp = app.clone().oneshot(bio_req).await.unwrap();
        assert_eq!(bio_resp.status(), StatusCode::OK);

        // Xóa mềm lại rồi xóa vĩnh viễn khỏi DB
        let del_again = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees/bulk-delete")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "employee_ids": [emp_id] }).to_string()))
            .unwrap();
        assert_eq!(app.clone().oneshot(del_again).await.unwrap().status(), StatusCode::OK);

        let hard_del = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees/trash/delete-permanent")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "employee_ids": [emp_id] }).to_string()))
            .unwrap();
        let hard_resp = app.clone().oneshot(hard_del).await.unwrap();
        assert_eq!(hard_resp.status(), StatusCode::OK);
        let hard_json: serde_json::Value =
            serde_json::from_slice(&hard_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(hard_json["data"]["deleted"], 1);
    }

    #[tokio::test]
    async fn test_tc_s7_dashboard_summary_and_attendance_reports() {
        let (state, _dir) = setup_test_state(200, 200).await;
        let app = build_router(state.clone());
        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // Tạo phòng ban + nhân viên (có đủ full_name và mcc_name)
        let dept_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/departments")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "code": "KD", "name": "Kinh Doanh" }).to_string()))
            .unwrap();
        let dept_resp = app.clone().oneshot(dept_req).await.unwrap();
        let dept_json: serde_json::Value =
            serde_json::from_slice(&dept_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let dept_id = dept_json["data"]["id"].as_str().unwrap().to_string();

        let emp_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/employees")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "employee_code": "KD01",
                    "enroll_id": 1,
                    "full_name": "Trần Thị B",
                    "mcc_name": "TRAN THI B",
                    "department_id": dept_id
                })
                .to_string(),
            ))
            .unwrap();
        assert_eq!(app.clone().oneshot(emp_req).await.unwrap().status(), StatusCode::CREATED);

        // Tạo Mock MCC & pull logs
        let dev_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/devices")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "device_code": "MCC_REP",
                    "name": "Máy Báo Cáo",
                    "driver_type": "zkteco_tcp",
                    "ip_address": "mock",
                    "port": 4370
                })
                .to_string(),
            ))
            .unwrap();
        let dev_resp = app.clone().oneshot(dev_req).await.unwrap();
        let dev_json: serde_json::Value =
            serde_json::from_slice(&dev_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let dev_id = dev_json["data"]["id"].as_str().unwrap().to_string();

        let pull_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/devices/{}/pull-logs", dev_id))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.clone().oneshot(pull_req).await.unwrap().status(), StatusCode::ACCEPTED);

        // Chờ có ít nhất 1 lượt chấm công
        for _ in 0..30 {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let r = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/api/v1/dashboard/summary")
                        .header(header::AUTHORIZATION, format!("Bearer {}", token))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let j: serde_json::Value =
                serde_json::from_slice(&r.into_body().collect().await.unwrap().to_bytes()).unwrap();
            if j["data"]["total_raw_logs"].as_i64().unwrap_or(0) > 0 {
                assert_eq!(j["data"]["total_employees"], 1);
                assert_eq!(j["data"]["total_departments"], 1);
                assert_eq!(j["data"]["devices_total"], 1);
                assert_eq!(j["data"]["daily_punch_trend"].as_array().unwrap().len(), 7);
                break;
            }
        }

        // Kiểm tra GET /api/v1/reports/attendance
        let rep_req = Request::builder()
            .uri("/api/v1/reports/attendance")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let rep_resp = app.clone().oneshot(rep_req).await.unwrap();
        assert_eq!(rep_resp.status(), StatusCode::OK);
        let rep_json: serde_json::Value =
            serde_json::from_slice(&rep_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let rows = rep_json["data"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["full_name"], "Trần Thị B");
        assert_eq!(rows[0]["mcc_name"], "TRAN THI B");
        assert!(rows[0]["worked_days"].as_i64().unwrap_or(0) >= 1);

        // Kiểm tra Export CSV
        let exp_req = Request::builder()
            .uri("/api/v1/reports/attendance/export")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let exp_resp = app.clone().oneshot(exp_req).await.unwrap();
        assert_eq!(exp_resp.status(), StatusCode::OK);
        let csv_bytes = exp_resp.into_body().collect().await.unwrap().to_bytes();
        let csv_text = String::from_utf8_lossy(&csv_bytes);
        assert!(csv_text.contains("Trần Thị B"));
        assert!(csv_text.contains("TRAN THI B"));
    }

    #[tokio::test]
    async fn test_tc_s8_sequential_pull_all_and_autosync() {
        let (state, _dir) = setup_test_state(200, 200).await;
        let app = build_router(state.clone());
        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // 1. Khi chưa có MCC active: run_auto_pull_job phải ghi System Warning và cập nhật last_pull_at
        scheduler::run_auto_pull_job(&state, None, "AutoSyncEmptyTest").await;
        let (warn_logs, _) = state
            .db
            .query_system_logs(&[LogCategory::System], Some(LogLevel::Warn), None, 10, 0)
            .await
            .unwrap();
        assert!(
            warn_logs.iter().any(|l| l.message.contains("AutoSyncEmptyTest")),
            "Phải ghi log cảnh báo khi chưa có MCC kích hoạt"
        );
        let sched_after_empty = state.db.get_automation_schedule().await.unwrap();
        assert!(sched_after_empty.last_pull_at.is_some());

        // 2. Tạo 1 MCC lỗi (offline) + 1 MCC Mock -> gọi POST /api/v1/devices/pull-all-logs tuần tự
        for (code, name, ip, port) in [
            ("MCC_ERR_SEQ", "Máy Lỗi Tuần Tự", "127.0.0.1", 59997),
            ("MCC_OK_SEQ", "Máy Mock Tuần Tự", "mock", 4370),
        ] {
            let req = Request::builder()
                .method(Method::POST)
                .uri("/api/v1/devices")
                .header(header::AUTHORIZATION, format!("Bearer {}", token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "device_code": code,
                        "name": name,
                        "driver_type": "zkteco_tcp",
                        "ip_address": ip,
                        "port": port
                    })
                    .to_string(),
                ))
                .unwrap();
            assert_eq!(app.clone().oneshot(req).await.unwrap().status(), StatusCode::CREATED);
        }

        let pull_all_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/devices/pull-all-logs")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let pull_all_resp = app.clone().oneshot(pull_all_req).await.unwrap();
        assert_eq!(pull_all_resp.status(), StatusCode::ACCEPTED);

        // Chờ tác vụ tuần tự chạy xong máy lỗi rồi sang máy Mock
        let mut completed = false;
        for _ in 0..40 {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let (logs, _) = state
                .db
                .query_system_logs(&[LogCategory::Attendance], None, None, 20, 0)
                .await
                .unwrap();
            if logs.iter().any(|l| l.message.contains("Hoàn tất tải công tuần tự: 1/2 máy thành công")) {
                completed = true;
                break;
            }
        }
        assert!(completed, "Phải hoàn tất tải công tuần tự 1/2 máy thành công, 1 lỗi");
        let notif_req = Request::builder()
            .uri("/api/v1/notifications")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .body(Body::empty())
            .unwrap();
        let notif_resp = app.clone().oneshot(notif_req).await.unwrap();
        let notif_json: serde_json::Value =
            serde_json::from_slice(&notif_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert!(
            notif_json["data"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["title"] == "Hoàn tất tải công tuần tự"),
            "Phải tạo thông báo SSE khi tải công hoàn tất"
        );
    }

    #[tokio::test]
    async fn test_tc_s9_settings_users_shifts_holidays() {
        let (state, _dir) = setup_test_state(200, 200).await;
        let app = build_router(state.clone());
        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // 1. Tạo User HR & kiểm tra danh sách + đổi mật khẩu
        let cu_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/users")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "username": "hr_user_test9",
                    "password": "password123",
                    "full_name": "Nhân sự A",
                    "role": "hr"
                })
                .to_string(),
            ))
            .unwrap();
        let cu_resp = app.clone().oneshot(cu_req).await.unwrap();
        assert_eq!(cu_resp.status(), StatusCode::CREATED);
        let cu_json: serde_json::Value =
            serde_json::from_slice(&cu_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let uid = cu_json["data"]["id"].as_str().unwrap().to_string();

        let lu_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/users")
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(lu_resp.status(), StatusCode::OK);

        let rp_req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/users/{}/reset-password", uid))
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "new_password": "newpass456" }).to_string()))
            .unwrap();
        assert_eq!(app.clone().oneshot(rp_req).await.unwrap().status(), StatusCode::OK);

        // 2. CRUD Ca làm việc & Ngày lễ
        let sh_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/shifts")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "code": "HC",
                    "name": "Ca Hành Chính",
                    "shift_type": "fixed",
                    "start_time": "08:00",
                    "end_time": "17:00",
                    "required_hours": 8.0
                })
                .to_string(),
            ))
            .unwrap();
        let sh_resp = app.clone().oneshot(sh_req).await.unwrap();
        assert_eq!(sh_resp.status(), StatusCode::CREATED);
        let sh_json: serde_json::Value =
            serde_json::from_slice(&sh_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let sh_id = sh_json["data"]["id"].as_str().unwrap().to_string();

        let hol_req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/holidays")
            .header(header::AUTHORIZATION, format!("Bearer {}", token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "date": "2026-09-02",
                    "name": "Quốc khánh",
                    "ot_multiplier": 3.0
                })
                .to_string(),
            ))
            .unwrap();
        let hol_resp = app.clone().oneshot(hol_req).await.unwrap();
        assert_eq!(hol_resp.status(), StatusCode::CREATED);
        let hol_json: serde_json::Value =
            serde_json::from_slice(&hol_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let hol_id = hol_json["data"]["id"].as_str().unwrap().to_string();

        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::DELETE)
                        .uri(format!("/api/v1/shifts/{}", sh_id))
                        .header(header::AUTHORIZATION, format!("Bearer {}", token))
                        .body(Body::empty())
                        .unwrap()
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::DELETE)
                        .uri(format!("/api/v1/holidays/{}", hol_id))
                        .header(header::AUTHORIZATION, format!("Bearer {}", token))
                        .body(Body::empty())
                        .unwrap()
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_tc_s10_timesheets_leaves_closures_and_xlsx() {
        let (state, _dir) = setup_test_state(200, 200).await;
        let app = build_router(state.clone());
        let (_, admin_json) = login_as(&app, "admin", "admin123").await;
        let token = admin_json["data"]["access_token"].as_str().unwrap().to_string();

        // Tạo Ca, Nhân viên (enroll_id=1), Đơn phép năm & Duyệt phép
        let sh_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/shifts")
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "code": "CA1",
                            "name": "Ca Sáng",
                            "shift_type": "fixed",
                            "start_time": "08:00",
                            "end_time": "17:00"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let sh_id = serde_json::from_slice::<serde_json::Value>(&sh_resp.into_body().collect().await.unwrap().to_bytes()).unwrap()["data"]["id"]
            .as_str()
            .unwrap()
            .to_string();

        let emp_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/employees")
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "employee_code": "TS01",
                            "enroll_id": 1,
                            "full_name": "Lê Văn Công",
                            "mcc_name": "LE VAN CONG",
                            "default_shift_id": sh_id
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let emp_id = serde_json::from_slice::<serde_json::Value>(&emp_resp.into_body().collect().await.unwrap().to_bytes()).unwrap()["data"]["id"]
            .as_str()
            .unwrap()
            .to_string();

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let ym = chrono::Local::now().format("%Y-%m").to_string();

        // Tạo đơn nghỉ phép & duyệt -> trừ quỹ phép năm (12 -> 11)
        let lv_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/leaves")
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "employee_id": emp_id,
                            "leave_type": "annual",
                            "start_date": today,
                            "end_date": today,
                            "total_days": 1.0,
                            "reason": "Việc gia đình"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(lv_resp.status(), StatusCode::CREATED);
        let lv_id = serde_json::from_slice::<serde_json::Value>(&lv_resp.into_body().collect().await.unwrap().to_bytes()).unwrap()["data"]["id"]
            .as_str()
            .unwrap()
            .to_string();

        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri(format!("/api/v1/leaves/{}/decide", lv_id))
                        .header(header::AUTHORIZATION, format!("Bearer {}", token))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(serde_json::json!({ "status": "approved" }).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );

        let emp_after = state.db.get_employee(&emp_id).await.unwrap().unwrap();
        assert_eq!(emp_after.annual_leave_balance, 11.0);

        // Tính công ngày -> Bảng công ngày -> Điều chỉnh -> Ma trận tháng & Xuất .xlsx -> Chốt công tháng
        let calc_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/timesheets/calculate")
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "date_from": today, "date_to": today }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(calc_resp.status(), StatusCode::OK);

        let daily_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/timesheets/daily?date_from={}&date_to={}", today, today))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let daily_json: serde_json::Value =
            serde_json::from_slice(&daily_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let ts_id = daily_json["data"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(daily_json["data"][0]["symbol"], "P");

        // Điều chỉnh tay trước khi chốt tháng
        let adj_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/v1/timesheets/daily/{}/adjust", ts_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "symbol": "X", "work_units": 1.0, "reason": "Đi làm bù" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(adj_resp.status(), StatusCode::OK);

        // Kiểm tra ma trận tháng & xuất .xlsx (magic bytes PK\x03\x04)
        let xlsx_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/reports/monthly-matrix/export-xlsx?year_month={}", ym))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(xlsx_resp.status(), StatusCode::OK);
        let xlsx_bytes = xlsx_resp.into_body().collect().await.unwrap().to_bytes();
        assert!(xlsx_bytes.starts_with(b"PK\x03\x04"), "File .xlsx phải là gói ZIP OOXML hợp lệ");

        // Chốt tháng -> không cho điều chỉnh nữa -> Mở khóa lại
        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/monthly-closures")
                        .header(header::AUTHORIZATION, format!("Bearer {}", token))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(serde_json::json!({ "year_month": ym }).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status(),
            StatusCode::CREATED
        );

        let blocked_adj = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/v1/timesheets/daily/{}/adjust", ts_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "symbol": "V", "reason": "Thử sửa sau khi chốt" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked_adj.status(), StatusCode::BAD_REQUEST);

        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::DELETE)
                        .uri(format!("/api/v1/monthly-closures/{}", ym))
                        .header(header::AUTHORIZATION, format!("Bearer {}", token))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn test_tc_s11_security_ip_login_limit_ddos_and_prev_month_matrix_xlsx() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let pool = &state.db;
        let app = build_router(state.clone());

        let (login_status, login_body) = login_as(&app, "admin", "admin123").await;
        assert_eq!(login_status, StatusCode::OK);
        let admin_token = login_body["data"]["access_token"].as_str().unwrap().to_string();

        // 1. Limit login 5 lan -> block IP 30 phut
        let attacker_ip = "203.0.113.10";
        let attacker_addr: SocketAddr = "203.0.113.10:12345".parse().unwrap();
        for i in 1..=5 {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/auth/login")
                        .extension(axum::extract::ConnectInfo(attacker_addr))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(
                            serde_json::json!({ "username": "admin", "password": "WrongPassword!" }).to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            if i < 5 {
                assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
            } else {
                assert!(
                    res.status() == StatusCode::TOO_MANY_REQUESTS || res.status() == StatusCode::FORBIDDEN,
                    "Lan thu 5 phai bi block IP, status={}",
                    res.status()
                );
            }
        }

        // Lan thu 6 du dung mat khau van bi chan
        let blocked_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/auth/login")
                    .extension(axum::extract::ConnectInfo(attacker_addr))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "username": "admin", "password": "admin123" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            blocked_login.status() == StatusCode::TOO_MANY_REQUESTS
                || blocked_login.status() == StatusCode::FORBIDDEN,
            "Lan thu 6 van phai bi chan, status={}",
            blocked_login.status()
        );

        // Admin xem danh sach IP bi chan & go chan
        let sec_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/security/ips")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sec_res.status(), StatusCode::OK);
        let sec_bytes = axum::body::to_bytes(sec_res.into_body(), usize::MAX).await.unwrap();
        let sec_json: serde_json::Value = serde_json::from_slice(&sec_bytes).unwrap();
        let blocked_list = sec_json["data"]["blocked"].as_array().unwrap();
        assert!(blocked_list.iter().any(|b| b["ip"].as_str() == Some(attacker_ip)));

        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/security/ips/unblock")
                        .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(serde_json::json!({ "ip": attacker_ip }).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );

        // Sau khi go chan, dang nhap dung mat khau thanh cong
        let ok_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/auth/login")
                    .extension(axum::extract::ConnectInfo(attacker_addr))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "username": "admin", "password": "admin123" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_login.status(), StatusCode::OK);

        // 2. Chan IP thu cong
        let manual_ip = "198.51.100.77";
        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/security/ips/block")
                        .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(
                            serde_json::json!({ "ip": manual_ip, "reason": "Test block", "minutes": 30 })
                                .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );

        // 3. Ma tran thang truoc tu dong tinh cong + xuat Excel 3 sheet
        assert_eq!(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/employees")
                        .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(
                            serde_json::json!({
                                "employee_code": "NV_PREV01",
                                "enroll_id": 9101,
                                "full_name": "Nguyen Thang Truoc",
                                "mcc_name": "ThangTruoc",
                                "status": "active"
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap()
                .status(),
            StatusCode::CREATED
        );

        let dev_id = uuid::Uuid::new_v4().to_string();
        if let db_layer::DbPool::Sqlite(p) = &pool {
            sqlx::query("INSERT INTO devices (id, name, ip_address, port, model, status) VALUES (?, 'MCC Test', '127.0.0.1', 4370, 'mock', 'online')")
                .bind(&dev_id)
                .execute(p)
                .await
                .unwrap();
            sqlx::query("INSERT INTO raw_attendance_logs (device_id, enroll_id, punch_time, verify_mode, status) VALUES (?, 9101, '2025-11-10T08:00:00+07:00', 1, 0), (?, 9101, '2025-11-10T18:30:00+07:00', 1, 1)")
                .bind(&dev_id)
                .bind(&dev_id)
                .execute(p)
                .await
                .unwrap();
        }

        let mat_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/reports/monthly-matrix?year_month=2025-11")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mat_res.status(), StatusCode::OK);
        let mat_bytes = axum::body::to_bytes(mat_res.into_body(), usize::MAX).await.unwrap();
        let mat_json: serde_json::Value = serde_json::from_slice(&mat_bytes).unwrap();
        let mat_rows = mat_json["data"]["rows"].as_array().unwrap();
        assert!(!mat_rows.is_empty());
        assert!(mat_rows[0]["total_work_units"].as_f64().unwrap_or(0.0) >= 1.0);

        let xlsx_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/reports/monthly-matrix/export-xlsx?year_month=2025-11")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(xlsx_res.status(), StatusCode::OK);
        let xlsx_bytes = axum::body::to_bytes(xlsx_res.into_body(), usize::MAX).await.unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(xlsx_bytes)).unwrap();
        assert!(archive.by_name("xl/worksheets/sheet1.xml").is_ok());
        assert!(archive.by_name("xl/worksheets/sheet2.xml").is_ok());
        assert!(archive.by_name("xl/worksheets/sheet3.xml").is_ok());
        let mut wb_xml = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("xl/workbook.xml").unwrap(), &mut wb_xml).unwrap();
        assert!(wb_xml.contains("MaTran_Thang"));
        assert!(wb_xml.contains("TongHop_Cong_OT"));
        assert!(wb_xml.contains("ChiTiet_VaoRa"));
    }

    #[tokio::test]
    async fn test_tc_s12_manager_rbac_and_mcc_password() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let pool = &state.db;
        let app = build_router(state.clone());
        let (_, admin_body) = login_as(&app, "admin", "admin123").await;
        let admin_token = admin_body["data"]["access_token"].as_str().unwrap().to_string();

        // Admin tạo 2 Manager và 1 HR
        let mgr1_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "mgr1",
                            "password": "password123",
                            "full_name": "Manager 1",
                            "role": "manager"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mgr1_res.status(), StatusCode::CREATED);

        let mgr2_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "mgr2",
                            "password": "password123",
                            "full_name": "Manager 2",
                            "role": "manager"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mgr2_res.status(), StatusCode::CREATED);
        let mgr2_body: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(mgr2_res.into_body(), usize::MAX).await.unwrap()).unwrap();
        let mgr2_id = mgr2_body["data"]["id"].as_str().unwrap().to_string();

        let hr_id = pool
            .find_user_by_username("hr_user")
            .await
            .unwrap()
            .unwrap()
            .id;

        let (_, mgr1_login) = login_as(&app, "mgr1", "password123").await;
        let mgr1_token = mgr1_login["data"]["access_token"].as_str().unwrap().to_string();
        let (_, hr_login) = login_as(&app, "hr_user", "hr123456").await;
        let hr_token = hr_login["data"]["access_token"].as_str().unwrap().to_string();

        // Manager không được phân quyền user (tạo manager/admin -> 403)
        let bad_role = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header(header::AUTHORIZATION, format!("Bearer {}", mgr1_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "mgr3",
                            "password": "password123",
                            "full_name": "Manager 3",
                            "role": "manager"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_role.status(), StatusCode::FORBIDDEN);

        // Manager không được đổi mật khẩu Manager khác -> 403
        let bad_reset = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/users/{}/reset-password", mgr2_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", mgr1_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::json!({ "new_password": "newpass456" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_reset.status(), StatusCode::FORBIDDEN);

        // Manager đổi được mật khẩu HR -> 200
        let ok_reset = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/users/{}/reset-password", hr_id))
                    .header(header::AUTHORIZATION, format!("Bearer {}", mgr1_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::json!({ "new_password": "newpass456" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_reset.status(), StatusCode::OK);

        // Manager tạo nhân viên có mcc_password, HR không xem được mcc_password
        let emp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/employees")
                    .header(header::AUTHORIZATION, format!("Bearer {}", mgr1_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "employee_code": "NV888",
                            "enroll_id": 888,
                            "full_name": "Test Pass",
                            "mcc_password": "4567"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(emp_res.status(), StatusCode::CREATED);
        let emp_body: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(emp_res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(emp_body["data"]["mcc_password"], "4567");

        let hr_list = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/employees?search=NV888")
                    .header(header::AUTHORIZATION, format!("Bearer {}", hr_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let hr_list_body: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(hr_list.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert!(hr_list_body["data"][0]["mcc_password"].is_null());
    }

    #[tokio::test]
    async fn test_tc_s13_auto_calculate_timesheets_on_sync() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let pool = &state.db;
        let emp = pool
            .create_employee(
                &shared_types::CreateEmployeeRequest {
                    employee_code: "NV901".to_string(),
                    enroll_id: 901,
                    full_name: "Auto Sync User".to_string(),
                    mcc_name: None,
                    mcc_password: None,
                    department_id: None,
                    default_shift_id: None,
                    position: None,
                    phone: None,
                    email: None,
                    status: None,
                    joined_at: None,
                    card_number: None,
                },
                None,
            )
            .await
            .unwrap();
        let dev = pool
            .create_device(&shared_types::CreateDeviceRequest {
                device_code: None,
                name: "MCC-Auto".to_string(),
                serial_number: None,
                ip_address: "192.168.1.90".to_string(),
                port: Some(4370),
                mac_address: None,
                driver_type: "zkteco_tcp".to_string(),
                comm_password: None,
                location_area: None,
                time_offset_minutes: None,
            })
            .await
            .unwrap();

        let today = chrono::Local::now().date_naive();
        let today_str = today.format("%Y-%m-%d").to_string();
        let logs = vec![shared_types::RawLogInput {
            enroll_id: emp.enroll_id,
            punch_time: format!("{}T08:05:00+07:00", today_str),
            verify_mode: "fingerprint".to_string(),
            in_out_state: Some(0),
        }];
        let (added, _) = pool.insert_raw_logs_batch(&dev.id, &logs).await.unwrap();
        assert_eq!(added, 1);

        devices::auto_calculate_timesheets_for_logs(&state, &logs).await;

        let (rows, total) = pool
            .query_daily_timesheets(
                &shared_types::DailyTimesheetQuery {
                    date_from: Some(today_str.clone()),
                    date_to: Some(today_str),
                    department_id: None,
                    status: None,
                    search: Some("NV901".to_string()),
                    page: Some(1),
                    limit: Some(20),
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(total, 1);
        assert_eq!(rows[0].employee_code, "NV901");
        assert!(rows[0].check_in.is_some());
    }

    #[tokio::test]
    async fn test_tc_s14_default_shift_protected_and_auto_assigned() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let pool = &state.db;
        let app = build_router(state.clone());
        let (_, admin_body) = login_as(&app, "admin", "admin123").await;
        let admin_token = admin_body["data"]["access_token"].as_str().unwrap().to_string();

        // 1. Default shift exists with 08:00-17:00 and break 12:00-13:00
        let shifts = pool.list_shifts().await.unwrap();
        let def_shift = shifts
            .iter()
            .find(|s| s.id == db_layer::DEFAULT_SHIFT_ID)
            .expect("Default shift must be seeded");
        assert_eq!(def_shift.start_time, "08:00");
        assert_eq!(def_shift.end_time, "17:00");
        assert_eq!(def_shift.break_start.as_deref(), Some("12:00"));
        assert_eq!(def_shift.break_end.as_deref(), Some("13:00"));

        // 2. Deleting default shift is rejected (400)
        let del_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri(format!("/api/v1/shifts/{}", db_layer::DEFAULT_SHIFT_ID))
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::BAD_REQUEST);

        // 3. Updating / renaming default shift succeeds (PUT /api/v1/shifts/:id)
        let upd_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri(format!("/api/v1/shifts/{}", db_layer::DEFAULT_SHIFT_ID))
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "code": "CA_CHUAN",
                            "name": "Ca chuẩn công ty",
                            "shift_type": "fixed",
                            "start_time": "08:00",
                            "end_time": "17:00",
                            "break_start": "12:00",
                            "break_end": "13:00",
                            "required_hours": 8.0,
                            "grace_late_minutes": 15,
                            "grace_early_minutes": 15,
                            "round_minutes": 0,
                            "ot_min_minutes": 30,
                            "is_overnight": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(upd_res.status(), StatusCode::OK);
        let upd_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(upd_res.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(upd_json["data"]["name"], "Ca chuẩn công ty");
        assert_eq!(upd_json["data"]["code"], "CA_CHUAN");

        // 4. Creating an employee without specifying default_shift_id auto-assigns default-shift
        let emp = pool
            .create_employee(
                &shared_types::CreateEmployeeRequest {
                    employee_code: "NV902".to_string(),
                    enroll_id: 902,
                    full_name: "Auto Shift Emp".to_string(),
                    mcc_name: None,
                    mcc_password: None,
                    department_id: None,
                    default_shift_id: None,
                    position: None,
                    phone: None,
                    email: None,
                    status: None,
                    joined_at: None,
                    card_number: None,
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(emp.default_shift_id.as_deref(), Some(db_layer::DEFAULT_SHIFT_ID));
    }

    #[tokio::test]
    async fn test_tc_s15_advanced_shift_schedules_weekday_and_date_range() {
        let (state, _dir) = setup_test_state(100, 100).await;
        let pool = &state.db;
        let app = build_router(state.clone());
        let (_, admin_body) = login_as(&app, "admin", "admin123").await;
        let admin_token = admin_body["data"]["access_token"].as_str().unwrap().to_string();

        // Create Ca 1 (06:00-12:00) and Ca 2 (12:00-18:00)
        let ca1 = pool
            .create_shift(&shared_types::CreateShiftRequest {
                code: "CA1".to_string(),
                name: "Ca 1 (06-12)".to_string(),
                shift_type: "fixed".to_string(),
                start_time: "06:00".to_string(),
                end_time: "12:00".to_string(),
                break_start: None,
                break_end: None,
                required_hours: Some(6.0),
                grace_late_minutes: Some(15),
                grace_early_minutes: Some(15),
                round_minutes: Some(0),
                ot_min_minutes: Some(30),
                is_overnight: Some(false),
            })
            .await
            .unwrap();
        let ca2 = pool
            .create_shift(&shared_types::CreateShiftRequest {
                code: "CA2".to_string(),
                name: "Ca 2 (12-18)".to_string(),
                shift_type: "fixed".to_string(),
                start_time: "12:00".to_string(),
                end_time: "18:00".to_string(),
                break_start: None,
                break_end: None,
                required_hours: Some(6.0),
                grace_late_minutes: Some(15),
                grace_early_minutes: Some(15),
                round_minutes: Some(0),
                ot_min_minutes: Some(30),
                is_overnight: Some(false),
            })
            .await
            .unwrap();

        let emp = pool
            .create_employee(
                &shared_types::CreateEmployeeRequest {
                    employee_code: "NV903".to_string(),
                    enroll_id: 903,
                    full_name: "Rotate Shift Emp".to_string(),
                    mcc_name: None,
                    mcc_password: None,
                    department_id: None,
                    default_shift_id: None,
                    position: None,
                    phone: None,
                    email: None,
                    status: None,
                    joined_at: None,
                    card_number: None,
                },
                None,
            )
            .await
            .unwrap();

        // Weekday rules: T7+CN (6,7) -> Ca 1; T2-T6 (1..5) -> Ca 2
        let res1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/shift-schedules/bulk")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "employee_ids": [emp.id],
                            "shift_id": ca1.id,
                            "schedule_type": "weekday",
                            "weekdays": [6, 7]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res1.status(), StatusCode::CREATED);

        let res2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/shift-schedules/bulk")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "employee_ids": [emp.id],
                            "shift_id": ca2.id,
                            "schedule_type": "weekday",
                            "weekdays": [1, 2, 3, 4, 5]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res2.status(), StatusCode::CREATED);

        // Date range override: 2026-12-01..2026-12-03 -> Ca 1 (overrides weekday Ca 2 on Tue 2026-12-01)
        let res3 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/shift-schedules/bulk")
                    .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "employee_ids": [emp.id],
                            "shift_id": ca1.id,
                            "schedule_type": "date_range",
                            "date_from": "2026-12-01",
                            "date_to": "2026-12-03"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res3.status(), StatusCode::CREATED);

        // Calculate timesheets for 2026-12-01 (Tue, date_range Ca1), 2026-12-04 (Fri, weekday Ca2), 2026-12-05 (Sat, weekday Ca1)
        pool.calculate_daily_timesheets(
            &shared_types::CalculateTimesheetsRequest {
                date_from: "2026-12-01".to_string(),
                date_to: "2026-12-05".to_string(),
                department_id: None,
                employee_id: Some(emp.id.clone()),
                debounce_minutes: Some(5),
            },
            None,
        )
        .await
        .unwrap();

        let (rows, _) = pool
            .query_daily_timesheets(
                &shared_types::DailyTimesheetQuery {
                    date_from: Some("2026-12-01".to_string()),
                    date_to: Some("2026-12-05".to_string()),
                    department_id: None,
                    status: None,
                    search: Some("NV903".to_string()),
                    page: Some(1),
                    limit: Some(20),
                },
                None,
            )
            .await
            .unwrap();

        let find_shift = |d: &str| rows.iter().find(|r| r.work_date == d).unwrap().shift_id.clone();
        assert_eq!(find_shift("2026-12-01").as_deref(), Some(ca1.id.as_str())); // Date range override
        assert_eq!(find_shift("2026-12-04").as_deref(), Some(ca2.id.as_str())); // Friday -> Ca 2
        assert_eq!(find_shift("2026-12-05").as_deref(), Some(ca1.id.as_str())); // Saturday -> Ca 1
    }
}
