use crate::{
    auth::AuthUser,
    backups::create_backup_zip_internal,
    devices::{log_device_action, run_sequential_pull_all_devices},
    sse::emit_event,
    AppState,
};
use axum::{extract::State, http::StatusCode, Json};
use chrono::{DateTime, Datelike, Local, Utc};
use shared_types::{
    ApiResponse, AutomationScheduleDto, CreateBackupRequest, LogCategory, LogLevel, Role,
    RunScheduleNowRequest, SseEventPayload,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration as StdDuration,
};
use tokio_util::sync::CancellationToken;

fn require_hr_or_admin(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if auth.role != Role::Admin && auth.role != Role::Hr {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc HR mới có quyền cấu hình lịch tự động",
                None,
            )).unwrap()),
        ));
    }
    Ok(())
}

pub async fn get_schedule_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.get_automation_schedule().await {
        Ok(s) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(s)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn update_schedule_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(mut req): Json<AutomationScheduleDto>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    req.pull_interval_minutes = req.pull_interval_minutes.clamp(1, 1440);
    req.retention_count = req.retention_count.clamp(1, 365);

    // Giữ lại dấu thời gian chạy gần nhất; reset last_scheduled_backup_date nếu đổi lịch backup
    if let Ok(cur) = state.db.get_automation_schedule().await {
        if req.last_pull_at.is_none() {
            req.last_pull_at = cur.last_pull_at;
        }
        if req.last_backup_at.is_none() {
            req.last_backup_at = cur.last_backup_at;
        }
        let schedule_changed = req.backup_enabled != cur.backup_enabled
            || req.backup_time_hhmm != cur.backup_time_hhmm
            || req.backup_frequency != cur.backup_frequency
            || req.backup_weekday != cur.backup_weekday;
        if schedule_changed {
            req.last_scheduled_backup_date = None;
        } else if req.last_scheduled_backup_date.is_none() {
            req.last_scheduled_backup_date = cur.last_scheduled_backup_date;
        }
    }

    match state
        .db
        .save_automation_schedule(&req, Some(&auth.user_id))
        .await
    {
        Ok(_) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!(
                    "[{}] Cập nhật lịch tự động: Tải công={} ({}p) | Backup .zip={} ({} {})",
                    auth.username,
                    if req.pull_enabled { "Bật" } else { "Tắt" },
                    req.pull_interval_minutes,
                    if req.backup_enabled { "Bật" } else { "Tắt" },
                    req.backup_frequency,
                    req.backup_time_hhmm
                ),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(req)).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn run_schedule_now_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<RunScheduleNowRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let state_clone = state.clone();
    let task = req.task.clone();
    let actor = auth.username.clone();
    let actor_id = auth.user_id.clone();

    tokio::spawn(async move {
        if task == "backup_zip" {
            let sched = state_clone.db.get_automation_schedule().await.unwrap_or_default();
            run_auto_backup_job(&state_clone, &sched, Some(&actor_id), &actor, false).await;
        } else {
            run_auto_pull_job(&state_clone, Some(&actor_id), &actor).await;
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
            "started": true,
            "message": if req.task == "backup_zip" {
                "Đã kích hoạt tác vụ Sao lưu .zip ngay"
            } else {
                "Đã kích hoạt tác vụ Tải dữ liệu chấm công ngay"
            }
        }))).unwrap()),
    )
}

pub async fn run_auto_pull_job(state: &Arc<AppState>, actor_id: Option<&str>, actor_label: &str) {
    run_sequential_pull_all_devices(state, actor_id, actor_label, true).await;
}

