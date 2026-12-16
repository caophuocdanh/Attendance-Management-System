use crate::{
    auth::AuthUser,
    devices::{log_device_action, log_device_error},
    sse::emit_event,
    AppState,
};
use anyhow::{anyhow, Result};
use axum::{
    extract::{Multipart, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Local;
use device_drivers::{
    resolve_driver,
    zkteco::{parse_user_finger_dat, ZkFingerRecord},
    PullProgress,
};
use shared_types::{
    content_disposition_attachment, format_device_backup_basename, sanitize_filename_part,
    ApiResponse, BackupRecordDto, CreateBackupRequest, DeviceDto, InspectZipResponse,
    JobStartResponse, RestoreToDeviceRequest, Role, SseEventPayload,
};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path as StdPath,
    sync::Arc,
};
use tokio::sync::mpsc;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn require_hr_or_admin(auth: &AuthUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if auth.role != Role::Admin && auth.role != Role::Hr {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin hoặc HR mới có quyền thao tác sao lưu",
                None,
            )).unwrap()),
        ));
    }
    Ok(())
}

fn ensure_backup_dirs(backup_dir: &StdPath) -> Result<()> {
    std::fs::create_dir_all(backup_dir)?;
    std::fs::create_dir_all(backup_dir.join("tmp"))?;
    Ok(())
}

