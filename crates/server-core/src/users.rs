use crate::{auth::AuthUser, devices::log_device_action, AppState};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use db_layer::hash_password;
use shared_types::{
    ApiResponse, BlockIpRequest, CreateUserRequest, ResetUserPasswordRequest, Role,
    UnblockIpRequest, UpdateUserRequest,
};
use std::sync::Arc;

fn require_admin(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if auth.role != Role::Admin {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin mới có quyền quản lý tài khoản",
                None,
            ))
            .unwrap()),
        ));
    }
    Ok(())
}

fn require_admin_or_manager(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if !matches!(auth.role, Role::Admin | Role::Manager) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc Manager mới có quyền quản lý tài khoản",
                None,
            ))
            .unwrap()),
        ));
    }
    Ok(())
}

pub async fn list_users_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_admin_or_manager(&auth) {
        return err;
    }
    match state.db.list_users().await {
        Ok(users) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(users)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn create_user_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateUserRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_admin_or_manager(&auth) {
        return err;
    }
    if auth.role == Role::Manager && req.role != Role::Hr {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Manager không có quyền phân quyền Admin hoặc Manager",
                None,
            ))
            .unwrap()),
        );
    }
    let username = req.username.trim();
    if username.len() < 3 || req.password.len() < 6 || req.full_name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "INVALID_INPUT",
                "Tên đăng nhập >= 3 ký tự, mật khẩu >= 6 ký tự và Họ tên không được trống",
                None,
            ))
            .unwrap()),
        );
    }
    let Ok(pw_hash) = hash_password(&req.password) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("HASH_ERROR", "Không thể mã hóa mật khẩu", None)).unwrap()),
        );
    };
    let dept = req
        .managed_department_id
        .as_deref()
        .filter(|s| !s.trim().is_empty());
    match state
        .db
        .create_user(username, &pw_hash, req.full_name.trim(), req.role, dept)
        .await
    {
        Ok(id) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!("[{}] Tạo tài khoản '{}' (role={})", auth.username, username, req.role.as_str()),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "id": id }))).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("CREATE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn update_user_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_admin_or_manager(&auth) {
        return err;
    }
    if auth.role == Role::Manager {
        let Ok(Some(target)) = state.db.find_user_by_id(&id).await else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy tài khoản", None)).unwrap()),
            );
        };
        if target.role != req.role || matches!(target.role, Role::Admin | Role::Manager) {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::to_value(ApiResponse::err(
                    "FORBIDDEN",
                    "Manager không có quyền phân quyền hoặc sửa tài khoản Admin/Manager",
                    None,
                ))
                .unwrap()),
            );
        }
    }
    if req.full_name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Họ tên không được trống", None)).unwrap()),
        );
    }
    let dept = req
        .managed_department_id
        .as_deref()
        .filter(|s| !s.trim().is_empty());
    match state
        .db
        .update_user(&id, req.full_name.trim(), req.role, dept, req.is_active)
        .await
    {
        Ok(true) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!("[{}] Cập nhật tài khoản {} (role={}, active={})", auth.username, id, req.role.as_str(), req.is_active),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": true }))).unwrap()),
            )
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy tài khoản", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("UPDATE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn reset_user_password_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ResetUserPasswordRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin && auth.user_id != id {
        if auth.role == Role::Manager {
            let Ok(Some(target)) = state.db.find_user_by_id(&id).await else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy tài khoản", None)).unwrap()),
                );
            };
            if matches!(target.role, Role::Admin | Role::Manager) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::to_value(ApiResponse::err(
                        "FORBIDDEN",
                        "Manager không có quyền đổi mật khẩu của Admin hoặc Manager khác",
                        None,
                    ))
                    .unwrap()),
                );
            }
        } else {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::to_value(ApiResponse::err(
                    "FORBIDDEN",
                    "Không có quyền đặt lại mật khẩu tài khoản này",
                    None,
                ))
                .unwrap()),
            );
        }
    }
    if req.new_password.len() < 6 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "INVALID_INPUT",
                "Mật khẩu mới phải có ít nhất 6 ký tự",
                None,
            ))
            .unwrap()),
        );
    }
    let Ok(pw_hash) = hash_password(&req.new_password) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("HASH_ERROR", "Không thể mã hóa mật khẩu", None)).unwrap()),
        );
    };
    match state.db.update_user_password_by_id(&id, &pw_hash).await {
        Ok(true) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": true }))).unwrap()),
        ),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy tài khoản", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}


// --- Security IP Blocklist & Realtime IPs ---

pub async fn list_security_ips_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_admin(&auth) {
        return err;
    }
    let snap = state.rate_limiter.security_snapshot();
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(snap)).unwrap()),
    )
}

pub async fn block_ip_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<BlockIpRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_admin(&auth) {
        return err;
    }
    let ip = req.ip.trim();
    if ip.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Vui lòng nhập địa chỉ IP", None)).unwrap()),
        );
    }
    let mins = req.minutes.unwrap_or(30);
    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Admin chặn thủ công");
    let blocked = state.rate_limiter.block_ip(ip, reason, mins);
    log_device_action(
        &state,
        Some(&auth.user_id),
        None,
        &format!("[{}] Chặn IP {} trong {} phút ({})", auth.username, ip, mins, reason),
    )
    .await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(blocked)).unwrap()),
    )
}

pub async fn unblock_ip_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<UnblockIpRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_admin(&auth) {
        return err;
    }
    let ip = req.ip.trim();
    let removed = state.rate_limiter.unblock_ip(ip);
    log_device_action(
        &state,
        Some(&auth.user_id),
        None,
        &format!("[{}] Gỡ chặn IP {}", auth.username, ip),
    )
    .await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "unblocked": removed }))).unwrap()),
    )
}
