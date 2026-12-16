use crate::{DbPool, DEFAULT_SHIFT_ID};
use anyhow::{anyhow, Result};
use attendance_engine::{compute_day_timesheet_with_policy, parse_local_punch, OvertimePolicy};
use chrono::{DateTime, Datelike, Local, NaiveDate};
use shared_types::{
    AdjustTimesheetRequest, CalculateTimesheetsRequest, CreateHolidayRequest, CreateLeaveRequest,
    CreateShiftRequest, CreateShiftSchedulesBulkRequest, DailyTimesheetDto, DailyTimesheetQuery,
    EmployeeQuery, HolidayDto, LeaveRequestDto, MonthlyClosureDto, MonthlyMatrixEmployeeRowDto,
    MonthlyMatrixQuery, MonthlyMatrixReportDto, ShiftDto, ShiftScheduleDto, ShiftScheduleQuery,
};
use sqlx::Row;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

impl DbPool {
    // --- Shifts ---

    pub async fn list_shifts(&self) -> Result<Vec<ShiftDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT id, code, name, shift_type, start_time, end_time, break_start, break_end,
                            required_hours, grace_late_minutes, grace_early_minutes, round_minutes,
                            ot_min_minutes, is_overnight, created_at
                     FROM shifts ORDER BY code ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| ShiftDto {
                        id: r.get("id"),
                        code: r.get("code"),
                        name: r.get("name"),
                        shift_type: r.get("shift_type"),
                        start_time: r.get("start_time"),
                        end_time: r.get("end_time"),
                        break_start: r.get("break_start"),
                        break_end: r.get("break_end"),
                        required_hours: r.get("required_hours"),
                        grace_late_minutes: r.get("grace_late_minutes"),
                        grace_early_minutes: r.get("grace_early_minutes"),
                        round_minutes: r.get("round_minutes"),
                        ot_min_minutes: r.get("ot_min_minutes"),
                        is_overnight: r.get::<i64, _>("is_overnight") != 0,
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT id, code, name, shift_type, start_time::TEXT AS start_time, end_time::TEXT AS end_time,
                            break_start::TEXT AS break_start, break_end::TEXT AS break_end,
                            required_hours, grace_late_minutes::BIGINT AS grace_late_minutes,
                            grace_early_minutes::BIGINT AS grace_early_minutes, round_minutes::BIGINT AS round_minutes,
                            ot_min_minutes::BIGINT AS ot_min_minutes, is_overnight, created_at::TEXT AS created_at
                     FROM shifts ORDER BY code ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| ShiftDto {
                        id: r.get("id"),
                        code: r.get("code"),
                        name: r.get("name"),
                        shift_type: r.get("shift_type"),
                        start_time: r.get("start_time"),
                        end_time: r.get("end_time"),
                        break_start: r.get("break_start"),
                        break_end: r.get("break_end"),
                        required_hours: r.get("required_hours"),
                        grace_late_minutes: r.get("grace_late_minutes"),
                        grace_early_minutes: r.get("grace_early_minutes"),
                        round_minutes: r.get("round_minutes"),
                        ot_min_minutes: r.get("ot_min_minutes"),
                        is_overnight: r.get("is_overnight"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
        }
    }

    pub async fn create_shift(&self, req: &CreateShiftRequest) -> Result<ShiftDto> {
        let id = Uuid::new_v4().to_string();
        let req_h = req.required_hours.unwrap_or(8.0);
        let gl = req.grace_late_minutes.unwrap_or(0);
        let ge = req.grace_early_minutes.unwrap_or(0);
        let rm = req.round_minutes.unwrap_or(0);
        let otm = req.ot_min_minutes.unwrap_or(30);
        let overnight = req.is_overnight.unwrap_or(req.shift_type == "overnight");

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO shifts (id, code, name, shift_type, start_time, end_time, break_start, break_end, required_hours, grace_late_minutes, grace_early_minutes, round_minutes, ot_min_minutes, is_overnight)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(req.code.trim())
                .bind(req.name.trim())
                .bind(req.shift_type.trim())
                .bind(req.start_time.trim())
                .bind(req.end_time.trim())
                .bind(req.break_start.as_deref().filter(|s| !s.is_empty()))
                .bind(req.break_end.as_deref().filter(|s| !s.is_empty()))
                .bind(req_h)
                .bind(gl)
                .bind(ge)
                .bind(rm)
                .bind(otm)
                .bind(if overnight { 1i64 } else { 0i64 })
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let st = chrono::NaiveTime::parse_from_str(req.start_time.trim(), "%H:%M")
                    .or_else(|_| chrono::NaiveTime::parse_from_str(req.start_time.trim(), "%H:%M:%S"))
                    .map_err(|_| anyhow!("Giờ bắt đầu không hợp lệ (HH:MM)"))?;
                let et = chrono::NaiveTime::parse_from_str(req.end_time.trim(), "%H:%M")
                    .or_else(|_| chrono::NaiveTime::parse_from_str(req.end_time.trim(), "%H:%M:%S"))
                    .map_err(|_| anyhow!("Giờ kết thúc không hợp lệ (HH:MM)"))?;
                let bs = req.break_start.as_deref().filter(|s| !s.is_empty()).and_then(|s| {
                    chrono::NaiveTime::parse_from_str(s, "%H:%M")
                        .or_else(|_| chrono::NaiveTime::parse_from_str(s, "%H:%M:%S"))
                        .ok()
                });
                let be = req.break_end.as_deref().filter(|s| !s.is_empty()).and_then(|s| {
                    chrono::NaiveTime::parse_from_str(s, "%H:%M")
                        .or_else(|_| chrono::NaiveTime::parse_from_str(s, "%H:%M:%S"))
                        .ok()
                });
                sqlx::query(
                    "INSERT INTO shifts (id, code, name, shift_type, start_time, end_time, break_start, break_end, required_hours, grace_late_minutes, grace_early_minutes, round_minutes, ot_min_minutes, is_overnight)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
                )
                .bind(&id)
                .bind(req.code.trim())
                .bind(req.name.trim())
                .bind(req.shift_type.trim())
                .bind(st)
                .bind(et)
                .bind(bs)
                .bind(be)
                .bind(req_h)
                .bind(gl as i32)
                .bind(ge as i32)
                .bind(rm as i32)
                .bind(otm as i32)
                .bind(overnight)
                .execute(p)
                .await?;
            }
        }
        self.list_shifts()
            .await?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| anyhow!("Không đọc lại được ca làm việc"))
    }

    pub async fn update_shift(&self, id: &str, req: &CreateShiftRequest) -> Result<ShiftDto> {
        let req_h = req.required_hours.unwrap_or(8.0);
        let gl = req.grace_late_minutes.unwrap_or(0);
        let ge = req.grace_early_minutes.unwrap_or(0);
        let rm = req.round_minutes.unwrap_or(0);
        let otm = req.ot_min_minutes.unwrap_or(30);
        let overnight = req.is_overnight.unwrap_or(req.shift_type == "overnight");

        let affected = match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "UPDATE shifts SET code = ?, name = ?, shift_type = ?, start_time = ?, end_time = ?,
                            break_start = ?, break_end = ?, required_hours = ?, grace_late_minutes = ?,
                            grace_early_minutes = ?, round_minutes = ?, ot_min_minutes = ?, is_overnight = ?,
                            updated_at = datetime('now')
                     WHERE id = ?",
                )
                .bind(req.code.trim())
                .bind(req.name.trim())
                .bind(req.shift_type.trim())
                .bind(req.start_time.trim())
                .bind(req.end_time.trim())
                .bind(req.break_start.as_deref().filter(|s| !s.is_empty()))
                .bind(req.break_end.as_deref().filter(|s| !s.is_empty()))
                .bind(req_h)
                .bind(gl)
                .bind(ge)
                .bind(rm)
                .bind(otm)
                .bind(if overnight { 1i64 } else { 0i64 })
                .bind(id)
                .execute(p)
                .await?
                .rows_affected()
            }
            DbPool::Postgres(p) => {
                let st = chrono::NaiveTime::parse_from_str(req.start_time.trim(), "%H:%M")
                    .or_else(|_| chrono::NaiveTime::parse_from_str(req.start_time.trim(), "%H:%M:%S"))
                    .map_err(|_| anyhow!("Giờ bắt đầu không hợp lệ (HH:MM)"))?;
                let et = chrono::NaiveTime::parse_from_str(req.end_time.trim(), "%H:%M")
                    .or_else(|_| chrono::NaiveTime::parse_from_str(req.end_time.trim(), "%H:%M:%S"))
                    .map_err(|_| anyhow!("Giờ kết thúc không hợp lệ (HH:MM)"))?;
                let bs = req.break_start.as_deref().filter(|s| !s.is_empty()).and_then(|s| {
                    chrono::NaiveTime::parse_from_str(s, "%H:%M")
                        .or_else(|_| chrono::NaiveTime::parse_from_str(s, "%H:%M:%S"))
                        .ok()
                });
                let be = req.break_end.as_deref().filter(|s| !s.is_empty()).and_then(|s| {
                    chrono::NaiveTime::parse_from_str(s, "%H:%M")
                        .or_else(|_| chrono::NaiveTime::parse_from_str(s, "%H:%M:%S"))
                        .ok()
                });
                sqlx::query(
                    "UPDATE shifts SET code = $1, name = $2, shift_type = $3, start_time = $4, end_time = $5,
                            break_start = $6, break_end = $7, required_hours = $8, grace_late_minutes = $9,
                            grace_early_minutes = $10, round_minutes = $11, ot_min_minutes = $12, is_overnight = $13,
                            updated_at = NOW()
                     WHERE id = $14",
                )
                .bind(req.code.trim())
                .bind(req.name.trim())
                .bind(req.shift_type.trim())
                .bind(st)
                .bind(et)
                .bind(bs)
                .bind(be)
                .bind(req_h)
                .bind(gl as i32)
                .bind(ge as i32)
                .bind(rm as i32)
                .bind(otm as i32)
                .bind(overnight)
                .bind(id)
                .execute(p)
                .await?
                .rows_affected()
            }
        };

        if affected == 0 {
            return Err(anyhow!("Không tìm thấy ca làm việc"));
        }

        self.list_shifts()
            .await?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| anyhow!("Không đọc lại được ca làm việc"))
    }

    pub async fn ensure_default_shift_and_assign(&self) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shifts WHERE id = ?")
                    .bind(DEFAULT_SHIFT_ID)
                    .fetch_one(p)
                    .await?;
                if exists == 0 {
                    let code_taken: i64 =
                        sqlx::query_scalar("SELECT COUNT(*) FROM shifts WHERE code = 'CA_MAC_DINH'")
                            .fetch_one(p)
                            .await?;
                    let code = if code_taken == 0 {
                        "CA_MAC_DINH".to_string()
                    } else {
                        format!("CA_MAC_DINH_{}", &Uuid::new_v4().to_string()[..4].to_uppercase())
                    };
                    sqlx::query(
                        "INSERT INTO shifts (id, code, name, shift_type, start_time, end_time, break_start, break_end, required_hours, grace_late_minutes, grace_early_minutes, round_minutes, ot_min_minutes, is_overnight)
                         VALUES (?, ?, 'Ca hành chính (Mặc định)', 'fixed', '08:00', '17:00', '12:00', '13:00', 8.0, 15, 15, 0, 30, 0)",
                    )
                    .bind(DEFAULT_SHIFT_ID)
                    .bind(code)
                    .execute(p)
                    .await?;
                }
                sqlx::query(
                    "UPDATE employees SET default_shift_id = ?, updated_at = datetime('now')
                     WHERE deleted_at IS NULL AND (default_shift_id IS NULL OR default_shift_id = '')",
                )
                .bind(DEFAULT_SHIFT_ID)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shifts WHERE id = $1")
                    .bind(DEFAULT_SHIFT_ID)
                    .fetch_one(p)
                    .await?;
                if exists == 0 {
                    let code_taken: i64 =
                        sqlx::query_scalar("SELECT COUNT(*) FROM shifts WHERE code = 'CA_MAC_DINH'")
                            .fetch_one(p)
                            .await?;
                    let code = if code_taken == 0 {
                        "CA_MAC_DINH".to_string()
                    } else {
                        format!("CA_MAC_DINH_{}", &Uuid::new_v4().to_string()[..4].to_uppercase())
                    };
                    sqlx::query(
                        "INSERT INTO shifts (id, code, name, shift_type, start_time, end_time, break_start, break_end, required_hours, grace_late_minutes, grace_early_minutes, round_minutes, ot_min_minutes, is_overnight)
                         VALUES ($1, $2, 'Ca hành chính (Mặc định)', 'fixed', '08:00', '17:00', '12:00', '13:00', 8.0, 15, 15, 0, 30, FALSE)",
                    )
                    .bind(DEFAULT_SHIFT_ID)
                    .bind(code)
                    .execute(p)
                    .await?;
                }
                sqlx::query(
                    "UPDATE employees SET default_shift_id = $1, updated_at = NOW()
                     WHERE deleted_at IS NULL AND (default_shift_id IS NULL OR default_shift_id = '')",
                )
                .bind(DEFAULT_SHIFT_ID)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn get_default_shift_id(&self) -> Option<String> {
        let shifts = self.list_shifts().await.ok()?;
        shifts
            .iter()
            .find(|s| s.id == DEFAULT_SHIFT_ID)
            .or_else(|| shifts.first())
            .map(|s| s.id.clone())
    }

    pub async fn delete_shift(&self, id: &str) -> Result<bool> {
        if id == DEFAULT_SHIFT_ID {
            return Err(anyhow!("Không thể xóa ca mặc định; chỉ có thể sửa hoặc đổi tên ca này"));
        }
        let aff = match self {
            DbPool::Sqlite(p) => sqlx::query("DELETE FROM shifts WHERE id = ?").bind(id).execute(p).await?.rows_affected(),
            DbPool::Postgres(p) => sqlx::query("DELETE FROM shifts WHERE id = $1").bind(id).execute(p).await?.rows_affected(),
        };
        Ok(aff > 0)
    }

    // --- Advanced Shift Schedules (Weekday & Date Range) ---

    pub async fn list_shift_schedules(
        &self,
        q: &ShiftScheduleQuery,
        forced_department_id: Option<&str>,
    ) -> Result<Vec<ShiftScheduleDto>> {
        let dept_filter = forced_department_id
            .map(|s| s.to_string())
            .or_else(|| q.department_id.clone().filter(|s| !s.is_empty()));
        let emp_filter = q.employee_id.clone().filter(|s| !s.is_empty());
        let shift_filter = q.shift_id.clone().filter(|s| !s.is_empty());

        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT ss.id, ss.employee_id, e.employee_code, e.full_name, d.name AS department_name,
                            ss.shift_id, sh.code AS shift_code, sh.name AS shift_name,
                            ss.schedule_type, ss.date_from, ss.date_to, ss.weekdays, ss.note, ss.created_at
                     FROM shift_schedules ss
                     JOIN employees e ON e.id = ss.employee_id AND e.deleted_at IS NULL
                     LEFT JOIN departments d ON d.id = e.department_id
                     JOIN shifts sh ON sh.id = ss.shift_id
                     WHERE (? IS NULL OR ss.employee_id = ?)
                       AND (? IS NULL OR e.department_id = ?)
                       AND (? IS NULL OR ss.shift_id = ?)
                     ORDER BY ss.created_at DESC, ss.rowid DESC",
                )
                .bind(&emp_filter)
                .bind(&emp_filter)
                .bind(&dept_filter)
                .bind(&dept_filter)
                .bind(&shift_filter)
                .bind(&shift_filter)
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| ShiftScheduleDto {
                        id: r.get("id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        full_name: r.get("full_name"),
                        department_name: r.get("department_name"),
                        shift_id: r.get("shift_id"),
                        shift_code: r.get("shift_code"),
                        shift_name: r.get("shift_name"),
                        schedule_type: r.get("schedule_type"),
                        date_from: r.get("date_from"),
                        date_to: r.get("date_to"),
                        weekdays: r.get("weekdays"),
                        note: r.get("note"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT ss.id, ss.employee_id, e.employee_code, e.full_name, d.name AS department_name,
                            ss.shift_id, sh.code AS shift_code, sh.name AS shift_name,
                            ss.schedule_type, ss.date_from::TEXT AS date_from, ss.date_to::TEXT AS date_to,
                            ss.weekdays, ss.note, ss.created_at::TEXT AS created_at
                     FROM shift_schedules ss
                     JOIN employees e ON e.id = ss.employee_id AND e.deleted_at IS NULL
                     LEFT JOIN departments d ON d.id = e.department_id
                     JOIN shifts sh ON sh.id = ss.shift_id
                     WHERE ($1::TEXT IS NULL OR ss.employee_id = $1)
                       AND ($2::TEXT IS NULL OR e.department_id = $2)
                       AND ($3::TEXT IS NULL OR ss.shift_id = $3)
                     ORDER BY ss.created_at DESC",
                )
                .bind(&emp_filter)
                .bind(&dept_filter)
                .bind(&shift_filter)
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| ShiftScheduleDto {
                        id: r.get("id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        full_name: r.get("full_name"),
                        department_name: r.get("department_name"),
                        shift_id: r.get("shift_id"),
                        shift_code: r.get("shift_code"),
                        shift_name: r.get("shift_name"),
                        schedule_type: r.get("schedule_type"),
                        date_from: r.get("date_from"),
                        date_to: r.get("date_to"),
                        weekdays: r.get("weekdays"),
                        note: r.get("note"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
        }
    }

    pub async fn create_shift_schedules_bulk(
        &self,
        req: &CreateShiftSchedulesBulkRequest,
        forced_department_id: Option<&str>,
    ) -> Result<u64> {
        let stype = req.schedule_type.trim();
        if stype != "date_range" && stype != "weekday" {
            return Err(anyhow!("schedule_type phải là 'date_range' hoặc 'weekday'"));
        }

        let df = req.date_from.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let dt = req.date_to.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if stype == "date_range" {
            let (Some(s_from), Some(s_to)) = (df, dt) else {
                return Err(anyhow!("Gán ca theo khoảng ngày cần đủ Từ ngày và Đến ngày"));
            };
            let d1 = NaiveDate::parse_from_str(s_from, "%Y-%m-%d")
                .map_err(|_| anyhow!("date_from phải là YYYY-MM-DD"))?;
            let d2 = NaiveDate::parse_from_str(s_to, "%Y-%m-%d")
                .map_err(|_| anyhow!("date_to phải là YYYY-MM-DD"))?;
            if d2 < d1 {
                return Err(anyhow!("Đến ngày phải >= Từ ngày"));
            }
        }

        let weekdays_str: Option<String> = if stype == "weekday" {
            let mut days: Vec<u8> = req
                .weekdays
                .clone()
                .unwrap_or_default()
                .into_iter()
                .filter(|d| (1..=7).contains(d))
                .collect();
            days.sort_unstable();
            days.dedup();
            if days.is_empty() {
                return Err(anyhow!("Vui lòng chọn ít nhất một thứ trong tuần"));
            }
            Some(days.into_iter().map(|d| d.to_string()).collect::<Vec<_>>().join(","))
        } else {
            None
        };

        let mut target_ids: Vec<String> = req
            .employee_ids
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect();
        if target_ids.is_empty() {
            let (emps, _) = self
                .list_employees(
                    &EmployeeQuery {
                        search: None,
                        department_id: req.department_id.clone(),
                        status: Some("active".to_string()),
                        has_biometric: None,
                        privilege: None,
                        default_shift_id: None,
                        page: Some(1),
                        limit: Some(1000),
                    },
                    false,
                    forced_department_id,
                )
                .await?;
            target_ids = emps.into_iter().map(|e| e.id).collect();
        }
        if target_ids.is_empty() {
            return Err(anyhow!("Không có nhân viên nào để gán ca"));
        }

        let note = req.note.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let mut created = 0u64;
        for emp_id in target_ids {
            let id = Uuid::new_v4().to_string();
            match self {
                DbPool::Sqlite(p) => {
                    sqlx::query(
                        "INSERT INTO shift_schedules (id, employee_id, shift_id, schedule_type, date_from, date_to, weekdays, note)
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(&id)
                    .bind(&emp_id)
                    .bind(req.shift_id.trim())
                    .bind(stype)
                    .bind(df)
                    .bind(dt)
                    .bind(&weekdays_str)
                    .bind(note)
                    .execute(p)
                    .await?;
                }
                DbPool::Postgres(p) => {
                    let df_d = df.and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                    let dt_d = dt.and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                    sqlx::query(
                        "INSERT INTO shift_schedules (id, employee_id, shift_id, schedule_type, date_from, date_to, weekdays, note)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    )
                    .bind(&id)
                    .bind(&emp_id)
                    .bind(req.shift_id.trim())
                    .bind(stype)
                    .bind(df_d)
                    .bind(dt_d)
                    .bind(&weekdays_str)
                    .bind(note)
                    .execute(p)
                    .await?;
                }
            }
            created += 1;
        }
        Ok(created)
    }

    pub async fn delete_shift_schedule(&self, id: &str) -> Result<bool> {
        let aff = match self {
            DbPool::Sqlite(p) => sqlx::query("DELETE FROM shift_schedules WHERE id = ?")
                .bind(id)
                .execute(p)
                .await?
                .rows_affected(),
            DbPool::Postgres(p) => sqlx::query("DELETE FROM shift_schedules WHERE id = $1")
                .bind(id)
                .execute(p)
                .await?
                .rows_affected(),
        };
        Ok(aff > 0)
    }

    // --- Holidays ---

    pub async fn list_holidays(&self) -> Result<Vec<HolidayDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query("SELECT id, date, name, ot_multiplier, created_at FROM holidays ORDER BY date ASC")
                    .fetch_all(p)
                    .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| HolidayDto {
                        id: r.get("id"),
                        date: r.get("date"),
                        name: r.get("name"),
                        ot_multiplier: r.get("ot_multiplier"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT id, date::TEXT AS date, name, ot_multiplier, created_at::TEXT AS created_at FROM holidays ORDER BY date ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| HolidayDto {
                        id: r.get("id"),
                        date: r.get("date"),
                        name: r.get("name"),
                        ot_multiplier: r.get("ot_multiplier"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
        }
    }

    pub async fn create_holiday(&self, req: &CreateHolidayRequest) -> Result<HolidayDto> {
        let id = Uuid::new_v4().to_string();
        let mult = req.ot_multiplier.unwrap_or(3.0);
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query("INSERT INTO holidays (id, date, name, ot_multiplier) VALUES (?, ?, ?, ?)")
                    .bind(&id)
                    .bind(req.date.trim())
                    .bind(req.name.trim())
                    .bind(mult)
                    .execute(p)
                    .await?;
            }
            DbPool::Postgres(p) => {
                let d = NaiveDate::parse_from_str(req.date.trim(), "%Y-%m-%d")
                    .map_err(|_| anyhow!("Ngày lễ phải có định dạng YYYY-MM-DD"))?;
                sqlx::query("INSERT INTO holidays (id, date, name, ot_multiplier) VALUES ($1, $2, $3, $4)")
                    .bind(&id)
                    .bind(d)
                    .bind(req.name.trim())
                    .bind(mult)
                    .execute(p)
                    .await?;
            }
        }
        self.list_holidays()
            .await?
            .into_iter()
            .find(|h| h.id == id)
            .ok_or_else(|| anyhow!("Không đọc lại được ngày lễ"))
    }

    pub async fn delete_holiday(&self, id: &str) -> Result<bool> {
        let aff = match self {
            DbPool::Sqlite(p) => sqlx::query("DELETE FROM holidays WHERE id = ?").bind(id).execute(p).await?.rows_affected(),
            DbPool::Postgres(p) => sqlx::query("DELETE FROM holidays WHERE id = $1").bind(id).execute(p).await?.rows_affected(),
        };
        Ok(aff > 0)
    }

    // --- Timesheets Calculation & Query ---

    pub async fn is_month_closed(&self, year_month: &str) -> Result<bool> {
        let cnt: i64 = match self {
            DbPool::Sqlite(p) => {
                sqlx::query_scalar("SELECT COUNT(*) FROM monthly_closures WHERE year_month = ?")
                    .bind(year_month)
                    .fetch_one(p)
                    .await?
            }
            DbPool::Postgres(p) => {
                sqlx::query_scalar("SELECT COUNT(*) FROM monthly_closures WHERE year_month = $1")
                    .bind(year_month)
                    .fetch_one(p)
                    .await?
            }
        };
        Ok(cnt > 0)
    }

    pub async fn calculate_daily_timesheets(
        &self,
        req: &CalculateTimesheetsRequest,
        forced_department_id: Option<&str>,
    ) -> Result<u64> {
        let d_from = NaiveDate::parse_from_str(req.date_from.trim(), "%Y-%m-%d")
            .map_err(|_| anyhow!("date_from phải là YYYY-MM-DD"))?;
        let d_to = NaiveDate::parse_from_str(req.date_to.trim(), "%Y-%m-%d")
            .map_err(|_| anyhow!("date_to phải là YYYY-MM-DD"))?;
        if d_to < d_from {
            return Err(anyhow!("date_to phải >= date_from"));
        }

        let shifts = self.list_shifts().await?;
        let shift_map: HashMap<String, ShiftDto> = shifts.into_iter().map(|s| (s.id.clone(), s)).collect();
        let all_schedules = self
            .list_shift_schedules(
                &ShiftScheduleQuery {
                    employee_id: req.employee_id.clone(),
                    department_id: req.department_id.clone(),
                    shift_id: None,
                },
                forced_department_id,
            )
            .await
            .unwrap_or_default();
        let mut schedules_by_emp: HashMap<String, Vec<ShiftScheduleDto>> = HashMap::new();
        for sc in all_schedules {
            schedules_by_emp.entry(sc.employee_id.clone()).or_default().push(sc);
        }
        let holidays: HashSet<String> = self.list_holidays().await?.into_iter().map(|h| h.date).collect();
        let approved_leaves = self.list_leave_requests(None, Some("approved"), None).await?;
        let settings = self.get_settings().await.ok().flatten().unwrap_or_default();
        let ot_policy = OvertimePolicy::from(&settings);
        let debounce = req.debounce_minutes.unwrap_or(5);

        let (mut employees, _) = self
            .list_employees(
                &EmployeeQuery {
                    search: None,
                    department_id: req.department_id.clone(),
                    status: None,
                    has_biometric: None,
                    privilege: None,
                    default_shift_id: None,
                    page: Some(1),
                    limit: Some(500),
                },
                false,
                forced_department_id,
            )
            .await?;
        if let Some(ref eid) = req.employee_id {
            employees.retain(|e| &e.id == eid);
        }

        let wide_from = (d_from - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let wide_to = (d_to + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let raw_punches: Vec<(i64, String)> = match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT enroll_id, punch_time FROM raw_attendance_logs WHERE punch_time >= ? AND punch_time <= ?",
                )
                .bind(&wide_from)
                .bind(format!("{}T23:59:59Z", wide_to))
                .fetch_all(p)
                .await?;
                rows.into_iter()
                    .map(|r| (r.get::<i64, _>("enroll_id"), r.get::<String, _>("punch_time")))
                    .collect()
            }
            DbPool::Postgres(p) => {
                let df = NaiveDate::parse_from_str(&wide_from, "%Y-%m-%d").ok();
                let dt = NaiveDate::parse_from_str(&wide_to, "%Y-%m-%d").ok();
                let rows = sqlx::query(
                    "SELECT enroll_id::BIGINT AS enroll_id, punch_time::TEXT AS punch_time
                     FROM raw_attendance_logs
                     WHERE ($1::DATE IS NULL OR punch_time::DATE >= $1) AND ($2::DATE IS NULL OR punch_time::DATE <= $2)",
                )
                .bind(df)
                .bind(dt)
                .fetch_all(p)
                .await?;
                rows.into_iter()
                    .map(|r| (r.get::<i64, _>("enroll_id"), r.get::<String, _>("punch_time")))
                    .collect()
            }
        };

        let mut punch_map: HashMap<(i64, NaiveDate), Vec<DateTime<Local>>> = HashMap::new();
        for (enroll_id, raw_t) in raw_punches {
            if let Some(dt) = parse_local_punch(&raw_t) {
                let d = dt.date_naive();
                if d >= d_from && d <= d_to {
                    punch_map.entry((enroll_id, d)).or_default().push(dt);
                }
            }
        }

        let mut count = 0u64;
        let mut cur_d = d_from;
        while cur_d <= d_to {
            let ym = cur_d.format("%Y-%m").to_string();
            if self.is_month_closed(&ym).await? {
                cur_d = cur_d + chrono::Duration::days(1);
                continue;
            }
            let cur_str = cur_d.format("%Y-%m-%d").to_string();
            let is_holiday = holidays.contains(&cur_str);
            let cur_wd_str = cur_d.weekday().number_from_monday().to_string();

            for emp in &employees {
                let resolved_shift_id = schedules_by_emp.get(&emp.id).and_then(|list| {
                    // Priority 1: date_range schedule matching cur_str (list is newest-first)
                    let by_range = list.iter().find(|sc| {
                        sc.schedule_type == "date_range"
                            && sc.date_from.as_deref().map_or(false, |f| cur_str.as_str() >= f)
                            && sc.date_to.as_deref().map_or(false, |t| cur_str.as_str() <= t)
                    });
                    if let Some(sc) = by_range {
                        return Some(sc.shift_id.as_str());
                    }
                    // Priority 2: weekday schedule matching cur_wd_str (and optional date_from..date_to)
                    let by_wd = list.iter().find(|sc| {
                        sc.schedule_type == "weekday"
                            && sc.weekdays
                                .as_deref()
                                .map_or(false, |w| w.split(',').any(|d| d.trim() == cur_wd_str))
                            && sc.date_from.as_deref().map_or(true, |f| cur_str.as_str() >= f)
                            && sc.date_to.as_deref().map_or(true, |t| cur_str.as_str() <= t)
                    });
                    by_wd.map(|sc| sc.shift_id.as_str())
                });
                let shift_opt = resolved_shift_id
                    .or(emp.default_shift_id.as_deref())
                    .and_then(|sid| shift_map.get(sid));
                let day_punches = punch_map
                    .get(&(emp.enroll_id, cur_d))
                    .map(|v| v.as_slice())
                    .unwrap_or(&[]);
                let has_leave = approved_leaves.iter().any(|lv| {
                    lv.employee_id == emp.id
                        && lv.start_date <= cur_str
                        && lv.end_date >= cur_str
                });

                let computed = compute_day_timesheet_with_policy(
                    cur_d,
                    shift_opt,
                    day_punches,
                    is_holiday,
                    has_leave,
                    debounce,
                    &ot_policy,
                );

                let ts_id = Uuid::new_v4().to_string();
                match self {
                    DbPool::Sqlite(p) => {
                        let res = sqlx::query(
                            "INSERT INTO daily_timesheets (
                                id, employee_id, work_date, shift_id, check_in, check_out,
                                work_units, worked_minutes, late_minutes, early_leave_minutes,
                                ot_normal_minutes, ot_weekend_minutes, ot_holiday_minutes,
                                symbol, status
                             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                             ON CONFLICT(employee_id, work_date) DO UPDATE SET
                                shift_id = excluded.shift_id,
                                check_in = excluded.check_in,
                                check_out = excluded.check_out,
                                work_units = excluded.work_units,
                                worked_minutes = excluded.worked_minutes,
                                late_minutes = excluded.late_minutes,
                                early_leave_minutes = excluded.early_leave_minutes,
                                ot_normal_minutes = excluded.ot_normal_minutes,
                                ot_weekend_minutes = excluded.ot_weekend_minutes,
                                ot_holiday_minutes = excluded.ot_holiday_minutes,
                                symbol = excluded.symbol,
                                status = excluded.status,
                                updated_at = datetime('now')
                             WHERE daily_timesheets.is_locked = 0 AND daily_timesheets.is_manually_adjusted = 0",
                        )
                        .bind(&ts_id)
                        .bind(&emp.id)
                        .bind(&computed.work_date)
                        .bind(&computed.shift_id)
                        .bind(&computed.check_in)
                        .bind(&computed.check_out)
                        .bind(computed.work_units)
                        .bind(computed.worked_minutes)
                        .bind(computed.late_minutes)
                        .bind(computed.early_leave_minutes)
                        .bind(computed.ot_normal_minutes)
                        .bind(computed.ot_weekend_minutes)
                        .bind(computed.ot_holiday_minutes)
                        .bind(&computed.symbol)
                        .bind(&computed.status)
                        .execute(p)
                        .await?;
                        count += res.rows_affected();
                    }
                    DbPool::Postgres(p) => {
                        let res = sqlx::query(
                            "INSERT INTO daily_timesheets (
                                id, employee_id, work_date, shift_id, check_in, check_out,
                                work_units, worked_minutes, late_minutes, early_leave_minutes,
                                ot_normal_minutes, ot_weekend_minutes, ot_holiday_minutes,
                                symbol, status
                             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
                             ON CONFLICT(employee_id, work_date) DO UPDATE SET
                                shift_id = excluded.shift_id,
                                check_in = excluded.check_in,
                                check_out = excluded.check_out,
                                work_units = excluded.work_units,
                                worked_minutes = excluded.worked_minutes,
                                late_minutes = excluded.late_minutes,
                                early_leave_minutes = excluded.early_leave_minutes,
                                ot_normal_minutes = excluded.ot_normal_minutes,
                                ot_weekend_minutes = excluded.ot_weekend_minutes,
                                ot_holiday_minutes = excluded.ot_holiday_minutes,
                                symbol = excluded.symbol,
                                status = excluded.status,
                                updated_at = NOW()
                             WHERE daily_timesheets.is_locked = FALSE AND daily_timesheets.is_manually_adjusted = FALSE",
                        )
                        .bind(&ts_id)
                        .bind(&emp.id)
                        .bind(cur_d)
                        .bind(&computed.shift_id)
                        .bind(&computed.check_in)
                        .bind(&computed.check_out)
                        .bind(computed.work_units)
                        .bind(computed.worked_minutes as i32)
                        .bind(computed.late_minutes as i32)
                        .bind(computed.early_leave_minutes as i32)
                        .bind(computed.ot_normal_minutes as i32)
                        .bind(computed.ot_weekend_minutes as i32)
                        .bind(computed.ot_holiday_minutes as i32)
                        .bind(&computed.symbol)
                        .bind(&computed.status)
                        .execute(p)
                        .await?;
                        count += res.rows_affected();
                    }
                }
            }

            cur_d = cur_d + chrono::Duration::days(1);
        }

        Ok(count)
    }

    pub async fn query_daily_timesheets(
        &self,
        q: &DailyTimesheetQuery,
        forced_department_id: Option<&str>,
    ) -> Result<(Vec<DailyTimesheetDto>, u64)> {
        let page = q.page.unwrap_or(1).max(1);
        let limit = q.limit.unwrap_or(50).clamp(1, 50_000);
        let offset = (page - 1) * limit;

        let search_like = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_lowercase()));
        let dept_filter = forced_department_id
            .map(|s| s.to_string())
            .or_else(|| q.department_id.clone().filter(|s| !s.is_empty()));
        let status_filter = q.status.clone().filter(|s| !s.is_empty());
        let date_from = q.date_from.clone().filter(|s| !s.is_empty());
        let date_to = q.date_to.clone().filter(|s| !s.is_empty());

        match self {
            DbPool::Sqlite(p) => {
                let mut conds = vec!["1=1".to_string()];
                if date_from.is_some() {
                    conds.push("t.work_date >= ?".to_string());
                }
                if date_to.is_some() {
                    conds.push("t.work_date <= ?".to_string());
                }
                if dept_filter.is_some() {
                    conds.push("e.department_id = ?".to_string());
                }
                if status_filter.is_some() {
                    conds.push("t.status = ?".to_string());
                }
                if search_like.is_some() {
                    conds.push("(LOWER(e.full_name) LIKE ? OR LOWER(COALESCE(e.mcc_name, '')) LIKE ? OR LOWER(e.employee_code) LIKE ? OR CAST(e.enroll_id AS TEXT) LIKE ?)".to_string());
                }
                let where_sql = conds.join(" AND ");

                let count_sql = format!(
                    "SELECT COUNT(*) FROM daily_timesheets t JOIN employees e ON e.id = t.employee_id WHERE {}",
                    where_sql
                );
                let mut cq = sqlx::query_scalar::<_, i64>(&count_sql);
                if let Some(ref v) = date_from { cq = cq.bind(v); }
                if let Some(ref v) = date_to { cq = cq.bind(v); }
                if let Some(ref v) = dept_filter { cq = cq.bind(v); }
                if let Some(ref v) = status_filter { cq = cq.bind(v); }
                if let Some(ref s) = search_like { cq = cq.bind(s).bind(s).bind(s).bind(s); }
                let total = cq.fetch_one(p).await? as u64;

                let list_sql = format!(
                    "SELECT t.id, t.employee_id, e.employee_code, e.enroll_id, e.full_name, e.mcc_name,
                            d.name AS department_name, t.work_date, t.shift_id, sh.name AS shift_name,
                            t.check_in, t.check_out, t.work_units, t.worked_minutes, t.late_minutes,
                            t.early_leave_minutes, t.ot_normal_minutes, t.ot_weekend_minutes, t.ot_holiday_minutes,
                            t.symbol, t.status, t.is_manually_adjusted, t.is_locked
                     FROM daily_timesheets t
                     JOIN employees e ON e.id = t.employee_id
                     LEFT JOIN departments d ON d.id = e.department_id
                     LEFT JOIN shifts sh ON sh.id = t.shift_id
                     WHERE {}
                     ORDER BY t.work_date DESC, e.enroll_id ASC
                     LIMIT ? OFFSET ?",
                    where_sql
                );
                let mut lq = sqlx::query(&list_sql);
                if let Some(ref v) = date_from { lq = lq.bind(v); }
                if let Some(ref v) = date_to { lq = lq.bind(v); }
                if let Some(ref v) = dept_filter { lq = lq.bind(v); }
                if let Some(ref v) = status_filter { lq = lq.bind(v); }
                if let Some(ref s) = search_like { lq = lq.bind(s).bind(s).bind(s).bind(s); }
                lq = lq.bind(limit as i64).bind(offset as i64);

                let rows = lq.fetch_all(p).await?;
                let items = rows
                    .into_iter()
                    .map(|r| DailyTimesheetDto {
                        id: r.get("id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        enroll_id: r.get("enroll_id"),
                        full_name: r.get("full_name"),
                        mcc_name: r.get("mcc_name"),
                        department_name: r.get("department_name"),
                        work_date: r.get("work_date"),
                        shift_id: r.get("shift_id"),
                        shift_name: r.get("shift_name"),
                        check_in: r.get("check_in"),
                        check_out: r.get("check_out"),
                        work_units: r.get("work_units"),
                        worked_minutes: r.get("worked_minutes"),
                        late_minutes: r.get("late_minutes"),
                        early_leave_minutes: r.get("early_leave_minutes"),
                        ot_normal_minutes: r.get("ot_normal_minutes"),
                        ot_weekend_minutes: r.get("ot_weekend_minutes"),
                        ot_holiday_minutes: r.get("ot_holiday_minutes"),
                        symbol: r.get("symbol"),
                        status: r.get("status"),
                        is_manually_adjusted: r.get::<i64, _>("is_manually_adjusted") != 0,
                        is_locked: r.get::<i64, _>("is_locked") != 0,
                    })
                    .collect();
                Ok((items, total))
            }
            DbPool::Postgres(p) => {
                let df = date_from.as_deref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                let dt = date_to.as_deref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*)
                     FROM daily_timesheets t
                     JOIN employees e ON e.id = t.employee_id
                     WHERE ($1::DATE IS NULL OR t.work_date >= $1)
                       AND ($2::DATE IS NULL OR t.work_date <= $2)
                       AND ($3::TEXT IS NULL OR e.department_id = $3)
                       AND ($4::TEXT IS NULL OR t.status = $4)
                       AND ($5::TEXT IS NULL OR LOWER(e.full_name) LIKE $5 OR LOWER(COALESCE(e.mcc_name, '')) LIKE $5 OR LOWER(e.employee_code) LIKE $5 OR e.enroll_id::TEXT LIKE $5)",
                )
                .bind(df)
                .bind(dt)
                .bind(&dept_filter)
                .bind(&status_filter)
                .bind(&search_like)
                .fetch_one(p)
                .await?;

                let rows = sqlx::query(
                    "SELECT t.id, t.employee_id, e.employee_code, e.enroll_id::BIGINT AS enroll_id, e.full_name, e.mcc_name,
                            d.name AS department_name, t.work_date::TEXT AS work_date, t.shift_id, sh.name AS shift_name,
                            t.check_in, t.check_out, t.work_units, t.worked_minutes::BIGINT AS worked_minutes,
                            t.late_minutes::BIGINT AS late_minutes, t.early_leave_minutes::BIGINT AS early_leave_minutes,
                            t.ot_normal_minutes::BIGINT AS ot_normal_minutes, t.ot_weekend_minutes::BIGINT AS ot_weekend_minutes,
                            t.ot_holiday_minutes::BIGINT AS ot_holiday_minutes, t.symbol, t.status, t.is_manually_adjusted, t.is_locked
                     FROM daily_timesheets t
                     JOIN employees e ON e.id = t.employee_id
                     LEFT JOIN departments d ON d.id = e.department_id
                     LEFT JOIN shifts sh ON sh.id = t.shift_id
                     WHERE ($1::DATE IS NULL OR t.work_date >= $1)
                       AND ($2::DATE IS NULL OR t.work_date <= $2)
                       AND ($3::TEXT IS NULL OR e.department_id = $3)
                       AND ($4::TEXT IS NULL OR t.status = $4)
                       AND ($5::TEXT IS NULL OR LOWER(e.full_name) LIKE $5 OR LOWER(COALESCE(e.mcc_name, '')) LIKE $5 OR LOWER(e.employee_code) LIKE $5 OR e.enroll_id::TEXT LIKE $5)
                     ORDER BY t.work_date DESC, e.enroll_id ASC
                     LIMIT $6 OFFSET $7",
                )
                .bind(df)
                .bind(dt)
                .bind(&dept_filter)
                .bind(&status_filter)
                .bind(&search_like)
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(p)
                .await?;

                let items = rows
                    .into_iter()
                    .map(|r| DailyTimesheetDto {
                        id: r.get("id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        enroll_id: r.get("enroll_id"),
                        full_name: r.get("full_name"),
                        mcc_name: r.get("mcc_name"),
                        department_name: r.get("department_name"),
                        work_date: r.get("work_date"),
                        shift_id: r.get("shift_id"),
                        shift_name: r.get("shift_name"),
                        check_in: r.get("check_in"),
                        check_out: r.get("check_out"),
                        work_units: r.get("work_units"),
                        worked_minutes: r.get("worked_minutes"),
                        late_minutes: r.get("late_minutes"),
                        early_leave_minutes: r.get("early_leave_minutes"),
                        ot_normal_minutes: r.get("ot_normal_minutes"),
                        ot_weekend_minutes: r.get("ot_weekend_minutes"),
                        ot_holiday_minutes: r.get("ot_holiday_minutes"),
                        symbol: r.get("symbol"),
                        status: r.get("status"),
                        is_manually_adjusted: r.get("is_manually_adjusted"),
                        is_locked: r.get("is_locked"),
                    })
                    .collect();
                Ok((items, total as u64))
            }
        }
    }

    pub async fn adjust_daily_timesheet(
        &self,
        id: &str,
        req: &AdjustTimesheetRequest,
        adjusted_by: &str,
    ) -> Result<()> {
        if req.reason.trim().is_empty() {
            return Err(anyhow!("Vui lòng nhập lý do điều chỉnh công"));
        }
        let (work_date, old_in, old_out, old_sym, is_locked): (String, Option<String>, Option<String>, String, bool) = match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query("SELECT work_date, check_in, check_out, symbol, is_locked FROM daily_timesheets WHERE id = ?")
                    .bind(id)
                    .fetch_optional(p)
                    .await?
                    .ok_or_else(|| anyhow!("Không tìm thấy bảng công ngày"))?;
                (row.get("work_date"), row.get("check_in"), row.get("check_out"), row.get("symbol"), row.get::<i64, _>("is_locked") != 0)
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query("SELECT work_date::TEXT AS work_date, check_in, check_out, symbol, is_locked FROM daily_timesheets WHERE id = $1")
                    .bind(id)
                    .fetch_optional(p)
                    .await?
                    .ok_or_else(|| anyhow!("Không tìm thấy bảng công ngày"))?;
                (row.get("work_date"), row.get("check_in"), row.get("check_out"), row.get("symbol"), row.get("is_locked"))
            }
        };

        let ym = work_date.get(..7).unwrap_or("");
        if is_locked || self.is_month_closed(ym).await? {
            return Err(anyhow!("Tháng {} đã chốt sổ công, không thể điều chỉnh", ym));
        }

        let adj_id = Uuid::new_v4().to_string();
        let new_in = req.check_in.clone().or(old_in.clone());
        let new_out = req.check_out.clone().or(old_out.clone());
        let new_sym = req.symbol.clone().unwrap_or_else(|| old_sym.clone());
        let new_status = req.status.as_deref().unwrap_or("ok");

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "UPDATE daily_timesheets SET check_in = ?, check_out = ?, symbol = ?, work_units = COALESCE(?, work_units), status = ?, is_manually_adjusted = 1, updated_at = datetime('now') WHERE id = ?",
                )
                .bind(&new_in)
                .bind(&new_out)
                .bind(&new_sym)
                .bind(req.work_units)
                .bind(new_status)
                .bind(id)
                .execute(p)
                .await?;

                sqlx::query(
                    "INSERT INTO timesheet_adjustments (id, timesheet_id, adjusted_by, old_check_in, new_check_in, old_check_out, new_check_out, old_symbol, new_symbol, reason)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&adj_id)
                .bind(id)
                .bind(adjusted_by)
                .bind(&old_in)
                .bind(&new_in)
                .bind(&old_out)
                .bind(&new_out)
                .bind(&old_sym)
                .bind(&new_sym)
                .bind(req.reason.trim())
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "UPDATE daily_timesheets SET check_in = $1, check_out = $2, symbol = $3, work_units = COALESCE($4, work_units), status = $5, is_manually_adjusted = TRUE, updated_at = NOW() WHERE id = $6",
                )
                .bind(&new_in)
                .bind(&new_out)
                .bind(&new_sym)
                .bind(req.work_units)
                .bind(new_status)
                .bind(id)
                .execute(p)
                .await?;

                sqlx::query(
                    "INSERT INTO timesheet_adjustments (id, timesheet_id, adjusted_by, old_check_in, new_check_in, old_check_out, new_check_out, old_symbol, new_symbol, reason)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(&adj_id)
                .bind(id)
                .bind(adjusted_by)
                .bind(&old_in)
                .bind(&new_in)
                .bind(&old_out)
                .bind(&new_out)
                .bind(&old_sym)
                .bind(&new_sym)
                .bind(req.reason.trim())
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    // --- Leave Requests ---

    pub async fn list_leave_requests(
        &self,
        forced_department_id: Option<&str>,
        status: Option<&str>,
        employee_id: Option<&str>,
    ) -> Result<Vec<LeaveRequestDto>> {
        let st_filter = status.filter(|s| !s.is_empty());
        let emp_filter = employee_id.filter(|s| !s.is_empty());
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT lr.id, lr.employee_id, e.employee_code, e.full_name, d.name AS department_name,
                            lr.leave_type, lr.start_date, lr.end_date, lr.total_days, lr.reason, lr.status, lr.created_at
                     FROM leave_requests lr
                     JOIN employees e ON e.id = lr.employee_id
                     LEFT JOIN departments d ON d.id = e.department_id
                     WHERE (? IS NULL OR e.department_id = ?)
                       AND (? IS NULL OR lr.status = ?)
                       AND (? IS NULL OR lr.employee_id = ?)
                     ORDER BY lr.created_at DESC",
                )
                .bind(forced_department_id)
                .bind(forced_department_id)
                .bind(st_filter)
                .bind(st_filter)
                .bind(emp_filter)
                .bind(emp_filter)
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| LeaveRequestDto {
                        id: r.get("id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        full_name: r.get("full_name"),
                        department_name: r.get("department_name"),
                        leave_type: r.get("leave_type"),
                        start_date: r.get("start_date"),
                        end_date: r.get("end_date"),
                        total_days: r.get("total_days"),
                        reason: r.get("reason"),
                        status: r.get("status"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT lr.id, lr.employee_id, e.employee_code, e.full_name, d.name AS department_name,
                            lr.leave_type, lr.start_date::TEXT AS start_date, lr.end_date::TEXT AS end_date,
                            lr.total_days, lr.reason, lr.status, lr.created_at::TEXT AS created_at
                     FROM leave_requests lr
                     JOIN employees e ON e.id = lr.employee_id
                     LEFT JOIN departments d ON d.id = e.department_id
                     WHERE ($1::TEXT IS NULL OR e.department_id = $1)
                       AND ($2::TEXT IS NULL OR lr.status = $2)
                       AND ($3::TEXT IS NULL OR lr.employee_id = $3)
                     ORDER BY lr.created_at DESC",
                )
                .bind(forced_department_id)
                .bind(st_filter)
                .bind(emp_filter)
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| LeaveRequestDto {
                        id: r.get("id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        full_name: r.get("full_name"),
                        department_name: r.get("department_name"),
                        leave_type: r.get("leave_type"),
                        start_date: r.get("start_date"),
                        end_date: r.get("end_date"),
                        total_days: r.get("total_days"),
                        reason: r.get("reason"),
                        status: r.get("status"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
        }
    }

    pub async fn create_leave_request(&self, req: &CreateLeaveRequest) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO leave_requests (id, employee_id, leave_type, start_date, end_date, total_days, reason) VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&req.employee_id)
                .bind(&req.leave_type)
                .bind(req.start_date.trim())
                .bind(req.end_date.trim())
                .bind(req.total_days)
                .bind(req.reason.as_deref())
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let sd = NaiveDate::parse_from_str(req.start_date.trim(), "%Y-%m-%d")?;
                let ed = NaiveDate::parse_from_str(req.end_date.trim(), "%Y-%m-%d")?;
                sqlx::query(
                    "INSERT INTO leave_requests (id, employee_id, leave_type, start_date, end_date, total_days, reason) VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(&id)
                .bind(&req.employee_id)
                .bind(&req.leave_type)
                .bind(sd)
                .bind(ed)
                .bind(req.total_days)
                .bind(req.reason.as_deref())
                .execute(p)
                .await?;
            }
        }
        Ok(id)
    }

    pub async fn decide_leave_request(
        &self,
        id: &str,
        status: &str,
        approved_by: &str,
    ) -> Result<()> {
        if !matches!(status, "approved" | "rejected") {
            return Err(anyhow!("Trạng thái duyệt không hợp lệ"));
        }
        let (emp_id, leave_type, total_days, cur_status): (String, String, f64, String) = match self {
            DbPool::Sqlite(p) => {
                let r = sqlx::query("SELECT employee_id, leave_type, total_days, status FROM leave_requests WHERE id = ?")
                    .bind(id)
                    .fetch_optional(p)
                    .await?
                    .ok_or_else(|| anyhow!("Không tìm thấy đơn xin phép"))?;
                (r.get("employee_id"), r.get("leave_type"), r.get("total_days"), r.get("status"))
            }
            DbPool::Postgres(p) => {
                let r = sqlx::query("SELECT employee_id, leave_type, total_days, status FROM leave_requests WHERE id = $1")
                    .bind(id)
                    .fetch_optional(p)
                    .await?
                    .ok_or_else(|| anyhow!("Không tìm thấy đơn xin phép"))?;
                (r.get("employee_id"), r.get("leave_type"), r.get("total_days"), r.get("status"))
            }
        };
        if cur_status != "pending" {
            return Err(anyhow!("Đơn này đã được xử lý trước đó"));
        }

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query("UPDATE leave_requests SET status = ?, approved_by = ?, updated_at = datetime('now') WHERE id = ?")
                    .bind(status)
                    .bind(approved_by)
                    .bind(id)
                    .execute(p)
                    .await?;
                if status == "approved" && leave_type == "annual" {
                    sqlx::query("UPDATE employees SET annual_leave_balance = MAX(0, annual_leave_balance - ?) WHERE id = ?")
                        .bind(total_days)
                        .bind(&emp_id)
                        .execute(p)
                        .await?;
                }
            }
            DbPool::Postgres(p) => {
                sqlx::query("UPDATE leave_requests SET status = $1, approved_by = $2, updated_at = NOW() WHERE id = $3")
                    .bind(status)
                    .bind(approved_by)
                    .bind(id)
                    .execute(p)
                    .await?;
                if status == "approved" && leave_type == "annual" {
                    sqlx::query("UPDATE employees SET annual_leave_balance = GREATEST(0, annual_leave_balance - $1) WHERE id = $2")
                        .bind(total_days)
                        .bind(&emp_id)
                        .execute(p)
                        .await?;
                }
            }
        }
        Ok(())
    }

    // --- Monthly Closures ---

    pub async fn list_monthly_closures(&self) -> Result<Vec<MonthlyClosureDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query("SELECT id, year_month, closed_by, closed_at, notes FROM monthly_closures ORDER BY year_month DESC")
                    .fetch_all(p)
                    .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| MonthlyClosureDto {
                        id: r.get("id"),
                        year_month: r.get("year_month"),
                        closed_by: r.get("closed_by"),
                        closed_at: r.get("closed_at"),
                        notes: r.get("notes"),
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT id, year_month, closed_by, closed_at::TEXT AS closed_at, notes FROM monthly_closures ORDER BY year_month DESC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| MonthlyClosureDto {
                        id: r.get("id"),
                        year_month: r.get("year_month"),
                        closed_by: r.get("closed_by"),
                        closed_at: r.get("closed_at"),
                        notes: r.get("notes"),
                    })
                    .collect())
            }
        }
    }

    pub async fn close_month(
        &self,
        year_month: &str,
        closed_by: &str,
        notes: Option<&str>,
    ) -> Result<MonthlyClosureDto> {
        let ym = year_month.trim();
        let id = Uuid::new_v4().to_string();
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query("INSERT INTO monthly_closures (id, year_month, closed_by, notes) VALUES (?, ?, ?, ?)")
                    .bind(&id)
                    .bind(ym)
                    .bind(closed_by)
                    .bind(notes)
                    .execute(p)
                    .await?;
                sqlx::query("UPDATE daily_timesheets SET is_locked = 1 WHERE work_date LIKE ?")
                    .bind(format!("{}-%", ym))
                    .execute(p)
                    .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query("INSERT INTO monthly_closures (id, year_month, closed_by, notes) VALUES ($1, $2, $3, $4)")
                    .bind(&id)
                    .bind(ym)
                    .bind(closed_by)
                    .bind(notes)
                    .execute(p)
                    .await?;
                sqlx::query("UPDATE daily_timesheets SET is_locked = TRUE WHERE work_date::TEXT LIKE $1")
                    .bind(format!("{}-%", ym))
                    .execute(p)
                    .await?;
            }
        }
        self.list_monthly_closures()
            .await?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| anyhow!("Không đọc lại được bản ghi chốt công"))
    }

    pub async fn reopen_month(&self, year_month: &str) -> Result<bool> {
        let ym = year_month.trim();
        let aff = match self {
            DbPool::Sqlite(p) => {
                let res = sqlx::query("DELETE FROM monthly_closures WHERE year_month = ?")
                    .bind(ym)
                    .execute(p)
                    .await?
                    .rows_affected();
                sqlx::query("UPDATE daily_timesheets SET is_locked = 0 WHERE work_date LIKE ?")
                    .bind(format!("{}-%", ym))
                    .execute(p)
                    .await?;
                res
            }
            DbPool::Postgres(p) => {
                let res = sqlx::query("DELETE FROM monthly_closures WHERE year_month = $1")
                    .bind(ym)
                    .execute(p)
                    .await?
                    .rows_affected();
                sqlx::query("UPDATE daily_timesheets SET is_locked = FALSE WHERE work_date::TEXT LIKE $1")
                    .bind(format!("{}-%", ym))
                    .execute(p)
                    .await?;
                res
            }
        };
        Ok(aff > 0)
    }

    // --- Monthly Matrix Report ---

    pub async fn query_monthly_matrix(
        &self,
        q: &MonthlyMatrixQuery,
        forced_department_id: Option<&str>,
    ) -> Result<MonthlyMatrixReportDto> {
        let default_ym = Local::now().format("%Y-%m").to_string();
        let ym = q
            .year_month
            .as_deref()
            .map(str::trim)
            .filter(|s| s.len() == 7)
            .unwrap_or(&default_ym)
            .to_string();

        let year: i32 = ym[0..4].parse().unwrap_or(Local::now().year());
        let month: u32 = ym[5..7].parse().unwrap_or(Local::now().month());
        let first_day = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
        let next_month = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap()
        };
        let days_in_month = (next_month - first_day).num_days() as u32;
        let date_from = first_day.format("%Y-%m-%d").to_string();
        let date_to = (next_month - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();

        let (employees, _) = self
            .list_employees(
                &EmployeeQuery {
                    search: q.search.clone(),
                    department_id: q.department_id.clone(),
                    status: None,
                    has_biometric: None,
                    privilege: None,
                    default_shift_id: None,
                    page: Some(1),
                    limit: Some(500),
                },
                false,
                forced_department_id,
            )
            .await?;

        let (mut timesheets, _) = self
            .query_daily_timesheets(
                &DailyTimesheetQuery {
                    date_from: Some(date_from.clone()),
                    date_to: Some(date_to.clone()),
                    department_id: q.department_id.clone(),
                    status: None,
                    search: q.search.clone(),
                    page: Some(1),
                    limit: Some(50_000),
                },
                forced_department_id,
            )
            .await?;

        if timesheets.is_empty() && !self.is_month_closed(&ym).await? {
            self.calculate_daily_timesheets(
                &CalculateTimesheetsRequest {
                    date_from: date_from.clone(),
                    date_to: date_to.clone(),
                    department_id: q.department_id.clone(),
                    employee_id: None,
                    debounce_minutes: None,
                },
                forced_department_id,
            )
            .await?;
            let (recalc_timesheets, _) = self
                .query_daily_timesheets(
                    &DailyTimesheetQuery {
                        date_from: Some(date_from),
                        date_to: Some(date_to),
                        department_id: q.department_id.clone(),
                        status: None,
                        search: q.search.clone(),
                        page: Some(1),
                        limit: Some(50_000),
                    },
                    forced_department_id,
                )
                .await?;
            timesheets = recalc_timesheets;
        }

        let mut ts_by_emp: HashMap<String, HashMap<u32, DailyTimesheetDto>> = HashMap::new();
        for ts in timesheets {
            if let Ok(d) = NaiveDate::parse_from_str(&ts.work_date, "%Y-%m-%d") {
                ts_by_emp.entry(ts.employee_id.clone()).or_default().insert(d.day(), ts);
            }
        }

        let mut rows = Vec::with_capacity(employees.len());
        for emp in employees {
            let mut days = vec![String::new(); days_in_month as usize];
            let mut total_units = 0.0f64;
            let mut total_ot_mins = 0i64;
            let mut total_late = 0i64;

            if let Some(map) = ts_by_emp.get(&emp.id) {
                for day in 1..=days_in_month {
                    if let Some(ts) = map.get(&day) {
                        days[(day - 1) as usize] = ts.symbol.clone();
                        total_units += ts.work_units;
                        total_ot_mins += ts.ot_normal_minutes + ts.ot_weekend_minutes + ts.ot_holiday_minutes;
                        total_late += ts.late_minutes;
                    }
                }
            }

            rows.push(MonthlyMatrixEmployeeRowDto {
                employee_id: emp.id,
                employee_code: emp.employee_code,
                enroll_id: emp.enroll_id,
                full_name: emp.full_name,
                mcc_name: emp.mcc_name,
                department_name: emp.department_name,
                days,
                total_work_units: (total_units * 100.0).round() / 100.0,
                total_ot_hours: ((total_ot_mins as f64 / 60.0) * 100.0).round() / 100.0,
                total_late_minutes: total_late,
            });
        }

        Ok(MonthlyMatrixReportDto {
            year_month: ym,
            days_in_month,
            rows,
        })
    }
}
