use crate::{auth::AuthUser, devices::log_device_action, AppState};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use shared_types::{
    AdjustTimesheetRequest, ApiResponse, ApproveLeaveRequest, CalculateTimesheetsRequest,
    CloseMonthRequest, CreateHolidayRequest, CreateLeaveRequest, CreateShiftRequest,
    CreateShiftSchedulesBulkRequest, DailyTimesheetQuery, PaginationMeta, Role,
    ShiftScheduleQuery,
};
use std::sync::Arc;

fn require_hr_or_admin(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if auth.role != Role::Admin && auth.role != Role::Hr {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc HR mới có quyền thực hiện thao tác này",
                None,
            ))
            .unwrap()),
        ));
    }
    Ok(())
}

// --- Shifts & Holidays ---

pub async fn list_shifts_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.list_shifts().await {
        Ok(items) => (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(items)).unwrap())),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn create_shift_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateShiftRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if req.code.trim().is_empty() || req.name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Mã ca và Tên ca không được trống", None)).unwrap()),
        );
    }
    match state.db.create_shift(&req).await {
        Ok(s) => {
            log_device_action(&state, Some(&auth.user_id), None, &format!("[{}] Tạo ca làm việc '{}' ({})", auth.username, s.name, s.code)).await;
            (StatusCode::CREATED, Json(serde_json::to_value(ApiResponse::ok(s)).unwrap()))
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("CREATE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn update_shift_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<CreateShiftRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if req.code.trim().is_empty() || req.name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Mã ca và Tên ca không được trống", None)).unwrap()),
        );
    }
    match state.db.update_shift(&id, &req).await {
        Ok(s) => {
            log_device_action(&state, Some(&auth.user_id), None, &format!("[{}] Cập nhật ca làm việc '{}' ({})", auth.username, s.name, s.code)).await;
            (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(s)).unwrap()))
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("UPDATE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn delete_shift_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.delete_shift(&id).await {
        Ok(true) => (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": true }))).unwrap())),
        Ok(false) => (StatusCode::NOT_FOUND, Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy ca làm việc", None)).unwrap())),
        Err(e) => {
            let msg = e.to_string();
            let status = if msg.contains("mặc định") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (status, Json(serde_json::to_value(ApiResponse::err("DELETE_DENIED", msg, None)).unwrap()))
        }
    }
}

pub async fn list_shift_schedules_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(q): Query<ShiftScheduleQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    match state.db.list_shift_schedules(&q, forced_dept).await {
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

pub async fn create_shift_schedules_bulk_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateShiftSchedulesBulkRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    if req.shift_id.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Vui lòng chọn ca làm việc", None)).unwrap()),
        );
    }
    match state.db.create_shift_schedules_bulk(&req, forced_dept).await {
        Ok(created) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!(
                    "[{}] Phân ca nâng cao ({}) cho {} nhân viên",
                    auth.username, req.schedule_type, created
                ),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "created": created }))).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("SCHEDULE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn delete_shift_schedule_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.delete_shift_schedule(&id).await {
        Ok(true) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": true }))).unwrap()),
        ),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy lịch phân ca", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn list_holidays_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.list_holidays().await {
        Ok(items) => (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(items)).unwrap())),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap())),
    }
}

pub async fn create_holiday_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateHolidayRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if req.date.trim().is_empty() || req.name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("INVALID_INPUT", "Ngày và Tên ngày lễ không được trống", None)).unwrap()),
        );
    }
    match state.db.create_holiday(&req).await {
        Ok(h) => (StatusCode::CREATED, Json(serde_json::to_value(ApiResponse::ok(h)).unwrap())),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::to_value(ApiResponse::err("CREATE_FAILED", e.to_string(), None)).unwrap())),
    }
}

