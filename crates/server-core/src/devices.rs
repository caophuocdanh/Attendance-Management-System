use crate::{auth::AuthUser, sse::emit_event, AppState};
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Duration, Local, NaiveDateTime, TimeZone, Utc};
use device_drivers::{resolve_driver, PullProgress};
use shared_types::{
    content_disposition_attachment, format_device_backup_basename, ApiResponse, CreateDeviceRequest,
    JobStartResponse, LogCategory, LogLevel, NetworkSubnetDto, Role, ScanDevicesRequest,
    ScannedDeviceDto, SseEventPayload, SyncTimeRequest, UpdateDeviceRequest,
};
use std::{collections::HashMap, net::IpAddr, sync::Arc, time::Duration as StdDuration};
use tokio::sync::{mpsc, Mutex, Semaphore};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct JobManager {
    tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
    pull_all_lock: Arc<Mutex<()>>,
}

impl JobManager {
    pub fn pull_all_lock(&self) -> &Arc<Mutex<()>> {
        &self.pull_all_lock
    }

    pub async fn register(&self, job_id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        self.tokens.lock().await.insert(job_id.to_string(), token.clone());
        token
    }

    pub async fn cancel(&self, job_id: &str) -> bool {
        if let Some(token) = self.tokens.lock().await.get(job_id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    pub async fn remove(&self, job_id: &str) {
        self.tokens.lock().await.remove(job_id);
    }
}

fn require_hr_or_admin(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if auth.role != Role::Admin && auth.role != Role::Hr {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc HR mới có quyền thao tác thiết bị chấm công",
                None,
            )).unwrap()),
        ));
    }
    Ok(())
}

pub async fn list_devices_handler(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.db.list_devices().await {
        Ok(items) => (
            StatusCode::OK,
            Json(serde_json::to_value(ApiResponse::ok(items)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn create_device_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateDeviceRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if req.name.trim().is_empty() || req.ip_address.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "VALIDATION_ERROR",
                "Tên máy và Địa chỉ IP không được để trống",
                None,
            )).unwrap()),
        );
    }
    match state.db.create_device(&req).await {
        Ok(dev) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Thêm MCC '{}' ({}:{})", auth.username, dev.name, dev.ip_address, dev.port),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(serde_json::to_value(ApiResponse::ok(dev)).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("CREATE_DEVICE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn update_device_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateDeviceRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.update_device(&id, &req).await {
        Ok(Some(dev)) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Cập nhật cấu hình MCC '{}'", auth.username, dev.name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(dev)).unwrap()),
            )
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy máy chấm công", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("UPDATE_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn delete_device_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let existing_name = state
        .db
        .get_device(&id)
        .await
        .ok()
        .flatten()
        .map(|d| d.name)
        .unwrap_or_else(|| id.clone());
    match state.db.delete_device(&id).await {
        Ok(true) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                None,
                &format!("[{}] Xóa MCC '{}' khỏi danh sách", auth.username, existing_name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": true }))).unwrap()),
            )
        }
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy máy chấm công", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub(crate) async fn emit_notification(
    state: &AppState,
    title: &str,
    message: &str,
    level: LogLevel,
    category: &str,
) {
    if let Ok(notif) = state
        .db
        .create_notification(title, message, level, category)
        .await
    {
        emit_event(state, SseEventPayload::NotificationNew(notif));
    }
}

pub(crate) async fn log_device_action(
    state: &AppState,
    actor_user_id: Option<&str>,
    device_id: Option<&str>,
    msg: &str,
) {
    let _ = state
        .db
        .insert_system_log(
            LogCategory::Attendance,
            LogLevel::Info,
            actor_user_id,
            None,
            device_id,
            msg,
            None,
        )
        .await;
    emit_event(
        state,
        SseEventPayload::ErrorLog {
            time: Local::now().format("%H:%M:%S").to_string(),
            category: LogCategory::Attendance,
            message: msg.to_string(),
        },
    );
}

