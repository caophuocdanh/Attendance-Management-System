-- Migration 0001: Khởi tạo toàn bộ CSDL (SQLite)

-- 1. Nhóm Quản trị & Bảo mật
CREATE TABLE IF NOT EXISTS departments (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY NOT NULL,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'hr', 'manager')),
    managed_department_id TEXT REFERENCES departments(id) ON DELETE SET NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    last_login_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS refresh_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TEXT NOT NULL,
    revoked_at TEXT,
    ip_address TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 2. Nhóm Ca làm việc & Nhân sự
CREATE TABLE IF NOT EXISTS shifts (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    shift_type TEXT NOT NULL CHECK (shift_type IN ('fixed', 'flexible', 'overnight')),
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    break_start TEXT,
    break_end TEXT,
    required_hours REAL NOT NULL DEFAULT 8.0,
    grace_late_minutes INTEGER NOT NULL DEFAULT 0,
    grace_early_minutes INTEGER NOT NULL DEFAULT 0,
    round_minutes INTEGER NOT NULL DEFAULT 0,
    ot_min_minutes INTEGER NOT NULL DEFAULT 30,
    is_overnight INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS employees (
    id TEXT PRIMARY KEY NOT NULL,
    employee_code TEXT NOT NULL UNIQUE,
    enroll_id INTEGER NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    department_id TEXT REFERENCES departments(id) ON DELETE SET NULL,
    position TEXT,
    default_shift_id TEXT REFERENCES shifts(id) ON DELETE SET NULL,
    phone TEXT,
    email TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'probation', 'maternity', 'resigned')),
    joined_at TEXT,
    annual_leave_balance REAL NOT NULL DEFAULT 12.0,
    deleted_at TEXT,
    mcc_deleted_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS employee_biometrics (
    id TEXT PRIMARY KEY NOT NULL,
    employee_id TEXT NOT NULL UNIQUE REFERENCES employees(id) ON DELETE CASCADE,
    card_number TEXT,
    fingerprint_count INTEGER NOT NULL DEFAULT 0,
    fingerprint_templates BLOB,
    face_template BLOB,
    privilege TEXT NOT NULL DEFAULT 'user' CHECK (privilege IN ('user', 'admin')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS employee_history (
    id TEXT PRIMARY KEY NOT NULL,
    employee_id TEXT NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    change_type TEXT NOT NULL,
    old_value TEXT,
    new_value TEXT,
    changed_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    effective_date TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 3. Nhóm Máy chấm công (MCC)
CREATE TABLE IF NOT EXISTS devices (
    id TEXT PRIMARY KEY NOT NULL,
    device_code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    serial_number TEXT,
    ip_address TEXT NOT NULL,
    port INTEGER NOT NULL DEFAULT 4370,
    mac_address TEXT,
    driver_type TEXT NOT NULL CHECK (driver_type IN ('zkteco_tcp', 'zkteco_adms', 'hikvision_isapi')),
    comm_password TEXT,
    location_area TEXT,
    time_offset_minutes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'offline' CHECK (status IN ('online', 'offline')),
    last_sync_at TEXT,
    last_error TEXT,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 4. Nhóm Ngày lễ, Dữ liệu chấm công & Tính công
CREATE TABLE IF NOT EXISTS holidays (
    id TEXT PRIMARY KEY NOT NULL,
    date TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    ot_multiplier REAL NOT NULL DEFAULT 3.0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS raw_attendance_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    enroll_id INTEGER NOT NULL,
    punch_time TEXT NOT NULL,
    verify_mode TEXT NOT NULL DEFAULT 'fingerprint',
    in_out_state INTEGER,
    raw_payload TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(device_id, enroll_id, punch_time)
);

CREATE INDEX IF NOT EXISTS idx_raw_logs_enroll_time ON raw_attendance_logs(enroll_id, punch_time);

CREATE TABLE IF NOT EXISTS daily_timesheets (
    id TEXT PRIMARY KEY NOT NULL,
    employee_id TEXT NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    work_date TEXT NOT NULL,
    shift_id TEXT REFERENCES shifts(id) ON DELETE SET NULL,
    check_in TEXT,
    check_out TEXT,
    work_units REAL NOT NULL DEFAULT 0.0,
    worked_minutes INTEGER NOT NULL DEFAULT 0,
    late_minutes INTEGER NOT NULL DEFAULT 0,
    early_leave_minutes INTEGER NOT NULL DEFAULT 0,
    ot_normal_minutes INTEGER NOT NULL DEFAULT 0,
    ot_weekend_minutes INTEGER NOT NULL DEFAULT 0,
    ot_holiday_minutes INTEGER NOT NULL DEFAULT 0,
    symbol TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'absent' CHECK (status IN ('ok', 'missing_out', 'missing_in', 'absent', 'leave')),
    is_manually_adjusted INTEGER NOT NULL DEFAULT 0,
    is_locked INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(employee_id, work_date)
);

CREATE TABLE IF NOT EXISTS timesheet_adjustments (
    id TEXT PRIMARY KEY NOT NULL,
    timesheet_id TEXT NOT NULL REFERENCES daily_timesheets(id) ON DELETE CASCADE,
    adjusted_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    old_check_in TEXT,
    new_check_in TEXT,
    old_check_out TEXT,
    new_check_out TEXT,
    old_symbol TEXT,
    new_symbol TEXT,
    reason TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS leave_requests (
    id TEXT PRIMARY KEY NOT NULL,
    employee_id TEXT NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    leave_type TEXT NOT NULL CHECK (leave_type IN ('annual', 'unpaid', 'compensatory', 'ot_request')),
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    total_days REAL NOT NULL,
    reason TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    approved_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS monthly_closures (
    id TEXT PRIMARY KEY NOT NULL,
    year_month TEXT NOT NULL UNIQUE,
    closed_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    closed_at TEXT NOT NULL DEFAULT (datetime('now')),
    notes TEXT
);

-- 5. Nhóm Thông báo, Log & Sao lưu
CREATE TABLE IF NOT EXISTS notifications (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL,
    message TEXT NOT NULL,
    level TEXT NOT NULL DEFAULT 'info' CHECK (level IN ('info', 'success', 'warning', 'error')),
    category TEXT NOT NULL,
    metadata_json TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS notification_reads (
    notification_id TEXT NOT NULL REFERENCES notifications(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    read_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (notification_id, user_id)
);

CREATE TABLE IF NOT EXISTS system_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category TEXT NOT NULL CHECK (category IN ('attendance', 'device_error', 'login', 'ddos', 'system')),
    level TEXT NOT NULL DEFAULT 'info' CHECK (level IN ('info', 'warn', 'error')),
    actor_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    ip_address TEXT,
    device_id TEXT REFERENCES devices(id) ON DELETE SET NULL,
    message TEXT NOT NULL,
    details_json TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_system_logs_cat_created ON system_logs(category, created_at DESC);

CREATE TABLE IF NOT EXISTS backups (
    id TEXT PRIMARY KEY NOT NULL,
    backup_type TEXT NOT NULL CHECK (backup_type IN ('db_sqlite', 'db_postgres', 'mcc_dat')),
    device_id TEXT REFERENCES devices(id) ON DELETE SET NULL,
    file_name TEXT NOT NULL,
    file_path TEXT NOT NULL,
    file_size_bytes INTEGER NOT NULL DEFAULT 0,
    created_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