/// Tạo file `backup.zip` cho 1 hoặc tất cả MCC active, tùy chọn kèm DB SQLite.
pub async fn create_backup_zip_internal(
    state: &AppState,
    req: &CreateBackupRequest,
    created_by: Option<&str>,
    prefix: Option<&str>,
    retention_keep: u32,
) -> Result<BackupRecordDto> {
    ensure_backup_dirs(&state.backup_dir)?;

    let target_devices: Vec<DeviceDto> = if let Some(ref dev_id) = req.device_id {
        let dev = state
            .db
            .get_device(dev_id)
            .await?
            .ok_or_else(|| anyhow!("Không tìm thấy máy chấm công nguồn"))?;
        vec![dev]
    } else {
        state
            .db
            .list_devices()
            .await?
            .into_iter()
            .filter(|d| d.is_active)
            .collect()
    };

    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let zip_base = if target_devices.len() == 1 {
        let d = &target_devices[0];
        let base = format_device_backup_basename(&d.name, &d.ip_address, &ts);
        if let Some(pfx) = prefix {
            format!("{}_{}", sanitize_filename_part(pfx), base)
        } else {
            base
        }
    } else if let Some(pfx) = prefix {
        format!("{}_AllDevices_{}", sanitize_filename_part(pfx), ts)
    } else {
        format!("AllDevices_{}", ts)
    };

    let file_name = format!("{}.zip", zip_base);
    let file_path = state.backup_dir.join(&file_name);

    // Thu thập dữ liệu từ các MCC trước khi mở ZipWriter
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let single_target = req.device_id.is_some();
    for dev in &target_devices {
        let driver = resolve_driver(dev);
        let dev_base = format_device_backup_basename(&dev.name, &dev.ip_address, &ts);

        if req.include_attlog {
            match driver.backup_raw_dat(dev).await {
                Ok(bytes) => entries.push((format!("{}_attlog.dat", dev_base), bytes)),
                Err(e) if single_target => return Err(e),
                Err(e) => {
                    crate::devices::log_device_error(
                        state,
                        &dev.id,
                        &dev.name,
                        &format!("Backup attlog thất bại (bỏ qua MCC này): {}", e),
                    )
                    .await;
                }
            }
        }
        if req.include_user_finger {
            match driver.backup_users_fingers_dat(dev).await {
                Ok(bytes) => entries.push((format!("{}_user_finger.dat", dev_base), bytes)),
                Err(e) if single_target => return Err(e),
                Err(e) => {
                    crate::devices::log_device_error(
                        state,
                        &dev.id,
                        &dev.name,
                        &format!("Backup user_finger thất bại (bỏ qua MCC này): {}", e),
                    )
                    .await;
                }
            }
        }
    }

    if req.include_db {
        let tmp_dir = state.backup_dir.join("tmp");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let tmp_db = tmp_dir.join(format!("db_{}.sqlite", Uuid::new_v4()));
        if state.db.vacuum_sqlite_into(&tmp_db).await.unwrap_or(false) {
            if let Ok(db_bytes) = std::fs::read(&tmp_db) {
                entries.push(("database_sqlite.db".to_string(), db_bytes));
            }
            let _ = std::fs::remove_file(&tmp_db);
        }
    }

    if entries.is_empty() {
        return Err(anyhow!(
            "Không có dữ liệu nào để sao lưu (hãy chọn ít nhất 1 thành phần hoặc có MCC hoạt động)"
        ));
    }

    let file = File::create(&file_path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in &entries {
        zip.start_file(name, options)?;
        zip.write_all(data)?;
    }
    zip.finish()?;

    let meta = std::fs::metadata(&file_path)?;
    let size_bytes = meta.len() as i64;
    let backup_type = if req.include_db && !req.include_attlog && !req.include_user_finger {
        "db_sqlite"
    } else {
        "mcc_dat"
    };

    let record = state
        .db
        .insert_backup(
            backup_type,
            req.device_id.as_deref(),
            &file_name,
            &file_path.to_string_lossy(),
            size_bytes,
            created_by,
        )
        .await?;

    if retention_keep > 0 && prefix.is_none() {
        if let Ok(pruned) = state.db.prune_old_backups(retention_keep).await {
            for old in pruned {
                let _ = std::fs::remove_file(&old.file_path);
            }
        }
    }

    Ok(record)
}

pub async fn list_backups_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.list_backups().await {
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

pub async fn create_backup_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<CreateBackupRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    let retention = state
        .db
        .get_automation_schedule()
        .await
        .map(|s| s.retention_count)
        .unwrap_or(10);

    match create_backup_zip_internal(&state, &req, Some(&auth.user_id), None, retention).await {
        Ok(rec) => {
            log_device_action(
                &state,
                Some(&auth.user_id),
                req.device_id.as_deref(),
                &format!(
                    "[{}] Tạo file sao lưu '{}' ({} bytes)",
                    auth.username, rec.file_name, rec.file_size_bytes
                ),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(serde_json::to_value(ApiResponse::ok(rec)).unwrap()),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("BACKUP_FAILED", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn download_backup_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> Response {
    if let Err((code, json)) = require_hr_or_admin(&auth) {
        return (code, json).into_response();
    }
    let Ok(Some(rec)) = state.db.get_backup(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy file backup", None)).unwrap()),
        )
            .into_response();
    };
    match std::fs::read(&rec.file_path) {
        Ok(bytes) => {
            let disp = content_disposition_attachment(&rec.file_name);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/zip".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err(
                "FILE_MISSING",
                format!("Không đọc được file trên đĩa: {}", e),
                None,
            )).unwrap()),
        )
            .into_response(),
    }
}

pub async fn delete_backup_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    match state.db.delete_backup(&id).await {
        Ok(Some(rec)) => {
            let _ = std::fs::remove_file(&rec.file_path);
            log_device_action(
                &state,
                Some(&auth.user_id),
                rec.device_id.as_deref(),
                &format!("[{}] Đã xóa file backup '{}'", auth.username, rec.file_name),
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({ "deleted": true }))).unwrap()),
            )
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy file backup", None)).unwrap()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("DB_ERROR", e.to_string(), None)).unwrap()),
        ),
    }
}

