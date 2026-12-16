use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Weekday};
use shared_types::{ShiftDto, SystemSettingsDto};

#[derive(Debug, Clone)]
pub struct OvertimePolicy {
    pub min_minutes: i64,
    pub round_minutes: i64,
    pub deduct_threshold: bool,
    pub max_daily_minutes: i64,
    pub calc_mode: String,
}

impl Default for OvertimePolicy {
    fn default() -> Self {
        Self {
            min_minutes: 30,
            round_minutes: 0,
            deduct_threshold: false,
            max_daily_minutes: 0,
            calc_mode: "over_required_hours".to_string(),
        }
    }
}

impl From<&SystemSettingsDto> for OvertimePolicy {
    fn from(s: &SystemSettingsDto) -> Self {
        Self {
            min_minutes: s.ot_min_minutes.max(0),
            round_minutes: s.ot_round_minutes.max(0),
            deduct_threshold: s.ot_deduct_threshold,
            max_daily_minutes: s.ot_max_daily_minutes.max(0),
            calc_mode: s.ot_calc_mode.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ComputedDayTimesheet {
    pub work_date: String,
    pub shift_id: Option<String>,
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
}

pub fn parse_local_punch(raw: &str) -> Option<DateTime<Local>> {
    let clean = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(clean) {
        return Some(dt.with_timezone(&Local));
    }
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

/// Lọc bỏ các lần quẹt thẻ trùng lặp trong khoảng `debounce_minutes` phút.
pub fn debounce_punches(mut punches: Vec<DateTime<Local>>, debounce_minutes: i64) -> Vec<DateTime<Local>> {
    punches.sort();
    if debounce_minutes <= 0 {
        return punches;
    }
    let mut kept: Vec<DateTime<Local>> = Vec::with_capacity(punches.len());
    for p in punches {
        if let Some(prev) = kept.last() {
            if (p - *prev).num_minutes() < debounce_minutes {
                continue;
            }
        }
        kept.push(p);
    }
    kept
}

fn parse_hhmm(raw: &str, default_h: u32, default_m: u32) -> NaiveTime {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.len() >= 2 {
        if let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
            if let Some(t) = NaiveTime::from_hms_opt(h.min(23), m.min(59), 0) {
                return t;
            }
        }
    }
    NaiveTime::from_hms_opt(default_h, default_m, 0).unwrap()
}

pub fn compute_day_timesheet(
    work_date: NaiveDate,
    shift: Option<&ShiftDto>,
    punches_raw: &[DateTime<Local>],
    is_holiday: bool,
    has_approved_leave: bool,
    debounce_minutes: i64,
) -> ComputedDayTimesheet {
    compute_day_timesheet_with_policy(
        work_date,
        shift,
        punches_raw,
        is_holiday,
        has_approved_leave,
        debounce_minutes,
        &OvertimePolicy::default(),
    )
}

pub fn compute_day_timesheet_with_policy(
    work_date: NaiveDate,
    shift: Option<&ShiftDto>,
    punches_raw: &[DateTime<Local>],
    is_holiday: bool,
    has_approved_leave: bool,
    debounce_minutes: i64,
    policy: &OvertimePolicy,
) -> ComputedDayTimesheet {
    let date_str = work_date.format("%Y-%m-%d").to_string();
    let shift_id = shift.map(|s| s.id.clone());
    let punches = debounce_punches(punches_raw.to_vec(), debounce_minutes);
    let is_weekend = matches!(work_date.weekday(), Weekday::Sat | Weekday::Sun);

    if punches.is_empty() {
        if has_approved_leave {
            return ComputedDayTimesheet {
                work_date: date_str,
                shift_id,
                check_in: None,
                check_out: None,
                work_units: 1.0,
                worked_minutes: 0,
                late_minutes: 0,
                early_leave_minutes: 0,
                ot_normal_minutes: 0,
                ot_weekend_minutes: 0,
                ot_holiday_minutes: 0,
                symbol: "P".to_string(),
                status: "leave".to_string(),
            };
        }
        if is_holiday {
            return ComputedDayTimesheet {
                work_date: date_str,
                shift_id,
                check_in: None,
                check_out: None,
                work_units: 1.0,
                worked_minutes: 0,
                late_minutes: 0,
                early_leave_minutes: 0,
                ot_normal_minutes: 0,
                ot_weekend_minutes: 0,
                ot_holiday_minutes: 0,
                symbol: "L".to_string(),
                status: "ok".to_string(),
            };
        }
        return ComputedDayTimesheet {
            work_date: date_str,
            shift_id,
            check_in: None,
            check_out: None,
            work_units: 0.0,
            worked_minutes: 0,
            late_minutes: 0,
            early_leave_minutes: 0,
            ot_normal_minutes: 0,
            ot_weekend_minutes: 0,
            ot_holiday_minutes: 0,
            symbol: if work_date.weekday() == Weekday::Sun {
                "CN".to_string()
            } else {
                "V".to_string()
            },
            status: "absent".to_string(),
        };
    }

    if punches.len() == 1 {
        let first = punches[0];
        return ComputedDayTimesheet {
            work_date: date_str,
            shift_id,
            check_in: Some(first.format("%H:%M:%S").to_string()),
            check_out: None,
            work_units: 0.5,
            worked_minutes: 0,
            late_minutes: 0,
            early_leave_minutes: 0,
            ot_normal_minutes: 0,
            ot_weekend_minutes: 0,
            ot_holiday_minutes: 0,
            symbol: "1C".to_string(),
            status: "missing_out".to_string(),
        };
    }

    let first = punches[0];
    let last = *punches.last().unwrap();
    let mut span_minutes = (last - first).num_minutes().max(0);

    let (shift_type, start_t, end_t, req_mins, grace_late, grace_early, round_mins, ot_min, break_mins) =
        if let Some(sh) = shift {
            let st = parse_hhmm(&sh.start_time, 8, 0);
            let et = parse_hhmm(&sh.end_time, 17, 0);
            let brk = match (&sh.break_start, &sh.break_end) {
                (Some(bs), Some(be)) if !bs.is_empty() && !be.is_empty() => {
                    let bst = parse_hhmm(bs, 12, 0);
                    let bet = parse_hhmm(be, 13, 0);
                    let b_start = Local.from_local_datetime(&work_date.and_time(bst)).single();
                    let b_end = Local.from_local_datetime(&work_date.and_time(bet)).single();
                    if let (Some(b1), Some(b2)) = (b_start, b_end) {
                        let o1 = first.max(b1);
                        let o2 = last.min(b2);
                        (o2 - o1).num_minutes().max(0)
                    } else {
                        0
                    }
                }
                _ => if span_minutes > 300 { 60 } else { 0 },
            };
            (
                sh.shift_type.as_str(),
                st,
                et,
                (sh.required_hours * 60.0).round() as i64,
                sh.grace_late_minutes.max(0),
                sh.grace_early_minutes.max(0),
                sh.round_minutes.max(0),
                if sh.ot_min_minutes > 0 {
                    sh.ot_min_minutes
                } else {
                    policy.min_minutes.max(0)
                },
                brk,
            )
        } else {
            (
                "fixed",
                NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                480,
                15,
                15,
                0,
                policy.min_minutes.max(0),
                if span_minutes > 300 { 60 } else { 0 },
            )
        };

    span_minutes = (span_minutes - break_mins).max(0);
    if round_mins > 0 {
        span_minutes = (span_minutes / round_mins) * round_mins;
    }

    let mut late_minutes = 0i64;
    let mut early_leave_minutes = 0i64;
    if shift_type != "flexible" {
        let first_t = first.time();
        let last_t = last.time();
        let late_raw = (first_t - start_t).num_minutes();
        if late_raw > grace_late {
            late_minutes = late_raw;
        }
        if shift_type != "overnight" {
            let early_raw = (end_t - last_t).num_minutes();
            if early_raw > grace_early {
                early_leave_minutes = early_raw;
            }
        }
    }

    let raw_ot_excess = if policy.calc_mode == "after_shift_end"
        && shift_type != "flexible"
        && shift_type != "overnight"
    {
        (last.time() - end_t).num_minutes().max(0)
    } else {
        (span_minutes - req_mins).max(0)
    };
    let mut ot_total = if ot_min == 0 || raw_ot_excess >= ot_min {
        if policy.deduct_threshold && ot_min > 0 {
            (raw_ot_excess - ot_min).max(0)
        } else {
            raw_ot_excess
        }
    } else {
        0
    };
    if policy.round_minutes > 0 && ot_total > 0 {
        ot_total = (ot_total / policy.round_minutes) * policy.round_minutes;
    }
    if policy.max_daily_minutes > 0 && ot_total > policy.max_daily_minutes {
        ot_total = policy.max_daily_minutes;
    }
    let (ot_normal, ot_weekend, ot_holiday) = if is_holiday {
        (0, 0, span_minutes)
    } else if is_weekend {
        (0, span_minutes, 0)
    } else {
        (ot_total, 0, 0)
    };

    let work_units = if span_minutes >= (req_mins as f64 * 0.75) as i64 || span_minutes >= 360 {
        1.0
    } else if span_minutes >= 180 {
        0.5
    } else {
        0.0
    };

    let symbol = if is_holiday {
        "L+".to_string()
    } else if ot_total > 0 {
        "X+OT".to_string()
    } else if late_minutes > 0 || early_leave_minutes > 0 {
        "M".to_string()
    } else if work_units >= 1.0 {
        "X".to_string()
    } else if work_units >= 0.5 {
        "X/2".to_string()
    } else {
        "V".to_string()
    };

    ComputedDayTimesheet {
        work_date: date_str,
        shift_id,
        check_in: Some(first.format("%H:%M:%S").to_string()),
        check_out: Some(last.format("%H:%M:%S").to_string()),
        work_units,
        worked_minutes: span_minutes,
        late_minutes,
        early_leave_minutes,
        ot_normal_minutes: ot_normal,
        ot_weekend_minutes: ot_weekend,
        ot_holiday_minutes: ot_holiday,
        symbol,
        status: "ok".to_string(),
    }
}

pub fn engine_crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_dt(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> DateTime<Local> {
        let ndt = NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(hh, mm, 0)
            .unwrap();
        Local.from_local_datetime(&ndt).single().unwrap()
    }

    #[test]
    fn test_debounce_and_compute_day_timesheet() {
        let p1 = mk_dt(2026, 12, 9, 8, 2);
        let p1_dup = mk_dt(2026, 12, 9, 8, 4);
        let p2 = mk_dt(2026, 12, 9, 17, 45);
        let dedup = debounce_punches(vec![p2, p1_dup, p1], 5);
        assert_eq!(dedup.len(), 2);

        let ts = compute_day_timesheet(
            NaiveDate::from_ymd_opt(2026, 12, 9).unwrap(),
            None,
            &[p1, p1_dup, p2],
            false,
            false,
            5,
        );
        assert_eq!(ts.status, "ok");
        assert_eq!(ts.work_units, 1.0);
        assert_eq!(ts.late_minutes, 0);
        assert!(ts.ot_normal_minutes >= 40);
        assert_eq!(ts.symbol, "X+OT");
    }

    #[test]
    fn test_missing_out_leave_and_holiday() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let m_out = compute_day_timesheet(d, None, &[mk_dt(2026, 12, 9, 8, 0)], false, false, 5);
        assert_eq!(m_out.status, "missing_out");
        assert_eq!(m_out.work_units, 0.5);

        let leave = compute_day_timesheet(d, None, &[], false, true, 5);
        assert_eq!(leave.status, "leave");
        assert_eq!(leave.symbol, "P");

        let holiday = compute_day_timesheet(d, None, &[], true, false, 5);
        assert_eq!(holiday.symbol, "L");
        assert_eq!(holiday.work_units, 1.0);
    }

    #[test]
    fn test_overtime_policy_custom_rules() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let p_in = mk_dt(2026, 12, 9, 7, 45);
        let p_out = mk_dt(2026, 12, 9, 17, 45); // 45 mins after 17:00, span = 540 mins (60m excess)

        // 1. Threshold 30m, round 15m, deduct threshold -> after_shift_end: 45 - 30 = 15m -> 15m
        let policy_after = OvertimePolicy {
            min_minutes: 30,
            round_minutes: 15,
            deduct_threshold: true,
            max_daily_minutes: 120,
            calc_mode: "after_shift_end".to_string(),
        };
        let ts1 = compute_day_timesheet_with_policy(d, None, &[p_in, p_out], false, false, 5, &policy_after);
        assert_eq!(ts1.ot_normal_minutes, 15);
        assert_eq!(ts1.symbol, "X+OT");

        // 2. Below threshold (25m < 30m) -> 0 OT
        let p_out_short = mk_dt(2026, 12, 9, 17, 25);
        let ts2 = compute_day_timesheet_with_policy(d, None, &[p_in, p_out_short], false, false, 5, &policy_after);
        assert_eq!(ts2.ot_normal_minutes, 0);
        assert_eq!(ts2.symbol, "X");

        // 3. Max daily cap
        let p_out_long = mk_dt(2026, 12, 9, 21, 30);
        let ts3 = compute_day_timesheet_with_policy(d, None, &[p_in, p_out_long], false, false, 5, &policy_after);
        assert_eq!(ts3.ot_normal_minutes, 120);
    }
}