pub(crate) async fn log_device_error(state: &AppState, device_id: &str, device_name: &str, msg: &str) {
    let _ = state.db.update_device_status(device_id, "offline", Some(msg), false).await;
    let _ = state
        .db
        .insert_system_log(
            LogCategory::DeviceError,
            LogLevel::Error,
            None,
            None,
            Some(device_id),
            msg,
            None,
        )
        .await;
    emit_event(
        state,
        SseEventPayload::ErrorLog {
            time: Local::now().format("%H:%M:%S").to_string(),
            category: LogCategory::DeviceError,
            message: msg.to_string(),
        },
    );
    emit_event(
        state,
        SseEventPayload::DeviceStatus {
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
            status: "offline".to_string(),
            last_error: Some(msg.to_string()),
        },
    );
}

pub async fn test_device_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy máy chấm công", None)).unwrap()),
        );
    };

    let driver = resolve_driver(&dev);
    match driver.test_connection(&dev).await {
        Ok(res) => {
            if res.serial_number.is_some() || res.mac_address.is_some() {
                let _ = state
                    .db
                    .update_device(
                        &dev.id,
                        &UpdateDeviceRequest {
                            name: None,
                            serial_number: res.serial_number.clone(),
                            ip_address: None,
                            port: None,
                            mac_address: res.mac_address.clone(),
                            driver_type: None,
                            comm_password: None,
                            location_area: None,
                            time_offset_minutes: None,
                            is_active: None,
                        },
                    )
                    .await;
            }
            let _ = state.db.update_device_status(&dev.id, "online", None, false).await;
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Kiểm tra kết nối MCC '{}': Thành công", auth.username, dev.name),
            )
            .await;
            emit_event(
                &state,
                SseEventPayload::DeviceStatus {
                    device_id: dev.id.clone(),
                    device_name: dev.name.clone(),
                    status: "online".to_string(),
                    last_error: None,
                },
            );
            (StatusCode::OK, Json(serde_json::to_value(ApiResponse::ok(res)).unwrap()))
        }
        Err(e) => {
            let err_msg = e.to_string();
            log_device_error(&state, &dev.id, &dev.name, &err_msg).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("DEVICE_CONNECTION_FAILED", err_msg, None)).unwrap()),
            )
        }
    }
}

pub async fn get_device_info_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy máy chấm công", None)).unwrap()),
        );
    };

    let driver = resolve_driver(&dev);
    match driver.get_device_info(&dev).await {
        Ok(info) => {
            if info.serial_number.is_some() || info.mac_address.is_some() {
                let _ = state
                    .db
                    .update_device(
                        &dev.id,
                        &UpdateDeviceRequest {
                            name: None,
                            serial_number: info.serial_number.clone(),
                            ip_address: None,
                            port: None,
                            mac_address: info.mac_address.clone(),
                            driver_type: None,
                            comm_password: None,
                            location_area: None,
                            time_offset_minutes: None,
                            is_active: None,
                        },
                    )
                    .await;
            }
            let _ = state.db.update_device_status(&dev.id, "online", None, false).await;
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Xem thông tin phần cứng MCC '{}'", auth.username, dev.name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(info)).unwrap()),
            )
        }
        Err(e) => {
            let err_msg = e.to_string();
            log_device_error(&state, &dev.id, &dev.name, &err_msg).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("DEVICE_INFO_FAILED", err_msg, None)).unwrap()),
            )
        }
    }
}

pub async fn sync_device_time_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<SyncTimeRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy máy chấm công", None)).unwrap()),
        );
    };

    let offset = req.offset_minutes.unwrap_or(dev.time_offset_minutes);
    let base_time = req
        .custom_datetime
        .as_deref()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc)))
        .unwrap_or_else(Utc::now);
    let target_time = base_time + Duration::minutes(offset);
    let driver = resolve_driver(&dev);

    match driver.sync_time(&dev, target_time).await {
        Ok(msg) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Đồng bộ thời gian MCC '{}' (bù {} phút)", auth.username, dev.name, offset),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
                    "message": msg,
                    "offset_minutes": offset,
                    "synced_utc": target_time.to_rfc3339()
                }))).unwrap()),
            )
        }
        Err(e) => {
            let err_msg = e.to_string();
            log_device_error(&state, &dev.id, &dev.name, &err_msg).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("SYNC_TIME_FAILED", err_msg, None)).unwrap()),
            )
        }
    }
}

