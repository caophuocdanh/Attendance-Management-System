# 05. Database Design — Thiết kế Cơ sở Dữ liệu

## 5.1. Sơ đồ Quan hệ Thực thể (ERD)

```mermaid
erDiagram
    departments ||--o{ employees : "has"
    shifts ||--o{ employees : "default_shift"
    employees ||--o{ employee_biometrics : "has"
    employees ||--o{ employee_history : "tracks"
    employees ||--o{ raw_attendance_logs : "punches"
    devices ||--o{ raw_attendance_logs : "records"
    employees ||--o{ daily_timesheets : "calculated_for"
    shifts ||--o{ daily_timesheets : "applied"
    daily_timesheets ||--o{ timesheet_adjustments : "audited_by"
    users ||--o{ timesheet_adjustments : "adjusted_by"
    employees ||--o{ leave_requests : "requests"
    users ||--o{ notification_reads : "reads"
    notifications ||--o{ notification_reads : "tracked_by"
```

---

## 5.2. Chiến lược Tương thích Kép (SQLite & PostgreSQL)
- **Khóa chính (Primary Key)**: Dùng `TEXT` (UUID v4/v7) cho các bảng chính hoặc `INTEGER`/`BIGINT` cho bảng log khối lượng lớn (`raw_attendance_logs`, `system_logs`).
- **Thời gian (Timestamp)**: Lưu chuẩn ISO-8601 UTC (`TEXT` trên SQLite, `TIMESTAMPTZ` trên PostgreSQL) và chuyển đổi theo Timezone cài đặt doanh nghiệp khi hiển thị/tính công.
- **JSON**: Lưu cấu hình linh hoạt (màu giao diện, quy tắc làm tròn, payload lỗi) bằng `TEXT` (SQLite) / `JSONB` (PostgreSQL).

---

## 5.3. Chi tiết Các bảng (Tables Schema)

### 1. Nhóm Quản trị & Bảo mật
- **`users`**: Tài khoản đăng nhập quản trị (Admin, HR, Manager).
  - `id` (PK), `username` (UNIQUE), `password_hash` (Argon2id), `full_name`, `role` (`admin` | `hr` | `manager`), `managed_department_id` (FK nullable, dùng cho Manager), `is_active`, `last_login_at`, `created_at`, `updated_at`.
- **`refresh_tokens`**: `id` (PK), `user_id` (FK), `token_hash`, `expires_at`, `revoked_at`, `ip_address`.
- **`settings`**: Lưu cặp `key` (PK), `value_json`, `updated_by`, `updated_at` (chứa thông tin công ty, logo, theme color, dark/light, retention days, ký hiệu công, ngày chốt công, SMTP).

### 2. Nhóm Nhân sự & Phòng ban
- **`departments`**: Cấu trúc phẳng (`parent_id` không sử dụng).
  - `id` (PK), `code` (UNIQUE), `name`, `description`, `created_at`, `updated_at`.
- **`employees`**:
  - `id` (PK), `employee_code` (UNIQUE), `enroll_id` (UNIQUE INTEGER — mã trên MCC), `full_name`, `department_id` (FK), `position`, `default_shift_id` (FK), `phone`, `email`, `status` (`active` | `probation` | `maternity` | `resigned`), `joined_at`, `annual_leave_balance` (REAL), `deleted_at` (NULL nếu active; có giá trị khi nằm trong **Thùng rác chờ xóa trên MCC**), `mcc_deleted_at` (thời điểm đã xóa hẳn trên MCC), `created_at`, `updated_at`.
- **`employee_biometrics`**: Lưu thông tin sinh trắc học đồng bộ với MCC.
  - `id` (PK), `employee_id` (FK), `card_number`, `fingerprint_count`, `fingerprint_templates` (BLOB/BASE64), `face_template` (BLOB/BASE64), `privilege` (`user` | `admin`), `updated_at`.
- **`employee_history`**: Lưu lịch sử chuyển phòng ban / đổi ca mặc định / thay đổi trạng thái.
  - `id` (PK), `employee_id` (FK), `change_type`, `old_value`, `new_value`, `changed_by` (FK), `effective_date`, `created_at`.

