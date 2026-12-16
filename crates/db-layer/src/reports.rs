use crate::DbPool;
use anyhow::Result;
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use shared_types::{
    AttendanceReportQuery, AttendanceReportSummaryDto, DailyPunchStatDto, DailyTimesheetDto,
    DailyTimesheetQuery, DashboardDeviceStatDto, DashboardSummaryDto, DepartmentStatDto,
    EmployeeAttendanceReportRowDto, EmployeeQuery, RawAttendanceQuery,
};
use sqlx::Row;
use std::collections::{BTreeMap, HashMap, HashSet};

fn parse_punch_local(raw: &str) -> Option<DateTime<Local>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw.trim()) {
        return Some(dt.with_timezone(&Local));
    }
    let clean = raw.trim();
    if let Ok(ndt) = NaiveDateTime::parse_from_str(clean, "%Y-%m-%d %H:%M:%S") {
        return Local.from_local_datetime(&ndt).single();
    }
    if clean.len() >= 19 {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(&clean[..19], "%Y-%m-%dT%H:%M:%S")
            .or_else(|_| NaiveDateTime::parse_from_str(&clean[..19], "%Y-%m-%d %H:%M:%S"))
        {
            return Local.from_local_datetime(&ndt).single();
        }
    }
    None
}

impl DbPool {
    pub async fn get_dashboard_summary(
        &self,
        forced_department_id: Option<&str>,
    ) -> Result<DashboardSummaryDto> {
        let today = Local::now().date_naive();
        let start_7d = today - Duration::days(6);
        let query_since = (start_7d - Duration::days(1)).format("%Y-%m-%d").to_string();

        let (
            total_employees,
            total_departments,
            devices_total,
            devices_online,
            total_raw_logs,
            total_backups,
            dept_emp_rows,
            recent_punches_raw,
        ): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            Vec<(String, i64)>,
            Vec<(i64, String, String)>,
        ) = match self {
            DbPool::Sqlite(p) => {
                let total_employees: i64 = if let Some(dept) = forced_department_id {
                    sqlx::query_scalar(
                        "SELECT COUNT(*) FROM employees WHERE deleted_at IS NULL AND department_id = ?",
                    )
                    .bind(dept)
                    .fetch_one(p)
                    .await?
                } else {
                    sqlx::query_scalar("SELECT COUNT(*) FROM employees WHERE deleted_at IS NULL")
                        .fetch_one(p)
                        .await?
                };
                let total_departments: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM departments")
                    .fetch_one(p)
                    .await?;
                let dev_row = sqlx::query(
                    "SELECT COUNT(*) AS total, COALESCE(SUM(CASE WHEN status = 'online' THEN 1 ELSE 0 END), 0) AS online_cnt FROM devices",
                )
                .fetch_one(p)
                .await?;
                let devices_total: i64 = dev_row.get("total");
                let devices_online: i64 = dev_row.get("online_cnt");
                let total_raw_logs: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM raw_attendance_logs")
                        .fetch_one(p)
                        .await?;
                let total_backups: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backups")
                    .fetch_one(p)
                    .await?;

                let dept_rows = sqlx::query(
                    "SELECT COALESCE(d.name, 'Chưa phân phòng') AS dept_name, COUNT(e.id) AS cnt
                     FROM employees e
                     LEFT JOIN departments d ON d.id = e.department_id
                     WHERE e.deleted_at IS NULL AND (? IS NULL OR e.department_id = ?)
                     GROUP BY COALESCE(d.name, 'Chưa phân phòng')
                     ORDER BY cnt DESC",
                )
                .bind(forced_department_id)
                .bind(forced_department_id)
                .fetch_all(p)
                .await?;
                let dept_emp_rows = dept_rows
                    .into_iter()
                    .map(|r| (r.get::<String, _>("dept_name"), r.get::<i64, _>("cnt")))
                    .collect();

                let punch_rows = sqlx::query(
                    "SELECT r.enroll_id, r.punch_time, COALESCE(d.name, 'Chưa phân phòng') AS dept_name
                     FROM raw_attendance_logs r
                     LEFT JOIN employees e ON e.enroll_id = r.enroll_id AND e.deleted_at IS NULL
                     LEFT JOIN departments d ON d.id = e.department_id
                     WHERE r.punch_time >= ? AND (? IS NULL OR e.department_id = ?)",
                )
                .bind(&query_since)
                .bind(forced_department_id)
                .bind(forced_department_id)
                .fetch_all(p)
                .await?;
                let recent_punches_raw = punch_rows
                    .into_iter()
                    .map(|r| {
                        (
                            r.get::<i64, _>("enroll_id"),
                            r.get::<String, _>("punch_time"),
                            r.get::<String, _>("dept_name"),
                        )
                    })
                    .collect();

                (
                    total_employees,
                    total_departments,
                    devices_total,
                    devices_online,
                    total_raw_logs,
                    total_backups,
                    dept_emp_rows,
                    recent_punches_raw,
                )
            }
            DbPool::Postgres(p) => {
                let total_employees: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM employees WHERE deleted_at IS NULL AND ($1::TEXT IS NULL OR department_id = $1)",
                )
                .bind(forced_department_id)
                .fetch_one(p)
                .await?;
                let total_departments: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM departments")
                    .fetch_one(p)
                    .await?;
                let dev_row = sqlx::query(
                    "SELECT COUNT(*) AS total, COALESCE(SUM(CASE WHEN status = 'online' THEN 1 ELSE 0 END), 0)::BIGINT AS online_cnt FROM devices",
                )
                .fetch_one(p)
                .await?;
                let devices_total: i64 = dev_row.get("total");
                let devices_online: i64 = dev_row.get("online_cnt");
                let total_raw_logs: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM raw_attendance_logs")
                        .fetch_one(p)
                        .await?;
                let total_backups: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backups")
                    .fetch_one(p)
                    .await?;

                let dept_rows = sqlx::query(
                    "SELECT COALESCE(d.name, 'Chưa phân phòng') AS dept_name, COUNT(e.id)::BIGINT AS cnt
                     FROM employees e
                     LEFT JOIN departments d ON d.id = e.department_id
                     WHERE e.deleted_at IS NULL AND ($1::TEXT IS NULL OR e.department_id = $1)
                     GROUP BY COALESCE(d.name, 'Chưa phân phòng')
                     ORDER BY cnt DESC",
                )
                .bind(forced_department_id)
                .fetch_all(p)
                .await?;
                let dept_emp_rows = dept_rows
                    .into_iter()
                    .map(|r| (r.get::<String, _>("dept_name"), r.get::<i64, _>("cnt")))
                    .collect();

                let since_date = NaiveDate::parse_from_str(&query_since, "%Y-%m-%d").ok();
                let punch_rows = sqlx::query(
                    "SELECT r.enroll_id::BIGINT AS enroll_id, r.punch_time::TEXT AS punch_time,
                            COALESCE(d.name, 'Chưa phân phòng') AS dept_name
                     FROM raw_attendance_logs r
                     LEFT JOIN employees e ON e.enroll_id = r.enroll_id AND e.deleted_at IS NULL
                     LEFT JOIN departments d ON d.id = e.department_id
                     WHERE ($1::DATE IS NULL OR r.punch_time::DATE >= $1) AND ($2::TEXT IS NULL OR e.department_id = $2)",
                )
                .bind(since_date)
                .bind(forced_department_id)
                .fetch_all(p)
                .await?;
                let recent_punches_raw = punch_rows
                    .into_iter()
                    .map(|r| {
                        (
                            r.get::<i64, _>("enroll_id"),
                            r.get::<String, _>("punch_time"),
                            r.get::<String, _>("dept_name"),
                        )
                    })
                    .collect();

                (
                    total_employees,
                    total_departments,
                    devices_total,
                    devices_online,
                    total_raw_logs,
                    total_backups,
                    dept_emp_rows,
                    recent_punches_raw,
                )
            }
        };

        let mut trend_map: BTreeMap<NaiveDate, (i64, HashSet<i64>)> = BTreeMap::new();
        for offset in 0..7 {
            trend_map.insert(start_7d + Duration::days(offset), (0, HashSet::new()));
        }
        let mut today_punches = 0i64;
        let mut today_emps: HashSet<i64> = HashSet::new();
        let mut dept_punched_today: HashMap<String, HashSet<i64>> = HashMap::new();

        for (enroll_id, punch_raw, dept_name) in recent_punches_raw {
            if let Some(dt) = parse_punch_local(&punch_raw) {
                let d = dt.date_naive();
                if let Some(entry) = trend_map.get_mut(&d) {
                    entry.0 += 1;
                    entry.1.insert(enroll_id);
                }
                if d == today {
                    today_punches += 1;
                    today_emps.insert(enroll_id);
                    dept_punched_today
                        .entry(dept_name)
                        .or_default()
                        .insert(enroll_id);
                }
            }
        }

        let daily_punch_trend = trend_map
            .into_iter()
            .map(|(d, (cnt, uniq))| DailyPunchStatDto {
                date: d.format("%Y-%m-%d").to_string(),
                punch_count: cnt,
                unique_employees: uniq.len() as i64,
            })
            .collect();

        let department_stats = dept_emp_rows
            .into_iter()
            .map(|(dept_name, emp_cnt)| {
                let punched = dept_punched_today
                    .get(&dept_name)
                    .map(|s| s.len() as i64)
                    .unwrap_or(0);
                DepartmentStatDto {
                    department_name: dept_name,
                    employee_count: emp_cnt,
                    punched_today: punched,
                }
            })
            .collect();

        let (recent_punches, _) = self
            .query_raw_attendance(
                &RawAttendanceQuery {
                    date_from: None,
                    date_to: None,
                    device_id: None,
                    department_id: None,
                    verify_mode: None,
                    in_out_state: None,
                    unassigned_only: None,
                    search: None,
                    page: Some(1),
                    limit: Some(10),
                },
                forced_department_id,
            )
            .await?;

        let today_str = today.format("%Y-%m-%d").to_string();
        let (late_today, pending_leaves, unassigned_shift_employees): (i64, i64, i64) = match self {
            DbPool::Sqlite(p) => {
                let late_cnt: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM daily_timesheets t
                     JOIN employees e ON e.id = t.employee_id
                     WHERE t.work_date = ? AND t.late_minutes > 0 AND (? IS NULL OR e.department_id = ?)",
                )
                .bind(&today_str)
                .bind(forced_department_id)
                .bind(forced_department_id)
                .fetch_one(p)
                .await
                .unwrap_or(0);
                let leave_cnt: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM leave_requests lv
                     JOIN employees e ON e.id = lv.employee_id
                     WHERE lv.status = 'pending' AND (? IS NULL OR e.department_id = ?)",
                )
                .bind(forced_department_id)
                .bind(forced_department_id)
                .fetch_one(p)
                .await
                .unwrap_or(0);
                let unshift_cnt: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM employees
                     WHERE deleted_at IS NULL AND status = 'active' AND (default_shift_id IS NULL OR default_shift_id = '')
                       AND (? IS NULL OR department_id = ?)",
                )
                .bind(forced_department_id)
                .bind(forced_department_id)
                .fetch_one(p)
                .await
                .unwrap_or(0);
                (late_cnt, leave_cnt, unshift_cnt)
            }
            DbPool::Postgres(p) => {
                let late_cnt: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM daily_timesheets t
                     JOIN employees e ON e.id = t.employee_id
                     WHERE t.work_date = $1 AND t.late_minutes > 0 AND ($2::TEXT IS NULL OR e.department_id = $2)",
                )
                .bind(today)
                .bind(forced_department_id)
                .fetch_one(p)
                .await
                .unwrap_or(0);
                let leave_cnt: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM leave_requests lv
                     JOIN employees e ON e.id = lv.employee_id
                     WHERE lv.status = 'pending' AND ($1::TEXT IS NULL OR e.department_id = $1)",
                )
                .bind(forced_department_id)
                .fetch_one(p)
                .await
                .unwrap_or(0);
                let unshift_cnt: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM employees
                     WHERE deleted_at IS NULL AND status = 'active' AND (default_shift_id IS NULL OR default_shift_id = '')
                       AND ($1::TEXT IS NULL OR department_id = $1)",
                )
                .bind(forced_department_id)
                .fetch_one(p)
                .await
                .unwrap_or(0);
                (late_cnt, leave_cnt, unshift_cnt)
            }
        };

        let devices: Vec<DashboardDeviceStatDto> = self
            .list_devices()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|d| DashboardDeviceStatDto {
                id: d.id,
                name: d.name,
                ip_address: d.ip_address,
                status: d.status,
                last_sync_at: d.last_sync_at,
            })
            .collect();

        Ok(DashboardSummaryDto {
            total_employees,
            total_departments,
            devices_total,
            devices_online,
            devices_offline: (devices_total - devices_online).max(0),
            punches_today: today_punches,
            employees_punched_today: today_emps.len() as i64,
            total_raw_logs,
            total_backups,
            late_today,
            pending_leaves,
            unassigned_shift_employees,
            devices,
            daily_punch_trend,
            department_stats,
            recent_punches,
        })
    }

    pub async fn query_attendance_report(
        &self,
        q: &AttendanceReportQuery,
        forced_department_id: Option<&str>,
    ) -> Result<AttendanceReportSummaryDto> {
        let today = Local::now().date_naive();
        let default_from = today.format("%Y-%m-01").to_string();
        let default_to = today.format("%Y-%m-%d").to_string();

        let date_from_str = q
            .date_from
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_from)
            .to_string();
        let date_to_str = q
            .date_to
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_to)
            .to_string();

        let from_date = NaiveDate::parse_from_str(&date_from_str, "%Y-%m-%d")
            .unwrap_or_else(|_| today - Duration::days(30));
        let to_date = NaiveDate::parse_from_str(&date_to_str, "%Y-%m-%d").unwrap_or(today);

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

        let wide_from = (from_date - Duration::days(1)).format("%Y-%m-%d").to_string();
        let wide_to = (to_date + Duration::days(1)).format("%Y-%m-%d").to_string();
        let dev_filter = q.device_id.as_deref().filter(|s| !s.is_empty());

        let raw_punches: Vec<(i64, String)> = match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT enroll_id, punch_time
                     FROM raw_attendance_logs
                     WHERE punch_time >= ? AND punch_time <= ? AND (? IS NULL OR device_id = ?)",
                )
                .bind(&wide_from)
                .bind(format!("{}T23:59:59Z", wide_to))
                .bind(dev_filter)
                .bind(dev_filter)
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
                     WHERE ($1::DATE IS NULL OR punch_time::DATE >= $1)
                       AND ($2::DATE IS NULL OR punch_time::DATE <= $2)
                       AND ($3::TEXT IS NULL OR device_id = $3)",
                )
                .bind(df)
                .bind(dt)
                .bind(dev_filter)
                .fetch_all(p)
                .await?;
                rows.into_iter()
                    .map(|r| (r.get::<i64, _>("enroll_id"), r.get::<String, _>("punch_time")))
                    .collect()
            }
        };

        let mut punches_by_emp: HashMap<i64, BTreeMap<NaiveDate, Vec<NaiveTime>>> = HashMap::new();
        for (enroll_id, raw_time) in raw_punches {
            if let Some(dt) = parse_punch_local(&raw_time) {
                let d = dt.date_naive();
                if d >= from_date && d <= to_date {
                    punches_by_emp
                        .entry(enroll_id)
                        .or_default()
                        .entry(d)
                        .or_default()
                        .push(dt.time());
                }
            }
        }

        let late_cutoff = NaiveTime::from_hms_opt(8, 15, 0).unwrap();
        let early_cutoff = NaiveTime::from_hms_opt(17, 15, 0).unwrap();

        let settings = self.get_settings().await.ok().flatten().unwrap_or_default();
        let (timesheets, _) = self
            .query_daily_timesheets(
                &DailyTimesheetQuery {
                    date_from: Some(date_from_str.clone()),
                    date_to: Some(date_to_str.clone()),
                    department_id: q.department_id.clone(),
                    status: None,
                    search: q.search.clone(),
                    page: Some(1),
                    limit: Some(50_000),
                },
                forced_department_id,
            )
            .await
            .unwrap_or_default();
        let mut ts_by_emp: HashMap<String, Vec<DailyTimesheetDto>> = HashMap::new();
        for ts in timesheets {
            ts_by_emp.entry(ts.employee_id.clone()).or_default().push(ts);
        }

        let mut total_worked_days = 0i64;
        let mut total_punches = 0i64;
        let mut total_late_days = 0i64;
        let mut total_estimated_hours = 0.0f64;

        let mut rows = Vec::with_capacity(employees.len());
        for emp in employees {
            let days_map = punches_by_emp.get(&emp.enroll_id);
            let mut worked_days = 0i64;
            let mut emp_punches = 0i64;
            let mut late_days = 0i64;
            let mut early_leave_days = 0i64;
            let mut est_hours = 0.0f64;
            let mut missing_out_days = 0i64;
            let mut first_date: Option<String> = None;
            let mut last_date: Option<String> = None;

            if let Some(map) = days_map {
                worked_days = map.len() as i64;
                first_date = map.keys().next().map(|d| d.format("%Y-%m-%d").to_string());
                last_date = map.keys().next_back().map(|d| d.format("%Y-%m-%d").to_string());

                for times in map.values() {
                    emp_punches += times.len() as i64;
                    if let (Some(&first_t), Some(&last_t)) = (times.iter().min(), times.iter().max()) {
                        if first_t > late_cutoff {
                            late_days += 1;
                        }
                        if times.len() >= 2 {
                            if last_t < early_cutoff {
                                early_leave_days += 1;
                            }
                            let mins = (last_t - first_t).num_minutes().max(0) as f64;
                            let hrs = mins / 60.0;
                            est_hours += if hrs > 5.0 { (hrs - 1.0).max(0.0) } else { hrs };
                        } else {
                            missing_out_days += 1;
                            est_hours += 4.0;
                        }
                    }
                }
            }

            let mut work_units = worked_days as f64;
            let mut ot_normal_hours = 0.0f64;
            let mut ot_weekend_hours = 0.0f64;
            let mut ot_holiday_hours = 0.0f64;
            let mut absent_days = 0i64;
            let mut leave_days = 0i64;

            if let Some(ts_list) = ts_by_emp.get(&emp.id) {
                if !ts_list.is_empty() {
                    work_units = ts_list.iter().map(|t| t.work_units).sum();
                    ot_normal_hours = ts_list.iter().map(|t| t.ot_normal_minutes as f64 / 60.0).sum();
                    ot_weekend_hours = ts_list.iter().map(|t| t.ot_weekend_minutes as f64 / 60.0).sum();
                    ot_holiday_hours = ts_list.iter().map(|t| t.ot_holiday_minutes as f64 / 60.0).sum();
                    absent_days = ts_list.iter().filter(|t| t.status == "absent").count() as i64;
                    leave_days = ts_list.iter().filter(|t| t.status == "leave").count() as i64;
                    missing_out_days = ts_list
                        .iter()
                        .filter(|t| t.status == "missing_out" || (t.check_in.is_some() && t.check_out.is_none()))
                        .count() as i64;
                    late_days = ts_list.iter().filter(|t| t.late_minutes > 0).count() as i64;
                    early_leave_days = ts_list.iter().filter(|t| t.early_leave_minutes > 0).count() as i64;
                    if worked_days == 0 {
                        worked_days = ts_list.iter().filter(|t| t.work_units > 0.0).count() as i64;
                    }
                    let ts_hours: f64 = ts_list.iter().map(|t| t.worked_minutes as f64 / 60.0).sum();
                    if ts_hours > 0.0 {
                        est_hours = ts_hours;
                    }
                }
            }

            let ot_weighted_hours = ot_normal_hours * settings.ot_rate_normal
                + ot_weekend_hours * settings.ot_rate_weekend
                + ot_holiday_hours * settings.ot_rate_holiday;

            let round2 = |v: f64| (v * 100.0).round() / 100.0;
            let est_hours_round = round2(est_hours);
            total_worked_days += worked_days;
            total_punches += emp_punches;
            total_late_days += late_days;
            total_estimated_hours += est_hours_round;

            rows.push(EmployeeAttendanceReportRowDto {
                employee_id: emp.id,
                employee_code: emp.employee_code,
                enroll_id: emp.enroll_id,
                full_name: emp.full_name,
                mcc_name: emp.mcc_name,
                department_name: emp.department_name,
                worked_days,
                total_punches: emp_punches,
                late_days,
                early_leave_days,
                estimated_hours: est_hours_round,
                first_punch_date: first_date,
                last_punch_date: last_date,
                work_units: round2(work_units),
                ot_normal_hours: round2(ot_normal_hours),
                ot_weekend_hours: round2(ot_weekend_hours),
                ot_holiday_hours: round2(ot_holiday_hours),
                ot_weighted_hours: round2(ot_weighted_hours),
                absent_days,
                leave_days,
                missing_out_days,
            });
        }

        Ok(AttendanceReportSummaryDto {
            date_from: date_from_str,
            date_to: date_to_str,
            total_employees: rows.len() as i64,
            total_worked_days,
            total_punches,
            total_late_days,
            total_estimated_hours: (total_estimated_hours * 100.0).round() / 100.0,
            rows,
        })
    }
}