pub async fn test_all_devices_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(devices) = state.db.list_devices().await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", "Không tải được danh sách MCC", None)).unwrap()),
        );
    };

    let mut online_count = 0u64;
    let mut offline_count = 0u64;
    let mut results = Vec::with_capacity(devices.len());

    let tasks = devices.into_iter().map(|dev| {
        let st = state.clone();
        async move {
            let driver = resolve_driver(&dev);
            match driver.test_connection(&dev).await {
                Ok(res) => {
                    let _ = st.db.update_device_status(&dev.id, "online", None, false).await;
                    emit_event(
                        &st,
                        SseEventPayload::DeviceStatus {
                            device_id: dev.id.clone(),
                            device_name: dev.name.clone(),
                            status: "online".to_string(),
                            last_error: None,
                        },
                    );
                    (true, serde_json::json!({ "device_id": dev.id, "name": dev.name, "online": true, "message": res.message }))
                }
                Err(e) => {
                    let msg = e.to_string();
                    log_device_error(&st, &dev.id, &dev.name, &msg).await;
                    (false, serde_json::json!({ "device_id": dev.id, "name": dev.name, "online": false, "message": msg }))
                }
            }
        }
    });

    let joined = futures_util::future::join_all(tasks).await;
    for (ok, item) in joined {
        if ok {
            online_count += 1;
        } else {
            offline_count += 1;
        }
        results.push(item);
    }

    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
            "total": online_count + offline_count,
            "online": online_count,
            "offline": offline_count,
            "results": results
        }))).unwrap()),
    )
}

pub async fn list_network_subnets_handler(_auth: AuthUser) -> (StatusCode, Json<serde_json::Value>) {
    let mut subnets = Vec::new();
    if let Ok(ifaces) = local_ip_address::list_afinet_netifas() {
        for (name, ip) in ifaces {
            if let IpAddr::V4(v4) = ip {
                if v4.is_loopback() || v4.is_link_local() {
                    continue;
                }
                let octets = v4.octets();
                let prefix = format!("{}.{}.{}", octets[0], octets[1], octets[2]);
                subnets.push(NetworkSubnetDto {
                    interface_name: name,
                    local_ip: v4.to_string(),
                    subnet_prefix: prefix,
                });
            }
        }
    }
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(subnets)).unwrap()),
    )
}

pub async fn scan_devices_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<ScanDevicesRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }

    let prefix = req.subnet_prefix.trim().trim_end_matches('.');
    let parts: Vec<&str> = prefix.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.parse::<u8>().is_err()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "INVALID_SUBNET",
                "Dải mạng không hợp lệ (VD đúng: 192.168.1)",
                None,
            )).unwrap()),
        );
    }

    let start = req.start_host.unwrap_or(1).max(1);
    let end = req.end_host.unwrap_or(254).max(start);
    let port = req.port.unwrap_or(4370);
    let driver_type = req.driver_type.unwrap_or_else(|| "zkteco_tcp".to_string());

    let existing_ips: std::collections::HashSet<String> = state
        .db
        .list_devices()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.ip_address)
        .collect();

    let sem = Arc::new(Semaphore::new(64));
    let mut handles = Vec::new();
    for host in start..=end {
        let ip = format!("{}.{}", prefix, host);
        let permit = sem.clone();
        let drv = driver_type.clone();
        let already = existing_ips.contains(&ip);
        handles.push(tokio::spawn(async move {
            let _p = permit.acquire().await.ok()?;
            let addr = format!("{}:{}", ip, port);
            match tokio::time::timeout(
                StdDuration::from_millis(350),
                tokio::net::TcpStream::connect(&addr),
            )
            .await
            {
                Ok(Ok(_)) => Some(ScannedDeviceDto {
                    ip_address: ip,
                    port,
                    driver_type: drv,
                    already_added: already,
                }),
                _ => None,
            }
        }));
    }

    let mut found = Vec::new();
    for h in handles {
        if let Ok(Some(item)) = h.await {
            found.push(item);
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(found)).unwrap()),
    )
}