pub async fn restore_db_backup_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if auth.role != Role::Admin {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::to_value(ApiResponse::err(
                "FORBIDDEN",
                "Chỉ Admin mới có quyền phục hồi Database",
                None,
            )).unwrap()),
        );
    }

    let Ok(Some(rec)) = state.db.get_backup(&id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy bản backup", None)).unwrap()),
        );
    };

    let Some(db_file_path) = state.db.sqlite_file_path().await else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "RESTORE_UNSUPPORTED",
                "Phục hồi DB tự động qua Web hiện chỉ hỗ trợ SQLite file",
                None,
            )).unwrap()),
        );
    };

    // Đọc database_sqlite.db từ file zip
    let db_bytes = match extract_zip_entry(&rec.file_path, "database_sqlite.db") {
        Ok(Some(b)) => b,
        Ok(None) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(ApiResponse::err(
                    "NO_DB_IN_ZIP",
                    "File backup.zip này không chứa dữ liệu Database SQLite",
                    None,
                )).unwrap()),
            );
        }
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(ApiResponse::err("ZIP_ERROR", e.to_string(), None)).unwrap()),
            );
        }
    };

    // Tạo bản pre_restore trước khi ghi đè
    let _ = create_backup_zip_internal(
        &state,
        &CreateBackupRequest {
            device_id: None,
            include_attlog: false,
            include_user_finger: false,
            include_db: true,
        },
        Some(&auth.user_id),
        Some("pre_restore"),
        0,
    )
    .await;

    if let Err(e) = std::fs::write(&db_file_path, &db_bytes) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err(
                "RESTORE_WRITE_FAILED",
                format!("Không thể ghi file SQLite: {}", e),
                None,
            )).unwrap()),
        );
    }

    log_device_action(
        &state,
        Some(&auth.user_id),
        None,
        &format!(
            "[{}] Đã phục hồi SQLite DB từ bản backup '{}' (hãy khởi động lại Server để nạp lại pool)",
            auth.username, rec.file_name
        ),
    )
    .await;

    (
        StatusCode::OK,
        Json(serde_json::to_value(ApiResponse::ok(serde_json::json!({
            "restored": true,
            "message": "Đã phục hồi file SQLite thành công. Vui lòng khởi động lại Server trong Control Panel để áp dụng toàn bộ dữ liệu."
        }))).unwrap()),
    )
}

fn extract_zip_entry(zip_path: &str, entry_name: &str) -> Result<Option<Vec<u8>>> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        if f.name().ends_with(entry_name) {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            return Ok(Some(buf));
        }
    }
    Ok(None)
}

struct ParsedZipContent {
    users: Vec<Vec<u8>>,
    fingers: Vec<ZkFingerRecord>,
    attlog_files: Vec<String>,
    user_finger_files: Vec<String>,
    has_db: bool,
}

fn inspect_zip_file(zip_path: &StdPath) -> Result<ParsedZipContent> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut users = Vec::new();
    let mut fingers = Vec::new();
    let mut attlog_files = Vec::new();
    let mut user_finger_files = Vec::new();
    let mut has_db = false;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if name.ends_with("_attlog.dat") {
            attlog_files.push(name);
        } else if name.ends_with("_user_finger.dat") {
            user_finger_files.push(name);
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            if let Ok((u, f)) = parse_user_finger_dat(&buf) {
                users.extend(u);
                fingers.extend(f);
            }
        } else if name == "database_sqlite.db" {
            has_db = true;
        }
    }

    Ok(ParsedZipContent {
        users,
        fingers,
        attlog_files,
        user_finger_files,
        has_db,
    })
}

pub async fn inspect_zip_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }
    if let Err(e) = ensure_backup_dirs(&state.backup_dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("FS_ERROR", e.to_string(), None)).unwrap()),
        );
    }

    let mut uploaded_name = "upload.zip".to_string();
    let mut uploaded_bytes: Option<Vec<u8>> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("file") {
            if let Some(fname) = field.file_name() {
                uploaded_name = fname.to_string();
            }
            match field.bytes().await {
                Ok(b) => {
                    if b.len() > 64 * 1024 * 1024 {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(serde_json::to_value(ApiResponse::err(
                                "FILE_TOO_LARGE",
                                "File backup.zip vượt quá giới hạn 64MB",
                                None,
                            )).unwrap()),
                        );
                    }
                    uploaded_bytes = Some(b.to_vec());
                    break;
                }
                Err(e) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::to_value(ApiResponse::err("UPLOAD_ERROR", e.to_string(), None)).unwrap()),
                    );
                }
            }
        }
    }

    let Some(bytes) = uploaded_bytes else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("MISSING_FILE", "Không tìm thấy file .zip tải lên", None)).unwrap()),
        );
    };

    let temp_id = Uuid::new_v4().to_string();
    let tmp_path = state.backup_dir.join("tmp").join(format!("{}.zip", temp_id));
    if let Err(e) = std::fs::write(&tmp_path, &bytes) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::to_value(ApiResponse::err("FS_ERROR", e.to_string(), None)).unwrap()),
        );
    }

    match inspect_zip_file(&tmp_path) {
        Ok(parsed) => {
            let resp = InspectZipResponse {
                temp_upload_id: temp_id,
                file_name: uploaded_name,
                users_count: parsed.users.len() as u64,
                fingers_count: parsed.fingers.len() as u64,
                attlog_files: parsed.attlog_files,
                user_finger_files: parsed.user_finger_files,
                has_db: parsed.has_db,
            };
            (
                StatusCode::OK,
                Json(serde_json::to_value(ApiResponse::ok(resp)).unwrap()),
            )
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_path);
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(ApiResponse::err(
                    "INVALID_ZIP",
                    format!("File .zip không hợp lệ: {}", e),
                    None,
                )).unwrap()),
            )
        }
    }
}