### 3. Nhóm Máy chấm công (MCC)
- **`devices`**:
  - `id` (PK), `device_code` (UNIQUE), `name`, `serial_number` (SN), `ip_address`, `port`, `mac_address`, `driver_type` (`zkteco_tcp` | `zkteco_adms` | `hikvision_isapi`), `comm_password`, `location_area`, `time_offset_minutes` (INTEGER, mặc định 0, bù trừ ± phút), `status` (`online` | `offline`), `last_sync_at`, `last_error`, `is_active`, `created_at`.

### 4. Nhóm Ca làm việc & Chấm công
- **`shifts`**:
  - `id` (PK), `code` (UNIQUE), `name`, `shift_type` (`fixed` | `flexible` | `overnight`), `start_time` (HH:MM), `end_time` (HH:MM), `break_start` (HH:MM), `break_end` (HH:MM), `required_hours` (REAL), `grace_late_minutes` (INT), `grace_early_minutes` (INT), `round_minutes` (INT), `ot_min_minutes` (INT), `is_overnight` (BOOLEAN).
- **`holidays`**: `id` (PK), `date` (UNIQUE), `name`, `ot_multiplier` (REAL, vd 3.0).
- **`raw_attendance_logs`** *(Bất biến — Append-only)*:
  - `id` (PK BIGINT), `device_id` (FK), `enroll_id` (INT), `punch_time` (TIMESTAMP), `verify_mode` (`fingerprint` | `face` | `card` | `password` | `manual_import`), `in_out_state`, `raw_payload`, `created_at`.
  - **Unique Index**: `UNIQUE(device_id, enroll_id, punch_time)` để chống trùng lặp tuyệt đối khi kéo log nhiều lần.
- **`daily_timesheets`**:
  - `id` (PK), `employee_id` (FK), `work_date` (DATE), `shift_id` (FK), `check_in` (TIMESTAMP nullable), `check_out` (TIMESTAMP nullable), `work_units` (REAL, vd 1.0, 0.5, 0.0), `worked_minutes` (INT), `late_minutes` (INT), `early_leave_minutes` (INT), `ot_normal_minutes` (INT), `ot_weekend_minutes` (INT), `ot_holiday_minutes` (INT), `symbol` (TEXT: `X`, `P`, `KL`, `L`, `CT`...), `status` (`ok` | `missing_out` | `missing_in` | `absent` | `leave`), `is_manually_adjusted` (BOOLEAN), `is_locked` (BOOLEAN), `updated_at`.
  - **Unique Index**: `UNIQUE(employee_id, work_date)`.
- **`timesheet_adjustments`** *(Audit Trail)*:
  - `id` (PK), `timesheet_id` (FK), `adjusted_by` (FK `users`), `old_check_in`, `new_check_in`, `old_check_out`, `new_check_out`, `old_symbol`, `new_symbol`, `reason` (TEXT NOT NULL), `created_at`.
- **`leave_requests`**:
  - `id` (PK), `employee_id` (FK), `leave_type` (`annual` | `unpaid` | `compensatory` | `ot_request`), `start_date`, `end_date`, `total_days` (REAL), `reason`, `status` (`pending` | `approved` | `rejected`), `approved_by` (FK `users`), `created_at`.
- **`monthly_closures`**:
  - `id` (PK), `year_month` (`YYYY-MM`, UNIQUE), `closed_by` (FK `users`), `closed_at`, `notes`.

### 5. Nhóm Thông báo, Log & Sao lưu
- **`notifications`**:
  - `id` (PK), `title`, `message`, `level` (`info` | `success` | `warning` | `error`), `category`, `metadata_json`, `created_at`.
- **`notification_reads`**:
  - `notification_id` (FK), `user_id` (FK), `read_at` — PK `(notification_id, user_id)`.
- **`system_logs`**:
  - `id` (PK BIGINT), `category` (`attendance` | `device_error` | `login` | `ddos` | `system`), `level` (`info` | `warn` | `error`), `actor_user_id` (nullable), `ip_address` (nullable), `device_id` (nullable), `message`, `details_json`, `created_at`.
  - **Index**: `(category, created_at DESC)` để lọc nhanh theo quyền Admin vs HR.
- **`backups`**:
  - `id` (PK), `backup_type` (`db_sqlite` | `db_postgres` | `mcc_dat`), `device_id` (nullable, nếu là backup `.dat`), `file_name`, `file_path`, `file_size_bytes`, `created_by`, `created_at`.