pub async fn pull_device_logs_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy máy chấm công", None)).unwrap()),
        );
    };

    let job_id = Uuid::new_v4().to_string();
    let cancel_token = state.job_manager.register(&job_id).await;
    let state_clone = state.clone();
    let job_id_clone = job_id.clone();
    let actor_id = auth.user_id.clone();
    let actor_name = auth.username.clone();

    tokio::spawn(async move {
        log_device_action(
            &state_clone,
            Some(&actor_id),
            Some(&dev.id),
            &format!("[{}] Bắt đầu tải công từ MCC '{}'", actor_name, dev.name),
        )
        .await;
        emit_event(
            &state_clone,
            SseEventPayload::SyncProgress {
                job_id: job_id_clone.clone(),
                job_type: "Tải công".to_string(),
                device_name: dev.name.clone(),
                current: 0,
                total: 0,
                added: 0,
                skipped: 0,
                errors: 0,
                status: "running".to_string(),
            },
        );

        let driver = resolve_driver(&dev);
        let (tx, mut rx) = mpsc::channel::<PullProgress>(64);

        let sse_state = state_clone.clone();
        let sse_job_id = job_id_clone.clone();
        let dev_name = dev.name.clone();
        let progress_task = tokio::spawn(async move {
            while let Some(p) = rx.recv().await {
                emit_event(
                    &sse_state,
                    SseEventPayload::SyncProgress {
                        job_id: sse_job_id.clone(),
                        job_type: "Tải công".to_string(),
                        device_name: dev_name.clone(),
                        current: p.current,
                        total: p.total,
                        added: 0,
                        skipped: 0,
                        errors: 0,
                        status: "running".to_string(),
                    },
                );
            }
        });

        let _ = pull_device_logs_core(
            &state_clone,
            &dev,
            Some(&actor_id),
            &actor_name,
            &job_id_clone,
            driver,
            tx,
            cancel_token,
            true,
        )
        .await;

        let _ = progress_task.await;
        state_clone.job_manager.remove(&job_id_clone).await;
    });

    (
        StatusCode::ACCEPTED,
        Json(serde_json::to_value(ApiResponse::ok(JobStartResponse {
            job_id,
            message: "Đã bắt đầu tác vụ tải dữ liệu chấm công".to_string(),
        })).unwrap()),
    )
}

pub(crate) async fn auto_calculate_timesheets_for_logs(
    state: &Arc<AppState>,
    logs: &[shared_types::RawLogInput],
) {
    let mut min_date: Option<chrono::NaiveDate> = None;
    let mut max_date: Option<chrono::NaiveDate> = None;

    for log in logs {
        let parsed_date = chrono::DateTime::parse_from_rfc3339(&log.punch_time)
            .map(|dt| dt.with_timezone(&Local).date_naive())
            .ok()
            .or_else(|| {
                log.punch_time
                    .get(..10)
                    .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            });
        if let Some(d) = parsed_date {
            min_date = Some(min_date.map_or(d, |cur| cur.min(d)));
            max_date = Some(max_date.map_or(d, |cur| cur.max(d)));
        }
    }

    let (Some(d_min), Some(d_max)) = (min_date, max_date) else {
        return;
    };

    // Cap auto-recalculation window to at most 31 days ending at max_date so large historical syncs stay fast.
    let window_start = d_max - chrono::Duration::days(31);
    let effective_from = d_min.max(window_start);
    let req = shared_types::CalculateTimesheetsRequest {
        date_from: effective_from.format("%Y-%m-%d").to_string(),
        date_to: d_max.format("%Y-%m-%d").to_string(),
        department_id: None,
        employee_id: None,
        debounce_minutes: None,
    };

    if let Err(e) = state.db.calculate_daily_timesheets(&req, None).await {
        tracing::warn!(
            "Auto-calculate daily timesheets ({}..{}) failed: {}",
            req.date_from,
            req.date_to,
            e
        );
    }
}