pub async fn delete_holiday_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.delete_holiday(&id).await {
        Ok(true) => (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": true }))).unwrap())),
        Ok(false) => (StatusCode::NOT_FOUND, Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy ngày lễ", None)).unwrap())),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap())),
    }
}

// --- Timesheets Calculation, Query & Manual Adjustment ---

pub async fn calculate_timesheets_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CalculateTimesheetsRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.calculate_daily_timesheets(&req, None).await {
        Ok(updated) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!(
                    "[{}] Tính công theo ca ({} → {}): cập nhật {} bản ghi công ngày",
                    auth.username, req.date_from, req.date_to, updated
                ),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "updated": updated }))).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("CALC_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn list_daily_timesheets_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(mut query): Query<DailyTimesheetQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    query.page = Some(page);
    query.limit = Some(limit);

    match state.db.query_daily_timesheets(&query, forced_dept).await {
        Ok((items, total)) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok_paginated(
                items,
                PaginationMeta { page, limit, total },
            ))
            .unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn adjust_daily_timesheet_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<AdjustTimesheetRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.adjust_daily_timesheet(&id, &req, &auth.user_id).await {
        Ok(_) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!("[{}] Điều chỉnh bảng công {} (lý do: {})", auth.username, id, req.reason),
            )
            .await;
            (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "adjusted": true }))).unwrap()))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::to_value(ApiResponse::err("ADJUST_FAILED", e.to_string(), None)).unwrap())),
    }
}

// --- Leave Requests & Monthly Closures ---

#[derive(serde::Deserialize)]
pub struct LeaveQuery {
    pub status: Option<String>,
    pub employee_id: Option<String>,
}

pub async fn list_leaves_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(q): Query<LeaveQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    match state
        .db
        .list_leave_requests(forced_dept, q.status.as_deref(), q.employee_id.as_deref())
        .await
    {
        Ok(items) => (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(items)).unwrap())),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap())),
    }
}

pub async fn create_leave_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateLeaveRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.create_leave_request(&req).await {
        Ok(id) => {
            log_device_action(&state, Some(&auth.user_id), None, &format!("[{}] Tạo đơn nghỉ phép {} ({} → {})", auth.username, req.leave_type, req.start_date, req.end_date)).await;
            (StatusCode::CREATED, Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "id": id }))).unwrap()))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::to_value(ApiResponse::err("CREATE_FAILED", e.to_string(), None)).unwrap())),
    }
}

pub async fn decide_leave_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ApproveLeaveRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.decide_leave_request(&id, &req.status, &auth.user_id).await {
        Ok(_) => {
            log_device_action(&state, Some(&auth.user_id), None, &format!("[{}] Duyệt đơn {}: {}", auth.username, id, req.status)).await;
            (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "status": req.status }))).unwrap()))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::to_value(ApiResponse::err("DECIDE_FAILED", e.to_string(), None)).unwrap())),
    }
}

pub async fn list_monthly_closures_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.list_monthly_closures().await {
        Ok(items) => (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(items)).unwrap())),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap())),
    }
}

pub async fn close_month_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CloseMonthRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin && auth.role != Role::Hr {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err("FORBIDDEN", "Chỉ Admin hoặc HR mới có quyền chốt công tháng", None)).unwrap()),
        );
    }
    match state.db.close_month(&req.year_month, &auth.user_id, req.notes.as_deref()).await {
        Ok(c) => {
            log_device_action(&state, Some(&auth.user_id), None, &format!("[{}] Chốt sổ công tháng {}", auth.username, c.year_month)).await;
            (StatusCode::CREATED, Json(serde_json::to_value(ApiResponse::ok(c)).unwrap()))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::to_value(ApiResponse::err("CLOSE_FAILED", e.to_string(), None)).unwrap())),
    }
}

pub async fn reopen_month_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(year_month): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err("FORBIDDEN", "Chỉ Admin mới có quyền mở khóa công tháng", None)).unwrap()),
        );
    }
    match state.db.reopen_month(&year_month).await {
        Ok(true) => {
            log_device_action(&state, Some(&auth.user_id), None, &format!("[{}] Mở khóa sổ công tháng {}", auth.username, year_month)).await;
            (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "reopened": true }))).unwrap()))
        }
        Ok(false) => (StatusCode::NOT_FOUND, Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Tháng này chưa chốt sổ", None)).unwrap())),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap())),
    }
}
