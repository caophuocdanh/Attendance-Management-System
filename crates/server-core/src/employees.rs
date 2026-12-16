use crate::{
    auth::AuthUser,
    devices::{log_device_action, log_device_error},
    AppState,
};
use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use device_drivers::resolve_driver;
use shared_types::{
    content_disposition_attachment, ApiResponse, BulkEmployeeActionRequest,
    CreateDepartmentRequest, CreateEmployeeRequest, EmployeeIdsRequest, EmployeeQuery,
    ImportEmployeesResult, ImportRowError, PaginationMeta, PurgeMccEmployeesRequest, Role,
    SyncEmployeesRequest, UpdateDepartmentRequest, UpdateEmployeeRequest,
};
use std::sync::Arc;

fn can_view_edit_mcc_password(role: Role) -> bool {
    matches!(role, Role::Admin | Role::Manager)
}

fn require_hr_or_admin(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if auth.role != Role::Admin && auth.role != Role::Hr {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc HR mới có quyền thao tác quản lý nhân sự / phòng ban",
                None,
            )).unwrap()),
        ));
    }
    Ok(())
}

// --- Departments ---

pub async fn list_departments_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.list_departments().await {
        Ok(items) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(items)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn create_department_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateDepartmentRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if req.code.trim().is_empty() || req.name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "VALIDATION_ERROR",
                "Mã phòng ban và Tên phòng ban không được để trống",
                None,
            )).unwrap()),
        );
    }
    match state.db.create_department(&req).await {
        Ok(dep) => (
            StatusCode::CREATED,
            Json(serde_json::to_value(ApiResponse::ok(dep)).unwrap()),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("CREATE_DEPT_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn update_department_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateDepartmentRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.update_department(&id, &req).await {
        Ok(Some(dep)) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(dep)).unwrap()),
        ),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy phòng ban", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("UPDATE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn delete_department_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.delete_department(&id).await {
        Ok(true) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": true }))).unwrap()),
        ),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy phòng ban", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

// --- Employees ---

pub async fn list_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<EmployeeQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(50).clamp(1, 500);

    match state.db.list_employees(&query, false, forced_dept).await {
        Ok((mut items, total)) => {
            if !can_view_edit_mcc_password(auth.role) {
                for item in &mut items {
                    item.mcc_password = None;
                }
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok_paginated(items, PaginationMeta { page, limit, total })).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn create_employee_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(mut req): Json<CreateEmployeeRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if !matches!(auth.role, Role::Admin | Role::Hr | Role::Manager) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Không có quyền thêm nhân viên",
                None,
            )).unwrap()),
        );
    }
    if auth.role == Role::Manager && auth.managed_department_id.is_some() {
        req.department_id = auth.managed_department_id.clone();
    }
    if !can_view_edit_mcc_password(auth.role) {
        req.mcc_password = None;
    }
    if req.employee_code.trim().is_empty() || req.full_name.trim().is_empty() || req.enroll_id <= 0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "VALIDATION_ERROR",
                "Mã NV, Họ tên và Enroll ID (> 0) là bắt buộc",
                None,
            )).unwrap()),
        );
    }
    match state.db.create_employee(&req, Some(&auth.user_id)).await {
        Ok(mut emp) => {
            if !can_view_edit_mcc_password(auth.role) {
                emp.mcc_password = None;
            }
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!(
                    "[{}] Thêm nhân viên '{}' (Mã: {}, Enroll ID: {})",
                    auth.username, emp.full_name, emp.employee_code, emp.enroll_id
                ),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(serde_json::to_value(ApiResponse::ok(emp)).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("CREATE_EMPLOYEE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn get_employee_detail_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.get_employee_detail(&id).await {
        Ok(Some(mut detail)) => {
            if auth.role == Role::Manager
                && auth.managed_department_id.is_some()
                && detail.employee.department_id != auth.managed_department_id
            {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::to_value(ApiResponse::err("FORBIDDEN", "Không có quyền xem nhân viên phòng ban khác", None)).unwrap()),
                );
            }
            if !can_view_edit_mcc_password(auth.role) {
                detail.employee.mcc_password = None;
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(detail)).unwrap()),
            )
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy nhân viên", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn update_employee_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateEmployeeRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if !matches!(auth.role, Role::Admin | Role::Hr | Role::Manager) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Không có quyền cập nhật nhân viên",
                None,
            )).unwrap()),
        );
    }
    if req.mcc_password.is_some() && !can_view_edit_mcc_password(auth.role) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc Manager mới có quyền sửa mật khẩu MCC của nhân viên",
                None,
            )).unwrap()),
        );
    }
    if auth.role == Role::Manager && auth.managed_department_id.is_some() {
        if let Ok(Some(cur)) = state.db.get_employee(&id).await {
            if cur.department_id != auth.managed_department_id {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::to_value(ApiResponse::err(
                        "FORBIDDEN",
                        "Không có quyền sửa nhân viên phòng ban khác",
                        None,
                    )).unwrap()),
                );
            }
        }
    }
    if req.employee_code.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Mã nhân viên không được để trống", None)).unwrap()),
        );
    }
    if req.full_name.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Họ tên nhân viên không được để trống", None)).unwrap()),
        );
    }
    if req.enroll_id.is_some_and(|v| v <= 0) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Enroll ID phải lớn hơn 0", None)).unwrap()),
        );
    }
    if req.fingerprint_count.is_some_and(|v| v < 0) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Số vân tay không hợp lệ", None)).unwrap()),
        );
    }
    if req
        .privilege
        .as_deref()
        .is_some_and(|p| !matches!(p, "user" | "admin"))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Quyền MCC chỉ nhận 'user' hoặc 'admin'", None)).unwrap()),
        );
    }
    match state.db.update_employee(&id, &req, Some(&auth.user_id)).await {
        Ok(Some(mut emp)) => {
            if !can_view_edit_mcc_password(auth.role) {
                emp.mcc_password = None;
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(emp)).unwrap()),
            )
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy nhân viên", None)).unwrap()),
        ),
        Err(e) => {
            let raw = e.to_string();
            let msg = if raw.contains("UNIQUE") || raw.contains("unique") || raw.contains("duplicate key") {
                "Mã nhân viên hoặc Enroll ID đã tồn tại trên nhân viên khác".to_string()
            } else {
                raw
            };
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(ApiResponse::err("UPDATE_FAILED", msg, None)).unwrap()),
            )
        }
    }
}