async fn pull_device_logs_core(
    state: &Arc<AppState>,
    dev: &shared_types::DeviceDto,
    actor_id: Option<&str>,
    actor_name: &str,
    job_id: &str,
    driver: Box<dyn device_drivers::DeviceDriver>,
    tx: mpsc::Sender<PullProgress>,
    cancel_token: CancellationToken,
    emit_notif: bool,
) -> Result<(u64, u64), String> {
    let res = tokio::time::timeout(
        StdDuration::from_secs(90),
        driver.pull_logs(dev, tx, cancel_token.clone()),
    )
    .await;

    match res {
        Ok(Ok(logs)) => {
            let total = logs.len() as u64;
            let (added, skipped) = state
                .db
                .insert_raw_logs_batch(&dev.id, &logs)
                .await
                .unwrap_or((0, total));
            if added > 0 {
                auto_calculate_timesheets_for_logs(state, &logs).await;
            }
            let _ = state.db.update_device_status(&dev.id, "online", None, true).await;
            let pull_msg = format!(
                "[{}] Tải công MCC '{}': Tổng {} | Mới {} | Trùng {}",
                actor_name, dev.name, total, added, skipped
            );
            log_device_action(state, actor_id, Some(&dev.id), &pull_msg).await;
            if emit_notif {
                emit_notification(
                    state,
                    &format!("Tải công '{}' hoàn tất", dev.name),
                    &format!("Tổng {} | Mới {} | Trùng {}", total, added, skipped),
                    LogLevel::Info,
                    "attendance",
                )
                .await;
            }
            emit_event(
                state,
                SseEventPayload::SyncProgress {
                    job_id: job_id.to_string(),
                    job_type: "Tải công".to_string(),
                    device_name: dev.name.clone(),
                    current: total,
                    total,
                    added,
                    skipped,
                    errors: 0,
                    status: "completed".to_string(),
                },
            );
            Ok((added, skipped))
        }
        Ok(Err(e)) => {
            let is_cancelled = cancel_token.is_cancelled();
            let status = if is_cancelled { "cancelled" } else { "error" };
            let err_str = e.to_string();
            if is_cancelled {
                let cancel_msg = format!("[{}] Đã hủy tác vụ tải công MCC '{}'", actor_name, dev.name);
                let _ = state
                    .db
                    .insert_system_log(
                        LogCategory::Attendance,
                        LogLevel::Warn,
                        actor_id,
                        None,
                        Some(&dev.id),
                        &cancel_msg,
                        None,
                    )
                    .await;
                emit_event(
                    state,
                    SseEventPayload::ErrorLog {
                        time: Local::now().format("%H:%M:%S").to_string(),
                        category: LogCategory::Attendance,
                        message: cancel_msg,
                    },
                );
            } else {
                log_device_error(state, &dev.id, &dev.name, &err_str).await;
                emit_notification(
                    state,
                    &format!("Lỗi tải công '{}'", dev.name),
                    &err_str,
                    LogLevel::Error,
                    "attendance",
                )
                .await;
            }
            emit_event(
                state,
                SseEventPayload::SyncProgress {
                    job_id: job_id.to_string(),
                    job_type: "Tải công".to_string(),
                    device_name: dev.name.clone(),
                    current: 0,
                    total: 0,
                    added: 0,
                    skipped: 0,
                    errors: if is_cancelled { 0 } else { 1 },
                    status: status.to_string(),
                },
            );
            Err(err_str)
        }
        Err(_) => {
            let timeout_msg = format!("Quá thời gian chờ (90s) khi tải công MCC '{}'", dev.name);
            log_device_error(state, &dev.id, &dev.name, &timeout_msg).await;
            emit_notification(
                state,
                &format!("Timeout tải công '{}'", dev.name),
                &timeout_msg,
                LogLevel::Error,
                "attendance",
            )
            .await;
            emit_event(
                state,
                SseEventPayload::SyncProgress {
                    job_id: job_id.to_string(),
                    job_type: "Tải công".to_string(),
                    device_name: dev.name.clone(),
                    current: 0,
                    total: 0,
                    added: 0,
                    skipped: 0,
                    errors: 1,
                    status: "error".to_string(),
                },
            );
            Err(timeout_msg)
        }
    }
}

