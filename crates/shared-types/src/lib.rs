use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Phản hồi chuẩn cho toàn bộ REST API.
#[derive(Debug, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<PaginationMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiErrorBody>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PaginationMeta {
    pub page: u32,
    pub limit: u32,
    pub total: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl<T> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            meta: None,
            error: None,
        }
    }

    pub fn ok_paginated(data: T, meta: PaginationMeta) -> Self {
        Self {
            success: true,
            data: Some(data),
            meta: Some(meta),
            error: None,
        }
    }
}

impl ApiResponse<()> {
    pub fn err(
        code: impl Into<String>,
        message: impl Into<String>,
        details: Option<serde_json::Value>,
    ) -> Self {
        Self {
            success: false,
            data: None,
            meta: None,
            error: Some(ApiErrorBody {
                code: code.into(),
                message: message.into(),
                details,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Hr,
    Manager,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Hr => "hr",
            Role::Manager => "manager",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "admin" => Some(Role::Admin),
            "hr" => Some(Role::Hr),
            "manager" => Some(Role::Manager),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogCategory {
    Attendance,
    DeviceError,
    Login,
    Ddos,
    System,
}

impl LogCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            LogCategory::Attendance => "attendance",
            LogCategory::DeviceError => "device_error",
            LogCategory::Login => "login",
            LogCategory::Ddos => "ddos",
            LogCategory::System => "system",
        }
    }

    pub fn is_allowed_for_non_admin(&self) -> bool {
        matches!(self, LogCategory::Attendance | LogCategory::DeviceError)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            LogLevel::Info => "info",
            LogLevel::Warn => "warn",
            LogLevel::Error => "error",
        }
    }
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Thông tin đăng nhập không chính xác")]
    InvalidCredentials,
    #[error("Phiên đăng nhập đã hết hạn hoặc không hợp lệ")]
    Unauthorized,
    #[error("Bạn không có quyền thực hiện thao tác này")]
    Forbidden,
    #[error("Không tìm thấy dữ liệu: {0}")]
    NotFound(String),
    #[error("Dữ liệu không hợp lệ: {0}")]
    Validation(String),
    #[error("Quá nhiều yêu cầu, vui lòng thử lại sau")]
    RateLimited,
    #[error("Lỗi hệ thống: {0}")]
    Internal(String),
}

// --- Auth DTOs ---

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in_seconds: i64,
    pub user: UserProfile,
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Deserialize)]
pub struct LogoutRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: String,
    pub username: String,
    pub full_name: String,
    pub role: Role,
    pub managed_department_id: Option<String>,
    pub is_active: bool,
}

// --- System Log DTOs ---

