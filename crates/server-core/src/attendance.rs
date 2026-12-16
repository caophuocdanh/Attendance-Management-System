use crate::{auth::AuthUser, AppState};
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use shared_types::{content_disposition_attachment, ApiResponse, PaginationMeta, RawAttendanceQuery, Role};
use std::sync::Arc;

pub async fn list_raw_attendance_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(mut query): Query<RawAttendanceQuery>,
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

    match state.db.query_raw_attendance(&query, forced_dept).await {
        Ok((items, total)) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok_paginated(
                items,
                PaginationMeta { page, limit, total },
            )).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn export_raw_attendance_csv_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(mut query): Query<RawAttendanceQuery>,
) -> Response {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    query.page = Some(1);
    query.limit = Some(10_000);

    let Ok((rows, _)) = state.db.query_raw_attendance(&query, forced_dept).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", "Không xuất được dữ liệu chấm công", None)).unwrap()),
        )
            .into_response();
    };

    let mut csv = String::from(
        "\u{FEFF}Thời gian chấm,Enroll ID,Mã NV,Họ tên,Tên trên MCC,Phòng ban,Máy chấm công,Phương thức,Trạng thái Vào/Ra\r\n",
    );
    for r in rows {
        let state_label = match r.in_out_state {
            Some(0) => "Vào",
            Some(1) => "Ra",
            Some(2) => "Ra ngoài",
            Some(3) => "Vào lại",
            Some(4) => "Tăng ca vào",
            Some(5) => "Tăng ca ra",
            _ => "—",
        };
        csv.push_str(&format!(
            "\"{}\",{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"\r\n",
            r.punch_time.replace('"', "\"\""),
            r.enroll_id,
            r.employee_code.as_deref().unwrap_or("").replace('"', "\"\""),
            r.full_name.as_deref().unwrap_or("").replace('"', "\"\""),
            r.mcc_name.as_deref().unwrap_or("").replace('"', "\"\""),
            r.department_name.as_deref().unwrap_or("").replace('"', "\"\""),
            r.device_name.as_deref().unwrap_or(&r.device_id).replace('"', "\"\""),
            r.verify_mode.replace('"', "\"\""),
            state_label
        ));
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                content_disposition_attachment("du_lieu_cham_cong.csv"),
            ),
        ],
        csv.into_bytes(),
    )
        .into_response()
}