pub async fn run_sequential_pull_all_devices(
    state: &Arc<AppState>,
    actor_id: Option<&str>,
    actor_name: &str,
    update_schedule_timestamp: bool,
) {
    let _guard = state.job_manager.pull_all_lock().lock().await;

    let active_devices: Vec<_> = match state.db.list_devices().await {
        Ok(list) => list.into_iter().filter(|d| d.is_active).collect(),
        Err(e) => {
            let msg = format!("[{}] Không đọc được danh sách MCC: {}", actor_name, e);
            let _ = state
                .db
                .insert_system_log(LogCategory::System, LogLevel::Error, actor_id, None, None, &msg, None)
                .await;
            emit_event(
                state,
                SseEventPayload::ErrorLog {
                    time: Local::now().format("%H:%M:%S").to_string(),
                    category: LogCategory::System,
                    message: msg,
                },
            );
            return;
        }
    };

    if active_devices.is_empty() {
        let msg = format!("[{}] Chưa có máy chấm công nào đang kích hoạt để tải công", actor_name);
        let _ = state
            .db
            .insert_system_log(LogCategory::System, LogLevel::Warn, actor_id, None, None, &msg, None)
            .await;
        emit_event(
            state,
            SseEventPayload::ErrorLog {
                time: Local::now().format("%H:%M:%S").to_string(),
                category: LogCategory::System,
                message: msg.clone(),
            },
        );
        emit_notification(state, "Tải công tự động", &msg, LogLevel::Warn, "attendance").await;
        if update_schedule_timestamp {
            if let Ok(mut sched) = state.db.get_automation_schedule().await {
                sched.last_pull_at = Some(Utc::now().to_rfc3339());
                let _ = state.db.save_automation_schedule(&sched, actor_id).await;
            }
        }
        return;
    }

    let total_devices = active_devices.len();
    log_device_action(
        state,
        actor_id,
        None,
        &format!("[{}] Bắt đầu tải công tuần tự cho {} MCC", actor_name, total_devices),
    )
    .await;

    let mut total_added = 0u64;
    let mut ok_count = 0usize;
    let mut err_count = 0usize;

    for dev in active_devices {
        let job_id = Uuid::new_v4().to_string();
        let cancel_token = state.job_manager.register(&job_id).await;
        emit_event(
            state,
            SseEventPayload::SyncProgress {
                job_id: job_id.clone(),
                job_type: "Tải công".to_string(),
                device_name: dev.name.clone(),
                current: 0,
                total: 0,
                added: 0,
                skipped: 0,
                errors: 0,
                status: "running".to_string(),
            },
        );

        let driver = resolve_driver(&dev);
        let (tx, mut rx) = mpsc::channel::<PullProgress>(64);
        let sse_state = state.clone();
        let sse_job_id = job_id.clone();
        let dev_name = dev.name.clone();
        let progress_task = tokio::spawn(async move {
            while let Some(p) = rx.recv().await {
                emit_event(
                    &sse_state,
                    SseEventPayload::SyncProgress {
                        job_id: sse_job_id.clone(),
                        job_type: "Tải công".to_string(),
                        device_name: dev_name.clone(),
                        current: p.current,
                        total: p.total,
                        added: 0,
                        skipped: 0,
                        errors: 0,
                        status: "running".to_string(),
                    },
                );
            }
        });

        match pull_device_logs_core(
            state,
            &dev,
            actor_id,
            actor_name,
            &job_id,
            driver,
            tx,
            cancel_token,
            false,
        )
        .await
        {
            Ok((added, _)) => {
                total_added += added;
                ok_count += 1;
            }
            Err(_) => {
                err_count += 1;
            }
        }

        let _ = progress_task.await;
        state.job_manager.remove(&job_id).await;
    }

    if update_schedule_timestamp {
        if let Ok(mut sched) = state.db.get_automation_schedule().await {
            sched.last_pull_at = Some(Utc::now().to_rfc3339());
            let _ = state.db.save_automation_schedule(&sched, actor_id).await;
        }
    }

    let summary_msg = format!(
        "[{}] Hoàn tất tải công tuần tự: {}/{} máy thành công, {} lỗi, thêm mới {} bản ghi",
        actor_name, ok_count, total_devices, err_count, total_added
    );
    emit_notification(
        state,
        "Hoàn tất tải công tuần tự",
        &summary_msg,
        if err_count > 0 && ok_count == 0 {
            LogLevel::Error
        } else if err_count > 0 {
            LogLevel::Warn
        } else {
            LogLevel::Info
        },
        "attendance",
    )
    .await;
    log_device_action(state, actor_id, None, &summary_msg).await;
}