#[derive(Debug, Serialize, Deserialize)]
pub struct SystemLogDto {
    pub id: i64,
    pub category: String,
    pub level: String,
    pub actor_user_id: Option<String>,
    pub ip_address: Option<String>,
    pub device_id: Option<String>,
    pub message: String,
    pub details_json: Option<serde_json::Value>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct LogQuery {
    pub category: Option<LogCategory>,
    pub level: Option<LogLevel>,
    pub device_id: Option<String>,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

// --- Settings DTOs ---

fn default_ot_normal() -> f64 { 1.5 }
fn default_ot_weekend() -> f64 { 2.0 }
fn default_ot_holiday() -> f64 { 3.0 }
fn default_ot_min_minutes() -> i64 { 30 }
fn default_ot_round_minutes() -> i64 { 0 }
fn default_ot_deduct_threshold() -> bool { false }
fn default_ot_max_daily_minutes() -> i64 { 240 }
fn default_ot_calc_mode() -> String { "over_required_hours".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSettingsDto {
    pub company_name: String,
    pub company_address: String,
    pub company_tax_code: String,
    pub company_phone: String,
    pub theme_mode: String,
    pub theme_color: String,
    pub language: String,
    pub timezone: String,
    pub closing_day: u8,
    pub log_retention_days: u32,
    #[serde(default = "default_ot_normal")]
    pub ot_rate_normal: f64,
    #[serde(default = "default_ot_weekend")]
    pub ot_rate_weekend: f64,
    #[serde(default = "default_ot_holiday")]
    pub ot_rate_holiday: f64,
    #[serde(default = "default_ot_min_minutes")]
    pub ot_min_minutes: i64,
    #[serde(default = "default_ot_round_minutes")]
    pub ot_round_minutes: i64,
    #[serde(default = "default_ot_deduct_threshold")]
    pub ot_deduct_threshold: bool,
    #[serde(default = "default_ot_max_daily_minutes")]
    pub ot_max_daily_minutes: i64,
    #[serde(default = "default_ot_calc_mode")]
    pub ot_calc_mode: String,
}

impl Default for SystemSettingsDto {
    fn default() -> Self {
        Self {
            company_name: "Công ty Mặc định".to_string(),
            company_address: "".to_string(),
            company_tax_code: "".to_string(),
            company_phone: "".to_string(),
            theme_mode: "light".to_string(),
            theme_color: "blue".to_string(),
            language: "vi".to_string(),
            timezone: "Asia/Ho_Chi_Minh".to_string(),
            closing_day: 25,
            log_retention_days: 90,
            ot_rate_normal: 1.5,
            ot_rate_weekend: 2.0,
            ot_rate_holiday: 3.0,
            ot_min_minutes: 30,
            ot_round_minutes: 0,
            ot_deduct_threshold: false,
            ot_max_daily_minutes: 240,
            ot_calc_mode: "over_required_hours".to_string(),
        }
    }
}

// --- Notifications & Realtime SSE DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationDto {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: String,
    pub category: String,
    pub is_read: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NotificationsListResponse {
    pub unread_count: u64,
    pub items: Vec<NotificationDto>,
}

#[derive(Debug, Deserialize)]
pub struct MarkReadRequest {
    pub notification_ids: Vec<String>,
    pub mark_all: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum SseEventPayload {
    CheckinLive {
        employee_name: String,
        enroll_id: i64,
        device_name: String,
        punch_time: String,
        verify_mode: String,
    },
    SyncProgress {
        job_id: String,
        job_type: String,
        device_name: String,
        current: u64,
        total: u64,
        added: u64,
        skipped: u64,
        errors: u64,
        status: String,
    },
    DeviceStatus {
        device_id: String,
        device_name: String,
        status: String,
        last_error: Option<String>,
    },
    ErrorLog {
        time: String,
        category: LogCategory,
        message: String,
    },
    NotificationNew(NotificationDto),
}

impl SseEventPayload {
    pub fn event_name(&self) -> &'static str {
        match self {
            SseEventPayload::CheckinLive { .. } => "checkin_live",
            SseEventPayload::SyncProgress { .. } => "sync_progress",
            SseEventPayload::DeviceStatus { .. } => "device_status",
            SseEventPayload::ErrorLog { .. } => "error_log",
            SseEventPayload::NotificationNew(_) => "notification_new",
        }
    }

    pub fn is_allowed_for_role(&self, role: Role) -> bool {
        match self {
            SseEventPayload::ErrorLog { category, .. } => {
                role == Role::Admin || category.is_allowed_for_non_admin()
            }
            _ => true,
        }
    }
}

// --- Device (MCC) DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceDto {
    pub id: String,
    pub device_code: String,
    pub name: String,
    pub serial_number: Option<String>,
    pub ip_address: String,
    pub port: i64,
    pub mac_address: Option<String>,
    pub driver_type: String,
    pub comm_password: Option<String>,
    pub location_area: Option<String>,
    pub time_offset_minutes: i64,
    pub status: String,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateDeviceRequest {
    pub device_code: Option<String>,
    pub name: String,
    pub serial_number: Option<String>,
    pub ip_address: String,
    pub port: Option<i64>,
    pub mac_address: Option<String>,
    pub driver_type: String,
    pub comm_password: Option<String>,
    pub location_area: Option<String>,
    pub time_offset_minutes: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDeviceRequest {
    pub name: Option<String>,
    pub serial_number: Option<String>,
    pub ip_address: Option<String>,
    pub port: Option<i64>,
    pub mac_address: Option<String>,
    pub driver_type: Option<String>,
    pub comm_password: Option<String>,
    pub location_area: Option<String>,
    pub time_offset_minutes: Option<i64>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SyncTimeRequest {
    pub offset_minutes: Option<i64>,
    pub custom_datetime: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceTestResult {
    pub connected: bool,
    pub serial_number: Option<String>,
    pub mac_address: Option<String>,
    pub firmware: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfoDto {
    pub device_id: String,
    pub device_code: String,
    pub name: String,
    pub driver_type: String,
    pub device_model: String,
    pub screen_info: String,
    pub ip_address: String,
    pub port: i64,
    pub mac_address: Option<String>,
    pub serial_number: Option<String>,
    pub firmware: Option<String>,
    pub user_count: u64,
    pub user_capacity: u64,
    pub fingerprint_count: u64,
    pub fingerprint_capacity: u64,
    pub attendance_log_count: u64,
    pub attendance_log_capacity: u64,
    pub device_time: Option<String>,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JobStartResponse {
    pub job_id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawLogInput {
    pub enroll_id: i64,
    pub punch_time: String,
    pub verify_mode: String,
    pub in_out_state: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NetworkSubnetDto {
    pub interface_name: String,
    pub local_ip: String,
    pub subnet_prefix: String,
}

#[derive(Debug, Deserialize)]
pub struct ScanDevicesRequest {
    pub subnet_prefix: String,
    pub start_host: Option<u8>,
    pub end_host: Option<u8>,
    pub port: Option<u16>,
    pub driver_type: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ScannedDeviceDto {
    pub ip_address: String,
    pub port: u16,
    pub driver_type: String,
    pub already_added: bool,
}

// --- Backups, Automation Schedules & Reverse Sync DTOs ---

/// Làm sạch một thành phần tên file an toàn trên Windows/Linux.
pub fn sanitize_filename_part(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_underscore = false;
    for ch in raw.trim().chars() {
        let invalid = matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            || ch.is_whitespace()
            || ch.is_control();
        if invalid {
            if !prev_underscore && !out.is_empty() {
                out.push('_');
                prev_underscore = true;
            }
        } else {
            out.push(ch);
            prev_underscore = ch == '_';
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "MCC".to_string()
    } else {
        trimmed
    }
}

/// Tạo tiền tố tên file theo quy tắc: `<tên_máy>_<ip>_<time>`.
pub fn format_device_backup_basename(device_name: &str, ip_address: &str, timestamp: &str) -> String {
    format!(
        "{}_{}_{}",
        sanitize_filename_part(device_name),
        sanitize_filename_part(ip_address),
        sanitize_filename_part(timestamp)
    )
}

/// Tạo giá trị header `Content-Disposition` an toàn ASCII + hỗ trợ tên file UTF-8 (RFC 5987).
pub fn content_disposition_attachment(filename: &str) -> String {
    let ascii_fallback: String = filename
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    let mut utf8_encoded = String::with_capacity(filename.len() * 2);
    for b in filename.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_' | b'-') {
            utf8_encoded.push(*b as char);
        } else {
            utf8_encoded.push_str(&format!("%{:02X}", b));
        }
    }
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback, utf8_encoded
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecordDto {
    pub id: String,
    pub backup_type: String,
    pub device_id: Option<String>,
    pub file_name: String,
    pub file_path: String,
    pub file_size_bytes: i64,
    pub created_by: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateBackupRequest {
    pub device_id: Option<String>,
    pub include_attlog: bool,
    pub include_user_finger: bool,
    pub include_db: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationScheduleDto {
    pub pull_enabled: bool,
    pub pull_interval_minutes: u32,
    pub backup_enabled: bool,
    pub backup_frequency: String, // "daily" | "weekly"
    pub backup_time_hhmm: String, // "23:30"
    pub backup_weekday: u8,       // 0 (Mon) .. 6 (Sun)
    pub backup_include_attlog: bool,
    pub backup_include_user_finger: bool,
    pub backup_include_db: bool,
    pub retention_count: u32,
    pub last_pull_at: Option<String>,
    pub last_backup_at: Option<String>,
    #[serde(default)]
    pub last_scheduled_backup_date: Option<String>,
}

impl Default for AutomationScheduleDto {
    fn default() -> Self {
        Self {
            pull_enabled: false,
            pull_interval_minutes: 30,
            backup_enabled: false,
            backup_frequency: "daily".to_string(),
            backup_time_hhmm: "23:30".to_string(),
            backup_weekday: 6,
            backup_include_attlog: true,
            backup_include_user_finger: true,
            backup_include_db: true,
            retention_count: 10,
            last_pull_at: None,
            last_backup_at: None,
            last_scheduled_backup_date: None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RunScheduleNowRequest {
    pub task: String, // "pull_logs" | "backup_zip"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushUsersResult {
    pub total_users: u64,
    pub added_users: u64,
    pub skipped_users: u64,
    pub pushed_fingers: u64,
    pub errors: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InspectZipResponse {
    pub temp_upload_id: String,
    pub file_name: String,
    pub users_count: u64,
    pub fingers_count: u64,
    pub attlog_files: Vec<String>,
    pub user_finger_files: Vec<String>,
    pub has_db: bool,
}

#[derive(Debug, Deserialize)]
pub struct RestoreToDeviceRequest {
    pub target_device_id: String,
    pub backup_id: Option<String>,
    pub temp_upload_id: Option<String>,
    pub conflict_mode: Option<String>, // "skip" | "overwrite"
}

// --- Departments, Employees & Raw Attendance DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepartmentDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub employee_count: i64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateDepartmentRequest {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDepartmentRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
}

fn default_privilege_user() -> String {
    "user".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeDto {
    pub id: String,
    pub employee_code: String,
    pub enroll_id: i64,
    pub full_name: String,
    pub mcc_name: Option<String>,
    #[serde(default)]
    pub mcc_password: Option<String>,
    pub department_id: Option<String>,
    pub department_name: Option<String>,
    pub position: Option<String>,
    pub default_shift_id: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub status: String,
    pub joined_at: Option<String>,
    pub annual_leave_balance: f64,
    pub card_number: Option<String>,
    pub fingerprint_count: i64,
    pub has_face: bool,
    #[serde(default = "default_privilege_user")]
    pub privilege: String,
    pub deleted_at: Option<String>,
    pub mcc_deleted_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeBiometricsDto {
    pub card_number: Option<String>,
    pub fingerprint_count: i64,
    pub has_face: bool,
    pub privilege: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeHistoryDto {
    pub id: String,
    pub change_type: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub effective_date: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EmployeeDetailDto {
    pub employee: EmployeeDto,
    pub biometrics: EmployeeBiometricsDto,
    pub history: Vec<EmployeeHistoryDto>,
}

#[derive(Debug, Deserialize)]
pub struct EmployeeQuery {
    pub search: Option<String>,
    pub department_id: Option<String>,
    pub status: Option<String>,
    pub has_biometric: Option<bool>,
    pub privilege: Option<String>,
    pub default_shift_id: Option<String>,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEmployeeRequest {
    pub employee_code: String,
    pub enroll_id: i64,
    pub full_name: String,
    pub mcc_name: Option<String>,
    pub mcc_password: Option<String>,
    pub department_id: Option<String>,
    pub default_shift_id: Option<String>,
    pub position: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub status: Option<String>,
    pub joined_at: Option<String>,
    pub card_number: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEmployeeRequest {
    pub employee_code: Option<String>,
    pub enroll_id: Option<i64>,
    pub full_name: Option<String>,
    pub mcc_name: Option<String>,
    pub mcc_password: Option<String>,
    pub department_id: Option<String>,
    pub default_shift_id: Option<String>,
    pub position: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub status: Option<String>,
    pub joined_at: Option<String>,
    pub annual_leave_balance: Option<f64>,
    pub card_number: Option<String>,
    pub fingerprint_count: Option<i64>,
    pub has_face: Option<bool>,
    pub privilege: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BulkEmployeeActionRequest {
    pub employee_ids: Vec<String>,
    pub action: String, // "assign_department" | "assign_shift" | "change_status" | "sync_to_device"
    pub department_id: Option<String>,
    pub shift_id: Option<String>,
    pub status: Option<String>,
    pub device_id: Option<String>,
    pub only_unassigned: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct EmployeeIdsRequest {
    pub employee_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct PurgeMccEmployeesRequest {
    pub employee_ids: Vec<String>,
    pub device_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SyncEmployeesRequest {
    pub direction: String,       // "pull" | "push"
    pub conflict: Option<String>, // "skip" | "overwrite"
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportRowError {
    pub row: usize,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportEmployeesResult {
    pub total: usize,
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<ImportRowError>,
}

#[derive(Debug, Deserialize)]
pub struct RawAttendanceQuery {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub device_id: Option<String>,
    pub department_id: Option<String>,
    pub verify_mode: Option<String>,
    pub in_out_state: Option<i64>,
    pub unassigned_only: Option<bool>,
    pub search: Option<String>,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawAttendanceRowDto {
    pub id: i64,
    pub device_id: String,
    pub device_name: Option<String>,
    pub enroll_id: i64,
    pub employee_id: Option<String>,
    pub employee_code: Option<String>,
    pub full_name: Option<String>,
    pub mcc_name: Option<String>,
    pub department_name: Option<String>,
    pub punch_time: String,
    pub verify_mode: String,
    pub in_out_state: Option<i64>,
}

// --- Dashboard & Attendance Reports DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyPunchStatDto {
    pub date: String,
    pub punch_count: i64,
    pub unique_employees: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepartmentStatDto {
    pub department_name: String,
    pub employee_count: i64,
    pub punched_today: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardDeviceStatDto {
    pub id: String,
    pub name: String,
    pub ip_address: String,
    pub status: String,
    pub last_sync_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummaryDto {
    pub total_employees: i64,
    pub total_departments: i64,
    pub devices_total: i64,
    pub devices_online: i64,
    pub devices_offline: i64,
    pub punches_today: i64,
    pub employees_punched_today: i64,
    pub total_raw_logs: i64,
    pub total_backups: i64,
    #[serde(default)]
    pub late_today: i64,
    #[serde(default)]
    pub pending_leaves: i64,
    #[serde(default)]
    pub unassigned_shift_employees: i64,
    #[serde(default)]
    pub devices: Vec<DashboardDeviceStatDto>,
    pub daily_punch_trend: Vec<DailyPunchStatDto>,
    pub department_stats: Vec<DepartmentStatDto>,
    pub recent_punches: Vec<RawAttendanceRowDto>,
}

#[derive(Debug, Deserialize)]
pub struct AttendanceReportQuery {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub department_id: Option<String>,
    pub device_id: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeAttendanceReportRowDto {
    pub employee_id: String,
    pub employee_code: String,
    pub enroll_id: i64,
    pub full_name: String,
    pub mcc_name: Option<String>,
    pub department_name: Option<String>,
    pub worked_days: i64,
    pub total_punches: i64,
    pub late_days: i64,
    pub early_leave_days: i64,
    pub estimated_hours: f64,
    #[serde(default)]
    pub work_units: f64,
    #[serde(default)]
    pub ot_normal_hours: f64,
    #[serde(default)]
    pub ot_weekend_hours: f64,
    #[serde(default)]
    pub ot_holiday_hours: f64,
    #[serde(default)]
    pub ot_weighted_hours: f64,
    #[serde(default)]
    pub absent_days: i64,
    #[serde(default)]
    pub leave_days: i64,
    #[serde(default)]
    pub missing_out_days: i64,
    pub first_punch_date: Option<String>,
    pub last_punch_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceReportSummaryDto {
    pub date_from: String,
    pub date_to: String,
    pub total_employees: i64,
    pub total_worked_days: i64,
    pub total_punches: i64,
    pub total_late_days: i64,
    pub total_estimated_hours: f64,
    pub rows: Vec<EmployeeAttendanceReportRowDto>,
}

// --- User Management DTOs ---

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub full_name: String,
    pub role: Role,
    pub managed_department_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub full_name: String,
    pub role: Role,
    pub managed_department_id: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct ResetUserPasswordRequest {
    pub new_password: String,
}

// --- Shifts, Holidays, Timesheets, Leaves & Monthly Closures DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub shift_type: String,
    pub start_time: String,
    pub end_time: String,
    pub break_start: Option<String>,
    pub break_end: Option<String>,
    pub required_hours: f64,
    pub grace_late_minutes: i64,
    pub grace_early_minutes: i64,
    pub round_minutes: i64,
    pub ot_min_minutes: i64,
    pub is_overnight: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateShiftRequest {
    pub code: String,
    pub name: String,
    pub shift_type: String,
    pub start_time: String,
    pub end_time: String,
    pub break_start: Option<String>,
    pub break_end: Option<String>,
    pub required_hours: Option<f64>,
    pub grace_late_minutes: Option<i64>,
    pub grace_early_minutes: Option<i64>,
    pub round_minutes: Option<i64>,
    pub ot_min_minutes: Option<i64>,
    pub is_overnight: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftScheduleDto {
    pub id: String,
    pub employee_id: String,
    pub employee_code: String,
    pub full_name: String,
    pub department_name: Option<String>,
    pub shift_id: String,
    pub shift_code: String,
    pub shift_name: String,
    pub schedule_type: String,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub weekdays: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct ShiftScheduleQuery {
    pub employee_id: Option<String>,
    pub department_id: Option<String>,
    pub shift_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateShiftSchedulesBulkRequest {
    pub employee_ids: Option<Vec<String>>,
    pub department_id: Option<String>,
    pub shift_id: String,
    pub schedule_type: String,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub weekdays: Option<Vec<u8>>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HolidayDto {
    pub id: String,
    pub date: String,
    pub name: String,
    pub ot_multiplier: f64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateHolidayRequest {
    pub date: String,
    pub name: String,
    pub ot_multiplier: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyTimesheetDto {
    pub id: String,
    pub employee_id: String,
    pub employee_code: String,
    pub enroll_id: i64,
    pub full_name: String,
    pub mcc_name: Option<String>,
    pub department_name: Option<String>,
    pub work_date: String,
    pub shift_id: Option<String>,
    pub shift_name: Option<String>,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub work_units: f64,
    pub worked_minutes: i64,
    pub late_minutes: i64,
    pub early_leave_minutes: i64,
    pub ot_normal_minutes: i64,
    pub ot_weekend_minutes: i64,
    pub ot_holiday_minutes: i64,
    pub symbol: String,
    pub status: String,
    pub is_manually_adjusted: bool,
    pub is_locked: bool,
}

#[derive(Debug, Deserialize)]
pub struct CalculateTimesheetsRequest {
    pub date_from: String,
    pub date_to: String,
    pub department_id: Option<String>,
    pub employee_id: Option<String>,
    pub debounce_minutes: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct DailyTimesheetQuery {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub department_id: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct AdjustTimesheetRequest {
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub symbol: Option<String>,
    pub work_units: Option<f64>,
    pub status: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaveRequestDto {
    pub id: String,
    pub employee_id: String,
    pub employee_code: String,
    pub full_name: String,
    pub department_name: Option<String>,
    pub leave_type: String,
    pub start_date: String,
    pub end_date: String,
    pub total_days: f64,
    pub reason: Option<String>,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateLeaveRequest {
    pub employee_id: String,
    pub leave_type: String,
    pub start_date: String,
    pub end_date: String,
    pub total_days: f64,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ApproveLeaveRequest {
    pub status: String, // "approved" | "rejected"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyClosureDto {
    pub id: String,
    pub year_month: String,
    pub closed_by: String,
    pub closed_at: String,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CloseMonthRequest {
    pub year_month: String,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MonthlyMatrixQuery {
    pub year_month: Option<String>,
    pub department_id: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyMatrixEmployeeRowDto {
    pub employee_id: String,
    pub employee_code: String,
    pub enroll_id: i64,
    pub full_name: String,
    pub mcc_name: Option<String>,
    pub department_name: Option<String>,
    pub days: Vec<String>,
    pub total_work_units: f64,
    pub total_ot_hours: f64,
    pub total_late_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyMatrixReportDto {
    pub year_month: String,
    pub days_in_month: u32,
    pub rows: Vec<MonthlyMatrixEmployeeRowDto>,
}

// --- Security & IP Rate-Limit / Blocklist DTOs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedIpDto {
    pub ip: String,
    pub reason: String,
    pub blocked_at: String,
    pub blocked_until: String,
    pub remaining_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentIpDto {
    pub ip: String,
    pub request_count: u64,
    pub last_seen_at: String,
    pub last_path: String,
    pub is_blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityIpsResponse {
    pub blocked: Vec<BlockedIpDto>,
    pub recent: Vec<RecentIpDto>,
}

#[derive(Debug, Deserialize)]
pub struct BlockIpRequest {
    pub ip: String,
    pub minutes: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnblockIpRequest {
    pub ip: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_device_backup_basename() {
        let name = format_device_backup_basename("Cổng: 1 / Tầng 2", "192.168.1.201", "20261209_034000");
        assert_eq!(name, "Cổng_1_Tầng_2_192.168.1.201_20261209_034000");
        assert!(!name.contains('/'));
        assert!(!name.contains(':'));
    }
}
