use crate::{auth::AuthUser, AppState};
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use shared_types::{
    content_disposition_attachment, ApiResponse, AttendanceReportQuery, AttendanceReportSummaryDto,
    DailyTimesheetQuery, MonthlyMatrixQuery, Role,
};
use std::sync::Arc;

pub async fn dashboard_summary_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    match state.db.get_dashboard_summary(forced_dept).await {
        Ok(summary) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(summary)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn attendance_report_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<AttendanceReportQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    match state.db.query_attendance_report(&query, forced_dept).await {
        Ok(report) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(report)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn export_attendance_report_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<AttendanceReportQuery>,
) -> Response {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    let Ok(report) = state.db.query_attendance_report(&query, forced_dept).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", "Không xuất được báo cáo công", None)).unwrap()),
        )
            .into_response();
    };
    let filename = format!("bao_cao_cham_cong_{}_{}.csv", report.date_from, report.date_to);
    let bytes = report_generator::export_attendance_report_csv(&report);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                content_disposition_attachment(&filename),
            ),
        ],
        bytes,
    )
        .into_response()
}

pub async fn monthly_matrix_report_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<MonthlyMatrixQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    match state.db.query_monthly_matrix(&query, forced_dept).await {
        Ok(rep) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(rep)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn export_monthly_matrix_xlsx_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<MonthlyMatrixQuery>,
) -> Response {
    let forced_dept = if auth.role == Role::Manager {
        auth.managed_department_id.as_deref()
    } else {
        None
    };
    let Ok(rep) = state.db.query_monthly_matrix(&query, forced_dept).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", "Không tạo được bảng công tháng", None)).unwrap()),
        )
            .into_response();
    };
    let date_from = format!("{}-01", rep.year_month);
    let date_to = format!("{}-{:02}", rep.year_month, rep.days_in_month);
    let summary = state
        .db
        .query_attendance_report(
            &AttendanceReportQuery {
                date_from: Some(date_from.clone()),
                date_to: Some(date_to.clone()),
                department_id: query.department_id.clone(),
                device_id: None,
                search: query.search.clone(),
            },
            forced_dept,
        )
        .await
        .unwrap_or_else(|_| AttendanceReportSummaryDto {
            date_from: date_from.clone(),
            date_to: date_to.clone(),
            total_employees: 0,
            total_worked_days: 0,
            total_punches: 0,
            total_late_days: 0,
            total_estimated_hours: 0.0,
            rows: Vec::new(),
        });
    let (daily_rows, _) = state
        .db
        .query_daily_timesheets(
            &DailyTimesheetQuery {
                date_from: Some(date_from),
                date_to: Some(date_to),
                department_id: query.department_id.clone(),
                status: None,
                search: query.search.clone(),
                page: Some(1),
                limit: Some(50_000),
            },
            forced_dept,
        )
        .await
        .unwrap_or_default();

    let settings = state.db.get_settings().await.ok().flatten().unwrap_or_default();
    let meta = report_generator::ReportExportMeta {
        company_name: settings.company_name,
        company_address: settings.company_address,
        period_label: format!(
            "Kỳ chấm công: Tháng {} ({} → {})",
            rep.year_month, summary.date_from, summary.date_to
        ),
    };

    let Ok(bytes) =
        report_generator::export_monthly_matrix_xlsx_with_meta(&rep, &summary, &daily_rows, &meta)
    else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("XLSX_ERROR", "Không xuất được file .xlsx", None)).unwrap()),
        )
            .into_response();
    };
    let filename = format!("bang_cong_thang_{}.xlsx", rep.year_month);
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                content_disposition_attachment(&filename),
            ),
        ],
        bytes,
    )
        .into_response()
}