pub async fn pull_all_logs_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let job_id = Uuid::new_v4().to_string();
    let state_clone = state.clone();
    let actor_id = auth.user_id.clone();
    let actor_name = auth.username.clone();

    tokio::spawn(async move {
        run_sequential_pull_all_devices(&state_clone, Some(&actor_id), &actor_name, true).await;
    });

    (
        StatusCode::ACCEPTED,
        Json(serde_json::to_value(ApiResponse::ok(JobStartResponse {
            job_id,
            message: "Đã bắt đầu tải công lần lượt từng máy chấm công".to_string(),
        })).unwrap()),
    )
}

pub async fn cancel_job_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(job_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let cancelled = state.job_manager.cancel(&job_id).await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "cancelled": cancelled }))).unwrap()),
    )
}

pub async fn reboot_device_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC", None)).unwrap()),
        );
    };
    let driver = resolve_driver(&dev);
    match driver.reboot(&dev).await {
        Ok(msg) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Khởi động lại MCC '{}'", auth.username, dev.name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "message": msg }))).unwrap()),
            )
        }
        Err(e) => {
            log_device_error(&state, &dev.id, &dev.name, &e.to_string()).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("REBOOT_FAILED", e.to_string(), None)).unwrap()),
            )
        }
    }
}

pub async fn clear_device_logs_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin mới có quyền xóa log trực tiếp trên máy chấm công",
                None,
            )).unwrap()),
        );
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC", None)).unwrap()),
        );
    };
    let driver = resolve_driver(&dev);
    match driver.clear_logs(&dev).await {
        Ok(msg) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Xóa toàn bộ dữ liệu chấm công trên MCC '{}'", auth.username, dev.name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "message": msg }))).unwrap()),
            )
        }
        Err(e) => {
            log_device_error(&state, &dev.id, &dev.name, &e.to_string()).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("CLEAR_LOGS_FAILED", e.to_string(), None)).unwrap()),
            )
        }
    }
}

pub async fn clear_device_admins_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin mới có quyền xóa quyền quản lý trực tiếp trên máy chấm công",
                None,
            )).unwrap()),
        );
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC", None)).unwrap()),
        );
    };
    let driver = resolve_driver(&dev);
    match driver.clear_admins(&dev).await {
        Ok(msg) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                Some(&dev.id),
                &format!("[{}] Xóa toàn bộ quyền quản lý (Admin) trên MCC '{}'", auth.username, dev.name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "message": msg }))).unwrap()),
            )
        }
        Err(e) => {
            log_device_error(&state, &dev.id, &dev.name, &e.to_string()).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("CLEAR_ADMINS_FAILED", e.to_string(), None)).unwrap()),
            )
        }
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct BackupDatQuery {
    pub kind: Option<String>,
}

