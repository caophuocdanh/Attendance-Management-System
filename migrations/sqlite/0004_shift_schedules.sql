CREATE TABLE IF NOT EXISTS shift_schedules (
    id TEXT PRIMARY KEY NOT NULL,
    employee_id TEXT NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    shift_id TEXT NOT NULL REFERENCES shifts(id) ON DELETE CASCADE,
    schedule_type TEXT NOT NULL CHECK (schedule_type IN ('date_range', 'weekday')),
    date_from TEXT,
    date_to TEXT,
    weekdays TEXT,
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_shift_schedules_emp ON shift_schedules(employee_id, schedule_type);