pub async fn bulk_action_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<BulkEmployeeActionRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if !matches!(auth.role, Role::Admin | Role::Hr | Role::Manager) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Không có quyền thao tác hàng loạt nhân viên",
                None,
            )).unwrap()),
        );
    }
    let allow_empty_ids = req.action == "assign_shift";
    if req.employee_ids.is_empty() && !allow_empty_ids {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("VALIDATION_ERROR", "Chưa chọn nhân viên nào", None)).unwrap()),
        );
    }

    match req.action.as_str() {
        "assign_department" => {
            let mut updated = 0u64;
            for eid in &req.employee_ids {
                if let Ok(Some(_)) = state
                    .db
                    .update_employee(
                        eid,
                        &UpdateEmployeeRequest {
                            employee_code: None,
                            enroll_id: None,
                            full_name: None,
                            mcc_name: None,
                            mcc_password: None,
                            department_id: req.department_id.clone().or(Some(String::new())),
                            default_shift_id: None,
                            position: None,
                            phone: None,
                            email: None,
                            status: None,
                            joined_at: None,
                            annual_leave_balance: None,
                            card_number: None,
                            fingerprint_count: None,
                            has_face: None,
                            privilege: None,
                        },
                        Some(&auth.user_id),
                    )
                    .await
                {
                    updated += 1;
                }
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": updated }))).unwrap()),
            )
        }
        "assign_shift" => {
            if req.employee_ids.is_empty() {
                let dept_scope = if auth.role == Role::Manager && auth.managed_department_id.is_some() {
                    auth.managed_department_id.as_deref()
                } else {
                    req.department_id.as_deref()
                };
                match state
                    .db
                    .bulk_assign_shift(
                        req.shift_id.as_deref(),
                        dept_scope,
                        req.only_unassigned.unwrap_or(false),
                    )
                    .await
                {
                    Ok(updated) => (
                        StatusCode::OK,
                        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": updated }))).unwrap()),
                    ),
                    Err(e) => (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
                    ),
                }
            } else {
                let mut updated = 0u64;
                for eid in &req.employee_ids {
                    if auth.role == Role::Manager && auth.managed_department_id.is_some() {
                        if let Ok(Some(cur)) = state.db.get_employee(eid).await {
                            if cur.department_id != auth.managed_department_id {
                                continue;
                            }
                        }
                    }
                    if let Ok(Some(_)) = state
                        .db
                        .update_employee(
                            eid,
                            &UpdateEmployeeRequest {
                                employee_code: None,
                                enroll_id: None,
                                full_name: None,
                                mcc_name: None,
                                mcc_password: None,
                                department_id: None,
                                default_shift_id: req.shift_id.clone().or(Some(String::new())),
                                position: None,
                                phone: None,
                                email: None,
                                status: None,
                                joined_at: None,
                                annual_leave_balance: None,
                                card_number: None,
                                fingerprint_count: None,
                                has_face: None,
                                privilege: None,
                            },
                            Some(&auth.user_id),
                        )
                        .await
                    {
                        updated += 1;
                    }
                }
                (
                    StatusCode::OK,
                    Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": updated }))).unwrap()),
                )
            }
        }
        "change_status" => {
            let mut updated = 0u64;
            for eid in &req.employee_ids {
                if let Ok(Some(_)) = state
                    .db
                    .update_employee(
                        eid,
                        &UpdateEmployeeRequest {
                            employee_code: None,
                            enroll_id: None,
                            full_name: None,
                            mcc_name: None,
                            mcc_password: None,
                            department_id: None,
                            default_shift_id: None,
                            position: None,
                            phone: None,
                            email: None,
                            status: req.status.clone(),
                            joined_at: None,
                            annual_leave_balance: None,
                            card_number: None,
                            fingerprint_count: None,
                            has_face: None,
                            privilege: None,
                        },
                        Some(&auth.user_id),
                    )
                    .await
                {
                    updated += 1;
                }
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": updated }))).unwrap()),
            )
        }
        "sync_to_device" => {
            let Some(ref dev_id) = req.device_id else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::to_value(ApiResponse::err("VALIDATION_ERROR", "Chưa chọn MCC đích", None)).unwrap()),
                );
            };
            let Ok(Some(dev)) = state.db.get_device(dev_id).await else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC", None)).unwrap()),
                );
            };
            let mut emps = Vec::new();
            for eid in &req.employee_ids {
                if let Ok(Some(e)) = state.db.get_employee(eid).await {
                    emps.push(e);
                }
            }
            let driver = resolve_driver(&dev);
            match driver.push_employees(&dev, &emps).await {
                Ok(pushed) => {
                    log_device_action(
                        &state,
                        Some(&auth.user_id),
                        Some(&dev.id),
                        &format!("[{}] Đẩy {} nhân viên xuống MCC '{}'", auth.username, pushed, dev.name),
                    )
                    .await;
                    (
                        StatusCode::OK,
                        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "pushed": pushed }))).unwrap()),
                    )
                }
                Err(e) => {
                    log_device_error(&state, &dev.id, &dev.name, &e.to_string()).await;
                    (
                        StatusCode::BAD_GATEWAY,
                        Json(serde_json::to_value(ApiResponse::err("SYNC_EMPLOYEES_FAILED", e.to_string(), None)).unwrap()),
                    )
                }
            }
        }
        _ => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_ACTION", "Hành động không hợp lệ", None)).unwrap()),
        ),
    }
}