pub async fn run_auto_backup_job(
    state: &AppState,
    sched: &AutomationScheduleDto,
    actor_id: Option<&str>,
    actor_label: &str,
    mark_scheduled: bool,
) {
    log_device_action(
        state,
        actor_id,
        None,
        &format!("[{}] Bắt đầu sao lưu tự động (.zip)...", actor_label),
    )
    .await;

    let req = CreateBackupRequest {
        device_id: None,
        include_attlog: sched.backup_include_attlog,
        include_user_finger: sched.backup_include_user_finger,
        include_db: sched.backup_include_db,
    };
    match create_backup_zip_internal(state, &req, actor_id, None, sched.retention_count).await {
        Ok(rec) => {
            if let Ok(mut cur) = state.db.get_automation_schedule().await {
                cur.last_backup_at = Some(Utc::now().to_rfc3339());
                if mark_scheduled {
                    cur.last_scheduled_backup_date = Some(Local::now().format("%Y-%m-%d").to_string());
                }
                let _ = state.db.save_automation_schedule(&cur, actor_id).await;
            }
            log_device_action(
                state,
                actor_id,
                None,
                &format!(
                    "[{}] Hoàn tất sao lưu tự động '{}' ({} bytes)",
                    actor_label, rec.file_name, rec.file_size_bytes
                ),
            )
            .await;
            if let Ok(notif) = state
                .db
                .create_notification(
                    "Sao lưu tự động hoàn tất",
                    &format!("Đã tạo file {}", rec.file_name),
                    LogLevel::Info,
                    "backup",
                )
                .await
            {
                emit_event(state, SseEventPayload::NotificationNew(notif));
            }
        }
        Err(e) => {
            let err_msg = format!("[{}] Lỗi sao lưu tự động: {}", actor_label, e);
            let _ = state
                .db
                .insert_system_log(
                    LogCategory::System,
                    LogLevel::Error,
                    actor_id,
                    None,
                    None,
                    &err_msg,
                    None,
                )
                .await;
            emit_event(
                state,
                SseEventPayload::ErrorLog {
                    time: Local::now().format("%H:%M:%S").to_string(),
                    category: LogCategory::System,
                    message: err_msg,
                },
            );
        }
    }
}

struct FlagReset(Arc<AtomicBool>);
impl Drop for FlagReset {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

pub fn spawn_schedulers(state: Arc<AppState>, cancel: CancellationToken) {
    let pull_running = Arc::new(AtomicBool::new(false));
    let backup_running = Arc::new(AtomicBool::new(false));

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(StdDuration::from_secs(15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = interval.tick() => {
                    let Ok(sched) = state.db.get_automation_schedule().await else {
                        continue;
                    };

                    if sched.pull_enabled && !pull_running.load(Ordering::Relaxed) {
                        let due = match sched.last_pull_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()) {
                            Some(last) => {
                                (Utc::now() - last.with_timezone(&Utc)).num_minutes()
                                    >= sched.pull_interval_minutes.max(1) as i64
                            }
                            None => true,
                        };
                        if due {
                            let st = state.clone();
                            let flag = pull_running.clone();
                            flag.store(true, Ordering::Relaxed);
                            tokio::spawn(async move {
                                let _reset = FlagReset(flag);
                                run_auto_pull_job(&st, None, "AutoSync").await;
                            });
                        }
                    }

                    if sched.backup_enabled && !backup_running.load(Ordering::Relaxed) {
                        let now_local = Local::now();
                        let now_hhmm = now_local.format("%H:%M").to_string();
                        let today = now_local.format("%Y-%m-%d").to_string();
                        let weekday_idx = now_local.weekday().num_days_from_monday() as u8;

                        let day_matches = sched.backup_frequency != "weekly" || weekday_idx == sched.backup_weekday;
                        let already_ran_today = sched.last_scheduled_backup_date.as_deref() == Some(today.as_str());

                        if day_matches && !already_ran_today && now_hhmm >= sched.backup_time_hhmm {
                            let st = state.clone();
                            let sc = sched.clone();
                            let flag = backup_running.clone();
                            flag.store(true, Ordering::Relaxed);
                            tokio::spawn(async move {
                                let _reset = FlagReset(flag);
                                run_auto_backup_job(&st, &sc, None, "AutoBackup", true).await;
                            });
                        }
                    }
                }
            }
        }
    });
}