/// Đồng bộ ngược 2 giai đoạn từ file `backup.zip` lên MCC đích:
/// Giai đoạn 1: Backup MCC đích ra `pre_sync_<name>_<ip>_<time>.zip` (lỗi -> dừng ngay!).
/// Giai đoạn 2: Đẩy User & Vân tay lên MCC đích.
pub async fn restore_to_device_handler(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(req): Json<RestoreToDeviceRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(err) = require_hr_or_admin(&auth) {
        return err;
    }

    let Ok(Some(target_dev)) = state.db.get_device(&req.target_device_id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy MCC đích", None)).unwrap()),
        );
    };

    let (zip_path, cleanup_tmp) = if let Some(ref bid) = req.backup_id {
        let Ok(Some(rec)) = state.db.get_backup(bid).await else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "Không tìm thấy file backup", None)).unwrap()),
            );
        };
        (std::path::PathBuf::from(rec.file_path), false)
    } else if let Some(ref tid) = req.temp_upload_id {
        let safe_tid = sanitize_filename_part(tid);
        let p = state.backup_dir.join("tmp").join(format!("{}.zip", safe_tid));
        if !p.exists() {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::to_value(ApiResponse::err("NOT_FOUND", "File upload tạm không tồn tại hoặc đã hết hạn", None)).unwrap()),
            );
        }
        (p, true)
    } else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err("VALIDATION_ERROR", "Vui lòng chọn file backup.zip", None)).unwrap()),
        );
    };

    let parsed = match inspect_zip_file(&zip_path) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(ApiResponse::err("INVALID_ZIP", e.to_string(), None)).unwrap()),
            );
        }
    };

    if parsed.users.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::to_value(ApiResponse::err(
                "EMPTY_USER_DATA",
                "File backup.zip không chứa dữ liệu User & Vân tay (*_user_finger.dat) để đồng bộ ngược",
                None,
            )).unwrap()),
        );
    }

    let overwrite = req.conflict_mode.as_deref() == Some("overwrite");
    let job_id = Uuid::new_v4().to_string();
    let cancel_token = state.job_manager.register(&job_id).await;
    let state_clone = state.clone();
    let job_id_clone = job_id.clone();
    let actor_id = auth.user_id.clone();
    let actor_name = auth.username.clone();
    let users = parsed.users;
    let fingers = parsed.fingers;
    let total_users = users.len() as u64;
    let target_name = target_dev.name.clone();

    tokio::spawn(async move {
        // --- GIAI ĐOẠN 1: Backup MCC đích trước khi đồng bộ ---
        log_device_action(
            &state_clone,
            Some(&actor_id),
            Some(&target_dev.id),
            &format!(
                "[{}] Đồng bộ ngược (GĐ 1/2): Đang backup an toàn MCC đích '{}'...",
                actor_name, target_dev.name
            ),
        )
        .await;

        emit_event(
            &state_clone,
            SseEventPayload::SyncProgress {
                job_id: job_id_clone.clone(),
                job_type: "GĐ 1/2: Backup MCC đích".to_string(),
                device_name: target_dev.name.clone(),
                current: 0,
                total: total_users,
                added: 0,
                skipped: 0,
                errors: 0,
                status: "running".to_string(),
            },
        );

        let pre_backup = create_backup_zip_internal(
            &state_clone,
            &CreateBackupRequest {
                device_id: Some(target_dev.id.clone()),
                include_attlog: true,
                include_user_finger: true,
                include_db: false,
            },
            Some(&actor_id),
            Some("pre_sync"),
            0,
        )
        .await;

        let pre_rec = match pre_backup {
            Ok(rec) => rec,
            Err(e) => {
                let err_msg = format!(
                    "Đồng bộ ngược dừng an toàn tại GĐ 1 (Backup MCC đích '{}' thất bại): {}",
                    target_dev.name, e
                );
                log_device_error(&state_clone, &target_dev.id, &target_dev.name, &err_msg).await;
                emit_event(
                    &state_clone,
                    SseEventPayload::SyncProgress {
                        job_id: job_id_clone.clone(),
                        job_type: "GĐ 1/2: Backup MCC đích".to_string(),
                        device_name: target_dev.name.clone(),
                        current: 0,
                        total: total_users,
                        added: 0,
                        skipped: 0,
                        errors: 1,
                        status: "error".to_string(),
                    },
                );
                if cleanup_tmp {
                    let _ = std::fs::remove_file(&zip_path);
                }
                state_clone.job_manager.remove(&job_id_clone).await;
                return;
            }
        };

        log_device_action(
            &state_clone,
            Some(&actor_id),
            Some(&target_dev.id),
            &format!(
                "[{}] Hoàn tất GĐ 1/2: Đã lưu '{}' -> Bắt đầu GĐ 2/2 đẩy {} User & {} Vân tay lên '{}'",
                actor_name, pre_rec.file_name, users.len(), fingers.len(), target_dev.name
            ),
        )
        .await;

        // --- GIAI ĐOẠN 2: Đẩy User & Vân tay lên MCC đích ---
        let (tx, mut rx) = mpsc::channel::<PullProgress>(64);
        let sse_state = state_clone.clone();
        let sse_job_id = job_id_clone.clone();
        let dev_name = target_dev.name.clone();
        let progress_task = tokio::spawn(async move {
            while let Some(p) = rx.recv().await {
                emit_event(
                    &sse_state,
                    SseEventPayload::SyncProgress {
                        job_id: sse_job_id.clone(),
                        job_type: "GĐ 2/2: Đồng bộ ngược".to_string(),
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

        let driver = resolve_driver(&target_dev);
        match driver
            .push_users_and_fingers(&target_dev, &users, &fingers, overwrite, tx, cancel_token.clone())
            .await
        {
            Ok(res) => {
                log_device_action(
                    &state_clone,
                    Some(&actor_id),
                    Some(&target_dev.id),
                    &format!(
                        "[{}] Hoàn tất GĐ 2/2 đồng bộ ngược lên '{}': Đẩy {} User, {} Vân tay | Bỏ qua {} | Lỗi {}",
                        actor_name, target_dev.name, res.added_users, res.pushed_fingers, res.skipped_users, res.errors
                    ),
                )
                .await;
                emit_event(
                    &state_clone,
                    SseEventPayload::SyncProgress {
                        job_id: job_id_clone.clone(),
                        job_type: "Đồng bộ ngược 2 GĐ".to_string(),
                        device_name: target_dev.name.clone(),
                        current: res.total_users,
                        total: res.total_users,
                        added: res.added_users,
                        skipped: res.skipped_users,
                        errors: res.errors,
                        status: "completed".to_string(),
                    },
                );
            }
            Err(e) => {
                let is_cancelled = cancel_token.is_cancelled();
                if !is_cancelled {
                    log_device_error(&state_clone, &target_dev.id, &target_dev.name, &e.to_string()).await;
                }
                emit_event(
                    &state_clone,
                    SseEventPayload::SyncProgress {
                        job_id: job_id_clone.clone(),
                        job_type: "Đồng bộ ngược 2 GĐ".to_string(),
                        device_name: target_dev.name.clone(),
                        current: 0,
                        total: total_users,
                        added: 0,
                        skipped: 0,
                        errors: if is_cancelled { 0 } else { 1 },
                        status: if is_cancelled { "cancelled" } else { "error" }.to_string(),
                    },
                );
            }
        }

        let _ = progress_task.await;
        if cleanup_tmp {
            let _ = std::fs::remove_file(&zip_path);
        }
        state_clone.job_manager.remove(&job_id_clone).await;
    });

    (
        StatusCode::ACCEPTED,
        Json(serde_json::to_value(ApiResponse::ok(JobStartResponse {
            job_id,
            message: format!(
                "Đã bắt đầu đồng bộ ngược 2 giai đoạn lên MCC '{}' (Backup an toàn -> Đồng bộ)",
                target_name
            ),
        })).unwrap()),
    )
}