pub async fn bulk_delete_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<EmployeeIdsRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.soft_delete_employees(&req.employee_ids).await {
        Ok(deleted) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!("[{}] Chuyển {} nhân viên vào Thùng rác MCC", auth.username, deleted),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": deleted }))).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn list_trash_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<EmployeeQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    match state.db.list_employees(&query, true, None).await {
        Ok((items, total)) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok_paginated(items, PaginationMeta { page, limit, total })).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn restore_trash_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<EmployeeIdsRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.restore_employees(&req.employee_ids).await {
        Ok(restored) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!("[{}] Khôi phục {} nhân viên từ Thùng rác", auth.username, restored),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "restored": restored }))).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn purge_mcc_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<PurgeMccEmployeesRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let mut enroll_ids = Vec::new();
    for eid in &req.employee_ids {
        if let Ok(Some(emp)) = state.db.get_employee(eid).await {
            enroll_ids.push(emp.enroll_id);
        }
    }
    if enroll_ids.is_empty() || req.device_ids.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("VALIDATION_ERROR", "Vui lòng chọn nhân viên và MCC cần xóa", None)).unwrap()),
        );
    }

    let mut total_purged = 0u64;
    let mut device_errors = Vec::new();
    for did in &req.device_ids {
        if let Ok(Some(dev)) = state.db.get_device(did).await {
            let driver = resolve_driver(&dev);
            match driver.delete_users_on_device(&dev, &enroll_ids).await {
                Ok(n) => {
                    total_purged += n;
                    log_device_action(
                        &state,
                        Some(&auth.user_id),
                        Some(&dev.id),
                        &format!("[{}] Xóa hẳn {} user trên MCC '{}'", auth.username, n, dev.name),
                    )
                    .await;
                }
                Err(e) => {
                    let msg = format!("{}: {}", dev.name, e);
                    log_device_error(&state, &dev.id, &dev.name, &msg).await;
                    device_errors.push(msg);
                }
            }
        }
    }

    let _ = state.db.mark_employees_mcc_deleted(&req.employee_ids).await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
            "purged_count": total_purged,
            "errors": device_errors
        }))).unwrap()),
    )
}