pub async fn backup_device_dat_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
    Query(query): Query<BackupDatQuery>,
) -> Response {
    if let Err((code, json)) = require_hr_or_admin(&auth) {
        return (code, json).into_response();
    }
    let Ok(Some(dev)) = state.db.get_device(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC", None)).unwrap()),
        )
            .into_response();
    };
    let kind = query.kind.as_deref().unwrap_or("attlog");
    let driver = resolve_driver(&dev);
    let (res, suffix, label) = if kind == "user_finger" {
        (driver.backup_users_fingers_dat(&dev).await, "user_finger.dat", "User & Vân tay")
    } else {
        (driver.backup_raw_dat(&dev).await, "attlog.dat", "Data chấm công")
    };
    match res {
        Ok(bytes) => {
            if bytes.is_empty() {
                let warn_msg = format!(
                    "[{}] File {} (.dat) từ MCC '{}' trả về 0 bytes (máy không có dữ liệu)",
                    auth.username, label, dev.name
                );
                tracing::warn!("{}", warn_msg);
                let _ = state
                    .db
                    .insert_system_log(
                        LogCategory::DeviceError,
                        LogLevel::Warn,
                        Some(&auth.user_id),
                        Some(&dev.id),
                        None,
                        &warn_msg,
                        None,
                    )
                    .await;
            } else {
                log_device_action(
                    &state,
                    Some(&auth.user_id),
                    Some(&dev.id),
                    &format!("[{}] Sao lưu file {} (.dat) từ MCC '{}' ({} bytes)", auth.username, label, dev.name, bytes.len()),
                )
                .await;
            }
            let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
            let base = format_device_backup_basename(&dev.name, &dev.ip_address, &ts);
            let filename = format!("{}_{}", base, suffix);
            let disp = content_disposition_attachment(&filename);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!(device_id = %dev.id, device_name = %dev.name, kind = %kind, error = %e, "Sao lưu .dat từ MCC thất bại");
            log_device_error(
                &state,
                &dev.id,
                &dev.name,
                &format!("Sao lưu {} (.dat) thất bại: {}", label, e),
            )
            .await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::to_value(ApiResponse::err("BACKUP_DAT_FAILED", e.to_string(), None)).unwrap()),
            )
                .into_response()
        }
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct AdmsQuery {
    #[serde(rename = "SN")]
    pub sn: Option<String>,
    pub table: Option<String>,
}

pub async fn adms_getrequest_handler() -> (StatusCode, &'static str) {
    (StatusCode::OK, "OK")
}

pub async fn adms_cdata_handler(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AdmsQuery>,
    body: Bytes,
) -> (StatusCode, String) {
    let Some(sn) = query.sn.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return (StatusCode::BAD_REQUEST, "MISSING SN".to_string());
    };
    let Ok(Some(dev)) = state.db.get_device_by_serial(sn).await else {
        return (StatusCode::OK, "OK".to_string());
    };

    if query.table.as_deref() == Some("ATTLOG") && !body.is_empty() {
        let text = String::from_utf8_lossy(&body);
        let mut logs = Vec::new();
        for line in text.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 2 {
                if let Ok(enroll_id) = cols[0].trim().parse::<i64>() {
                    let ts_str = cols[1].trim();
                    let punch_time = NaiveDateTime::parse_from_str(ts_str, "%Y-%m-%d %H:%M:%S")
                        .ok()
                        .and_then(|ndt| {
                            Local
                                .from_local_datetime(&ndt)
                                .single()
                                .or_else(|| Local.from_local_datetime(&ndt).earliest())
                        })
                        .map(|ldt| ldt.with_timezone(&Utc).to_rfc3339())
                        .unwrap_or_else(|| Utc::now().to_rfc3339());
                    let in_out = cols.get(2).and_then(|v| v.trim().parse::<i64>().ok());
                    let verify_code = cols.get(3).and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(1);
                    let verify_mode = match verify_code {
                        0 => "password",
                        2 => "card",
                        15 => "face",
                        _ => "fingerprint",
                    };
                    logs.push(shared_types::RawLogInput {
                        enroll_id,
                        punch_time: punch_time.clone(),
                        verify_mode: verify_mode.to_string(),
                        in_out_state: in_out,
                    });
                    emit_event(
                        &state,
                        SseEventPayload::CheckinLive {
                            employee_name: format!("NV #{}", enroll_id),
                            enroll_id,
                            device_name: dev.name.clone(),
                            punch_time,
                            verify_mode: verify_mode.to_string(),
                        },
                    );
                }
            }
        }
        if !logs.is_empty() {
            let (added, _) = state
                .db
                .insert_raw_logs_batch(&dev.id, &logs)
                .await
                .unwrap_or((0, 0));
            if added > 0 {
                auto_calculate_timesheets_for_logs(&state, &logs).await;
            }
            let _ = state.db.update_device_status(&dev.id, "online", None, true).await;
        }
    } else {
        let _ = state.db.update_device_status(&dev.id, "online", None, false).await;
    }

    (StatusCode::OK, "OK".to_string())
}