pub async fn sync_device_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<SyncEmployeesRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC", None)).unwrap()),
        );
    };

    let driver = resolve_driver(&dev);
    let overwrite = req.conflict.as_deref() == Some("overwrite");

    if req.direction == "push" {
        let Ok((emps, _)) = state
            .db
            .list_employees(
                &EmployeeQuery {
                    search: None,
                    department_id: None,
                    status: Some("active".to_string()),
                    has_biometric: None,
                    privilege: None,
                    default_shift_id: None,
                    page: Some(1),
                    limit: Some(500),
                },
                false,
                None,
            )
            .await
        else {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::to_value(ApiResponse::err("DB_ERROR", "Không tải được danh sách NV", None)).unwrap()),
            );
        };
        match driver.push_employees(&dev, &emps).await {
            Ok(pushed) => {
                log_device_action(
                    &state,
                    Some(&auth.user_id),
                    Some(&dev.id),
                    &format!("[{}] Đẩy {} nhân viên lên MCC '{}'", auth.username, pushed, dev.name),
                )
                .await;
                (
                    StatusCode::OK,
                    Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
                        "direction": "push",
                        "total": emps.len(),
                        "pushed": pushed
                    }))).unwrap()),
                )
            }
            Err(e) => {
                log_device_error(&state, &dev.id, &dev.name, &e.to_string()).await;
                (
                    StatusCode::BAD_GATEWAY,
                    Json(serde_json::to_value(ApiResponse::err("SYNC_PUSH_FAILED", e.to_string(), None)).unwrap()),
                )
            }
        }
    } else {
        match driver.pull_users(&dev).await {
            Ok(users) => {
                let mut added = 0u64;
                let mut updated = 0u64;
                let mut skipped = 0u64;
                for u in &users {
                    if let Ok(res) = state
                        .db
                        .upsert_employee_biometrics_from_device(
                            u.enroll_id,
                            &u.name,
                            u.password.as_deref(),
                            u.card_number.as_deref(),
                            u.fingerprint_count,
                            &u.privilege,
                            overwrite,
                        )
                        .await
                    {
                        match res {
                            "added" => added += 1,
                            "updated" => updated += 1,
                            _ => skipped += 1,
                        }
                    }
                }
                log_device_action(
                    &state,
                    Some(&auth.user_id),
                    Some(&dev.id),
                    &format!(
                        "[{}] Tải nhân viên từ MCC '{}': Tổng {} | Mới {} | Cập nhật {} | Bỏ qua {}",
                        auth.username, dev.name, users.len(), added, updated, skipped
                    ),
                )
                .await;
                (
                    StatusCode::OK,
                    Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
                        "direction": "pull",
                        "total": users.len(),
                        "added": added,
                        "updated": updated,
                        "skipped": skipped
                    }))).unwrap()),
                )
            }
            Err(e) => {
                log_device_error(&state, &dev.id, &dev.name, &e.to_string()).await;
                (
                    StatusCode::BAD_GATEWAY,
                    Json(serde_json::to_value(ApiResponse::err("SYNC_PULL_FAILED", e.to_string(), None)).unwrap()),
                )
            }
        }
    }
}

pub async fn import_employees_csv_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let mut csv_bytes: Option<Vec<u8>> = None;
    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("file") {
            if let Ok(b) = field.bytes().await {
                csv_bytes = Some(b.to_vec());
                break;
            }
        }
    }
    let Some(raw) = csv_bytes else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("MISSING_FILE", "Chưa chọn file CSV", None)).unwrap()),
        );
    };
    let text = String::from_utf8_lossy(&raw).trim_start_matches('\u{feff}').to_string();
    let depts = state.db.list_departments().await.unwrap_or_default();

    let mut total = 0usize;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let mut errors = Vec::new();

    for (idx, line) in text.lines().enumerate() {
        let row_num = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Bỏ qua dòng tiêu đề
        if idx == 0 && trimmed.to_lowercase().contains("enroll") {
            continue;
        }
        total += 1;
        let cols: Vec<&str> = trimmed.split(',').map(|c| c.trim().trim_matches('"')).collect();
        if cols.len() < 3 {
            errors.push(ImportRowError {
                row: row_num,
                message: "Thiếu cột bắt buộc (Mã NV, Enroll ID, Họ tên)".to_string(),
            });
            skipped += 1;
            continue;
        }
        let code = cols[0];
        let Ok(enroll_id) = cols[1].parse::<i64>() else {
            errors.push(ImportRowError {
                row: row_num,
                message: format!("Enroll ID không hợp lệ: '{}'", cols[1]),
            });
            skipped += 1;
            continue;
        };
        let full_name = cols[2];
        if code.is_empty() || full_name.is_empty() {
            errors.push(ImportRowError {
                row: row_num,
                message: "Mã NV hoặc Họ tên bị trống".to_string(),
            });
            skipped += 1;
            continue;
        }
        let (mcc_name, dept_name_or_code, position, phone) = if cols.len() >= 7 {
            (
                cols.get(3).copied().filter(|s| !s.is_empty()).map(str::to_string),
                cols.get(4).copied().unwrap_or(""),
                cols.get(5).copied().filter(|s| !s.is_empty()).map(str::to_string),
                cols.get(6).copied().filter(|s| !s.is_empty()).map(str::to_string),
            )
        } else {
            (
                None,
                cols.get(3).copied().unwrap_or(""),
                cols.get(4).copied().filter(|s| !s.is_empty()).map(str::to_string),
                cols.get(5).copied().filter(|s| !s.is_empty()).map(str::to_string),
            )
        };
        let dept_id = if dept_name_or_code.is_empty() {
            None
        } else {
            depts
                .iter()
                .find(|d| {
                    d.code.eq_ignore_ascii_case(dept_name_or_code)
                        || d.name.eq_ignore_ascii_case(dept_name_or_code)
                })
                .map(|d| d.id.clone())
        };

        match state
            .db
            .create_employee(
                &CreateEmployeeRequest {
                    employee_code: code.to_string(),
                    enroll_id,
                    full_name: full_name.to_string(),
                    mcc_name,
                    mcc_password: None,
                    department_id: dept_id,
                    default_shift_id: None,
                    position,
                    phone,
                    email: None,
                    status: Some("active".to_string()),
                    joined_at: None,
                    card_number: None,
                },
                Some(&auth.user_id),
            )
            .await
        {
            Ok(_) => imported += 1,
            Err(e) => {
                errors.push(ImportRowError {
                    row: row_num,
                    message: e.to_string(),
                });
                skipped += 1;
            }
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(ImportEmployeesResult {
            total,
            imported,
            skipped,
            errors,
        })).unwrap()),
    )
}

pub async fn export_employees_csv_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Response {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    let Ok((emps, _)) = state
        .db
        .list_employees(
            &EmployeeQuery {
                search: None,
                department_id: None,
                status: None,
                has_biometric: None,
                privilege: None,
                default_shift_id: None,
                page: Some(1),
                limit: Some(500),
            },
            false,
            forced_dept,
        )
        .await
    else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", "Không xuất được danh sách NV", None)).unwrap()),
        )
            .into_response();
    };

    let mut csv = String::from("\u{FEFF}Mã NV,Enroll ID,Họ tên,Tên trên MCC,Phòng ban,Chức vụ,SĐT,Trạng thái,Vân tay,Thẻ từ\r\n");
    for e in emps {
        csv.push_str(&format!(
            "\"{}\",{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{},\"{}\"\r\n",
            e.employee_code.replace('"', "\"\""),
            e.enroll_id,
            e.full_name.replace('"', "\"\""),
            e.mcc_name.as_deref().unwrap_or("").replace('"', "\"\""),
            e.department_name.as_deref().unwrap_or("").replace('"', "\"\""),
            e.position.as_deref().unwrap_or("").replace('"', "\"\""),
            e.phone.as_deref().unwrap_or("").replace('"', "\"\""),
            e.status,
            e.fingerprint_count,
            e.card_number.as_deref().unwrap_or("").replace('"', "\"\"")
        ));
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                content_disposition_attachment("danh_sach_nhan_vien.csv"),
            ),
        ],
        csv.into_bytes(),
    )
        .into_response()
}

pub async fn import_template_csv_handler() -> Response {
    let csv = "\u{FEFF}Mã NV,Enroll ID,Họ tên,Tên trên MCC,Mã phòng ban,Chức vụ,SĐT\r\nNV001,101,Nguyễn Văn A,NGUYEN VAN A,IT,Kỹ sư,0901234567\r\n";
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                content_disposition_attachment("mau_import_nhan_vien.csv"),
            ),
        ],
        csv.as_bytes().to_vec(),
    )
        .into_response()
}

pub async fn hard_delete_trash_employees_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<EmployeeIdsRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if req.employee_ids.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("EMPTY_SELECTION", "Chưa chọn nhân viên", None)).unwrap()),
        );
    }
    match state.db.hard_delete_trashed_employees(&req.employee_ids).await {
        Ok(deleted) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": deleted }))).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}
