pub mod zkteco;

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use shared_types::{DeviceDto, DeviceInfoDto, DeviceTestResult, EmployeeDto, PushUsersResult, RawLogInput};
use std::time::Duration as StdDuration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct PullProgress {
    pub current: u64,
    pub total: u64,
}

#[async_trait]
pub trait DeviceDriver: Send + Sync {
    async fn test_connection(&self, device: &DeviceDto) -> Result<DeviceTestResult>;

    async fn get_device_info(&self, device: &DeviceDto) -> Result<DeviceInfoDto>;

    async fn sync_time(&self, device: &DeviceDto, target_time: DateTime<Utc>) -> Result<String>;

    async fn pull_logs(
        &self,
        device: &DeviceDto,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<Vec<RawLogInput>>;

    async fn reboot(&self, device: &DeviceDto) -> Result<String>;

    async fn clear_logs(&self, device: &DeviceDto) -> Result<String>;

    async fn clear_admins(&self, device: &DeviceDto) -> Result<String>;

    async fn backup_raw_dat(&self, device: &DeviceDto) -> Result<Vec<u8>>;

    async fn backup_users_fingers_dat(&self, device: &DeviceDto) -> Result<Vec<u8>>;

    async fn push_users_and_fingers(
        &self,
        device: &DeviceDto,
        users: &[Vec<u8>],
        fingers: &[zkteco::ZkFingerRecord],
        overwrite: bool,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<PushUsersResult>;

    async fn pull_users(&self, device: &DeviceDto) -> Result<Vec<zkteco::DeviceUserSummary>>;

    async fn push_employees(&self, device: &DeviceDto, employees: &[EmployeeDto]) -> Result<u64>;

    async fn delete_users_on_device(&self, device: &DeviceDto, enroll_ids: &[i64]) -> Result<u64>;
}

/// Tạo driver phù hợp theo cấu hình thiết bị. Nếu `ip_address == "mock"` sẽ dùng `MockDeviceDriver`.
pub fn resolve_driver(device: &DeviceDto) -> Box<dyn DeviceDriver> {
    if device.ip_address.eq_ignore_ascii_case("mock") {
        return Box::new(MockDeviceDriver::default());
    }
    match device.driver_type.as_str() {
        "hikvision_isapi" => Box::new(HikvisionIsapiDriver),
        _ => Box::new(ZktecoTcpDriver),
    }
}

// --- 1. Mock Driver (Dùng cho kiểm thử & giả lập không cần phần cứng thật) ---

#[derive(Debug, Clone)]
pub struct MockDeviceDriver {
    pub total_logs: usize,
    pub delay_per_batch_ms: u64,
}

impl Default for MockDeviceDriver {
    fn default() -> Self {
        Self {
            total_logs: 120,
            delay_per_batch_ms: 25,
        }
    }
}

#[async_trait]
impl DeviceDriver for MockDeviceDriver {
    async fn test_connection(&self, device: &DeviceDto) -> Result<DeviceTestResult> {
        Ok(DeviceTestResult {
            connected: true,
            serial_number: device
                .serial_number
                .clone()
                .or_else(|| Some("MOCK-SN-2026001".to_string())),
            mac_address: device
                .mac_address
                .clone()
                .or_else(|| Some("00:17:61:10:20:30".to_string())),
            firmware: Some("Ver 6.60 Mock-FW".to_string()),
            message: format!("Kết nối Mock MCC '{}' thành công!", device.name),
        })
    }

    async fn get_device_info(&self, device: &DeviceDto) -> Result<DeviceInfoDto> {
        Ok(DeviceInfoDto {
            device_id: device.id.clone(),
            device_code: device.device_code.clone(),
            name: device.name.clone(),
            driver_type: device.driver_type.clone(),
            device_model: "ZKTeco SpeedFace-V5L (Mock)".to_string(),
            screen_info: "TFT Cảm ứng 5.0 inch (720x1280)".to_string(),
            ip_address: device.ip_address.clone(),
            port: device.port,
            mac_address: device
                .mac_address
                .clone()
                .or_else(|| Some("00:17:61:10:20:30".to_string())),
            serial_number: device
                .serial_number
                .clone()
                .or_else(|| Some("MOCK-SN-2026001".to_string())),
            firmware: Some("Ver 6.60 Mock-FW".to_string()),
            user_count: 145,
            user_capacity: 6000,
            fingerprint_count: 312,
            fingerprint_capacity: 6000,
            attendance_log_count: 12480,
            attendance_log_capacity: 200000,
            device_time: Some(chrono::Local::now().format("%d/%m/%Y %H:%M:%S").to_string()),
            status: "online".to_string(),
        })
    }

    async fn sync_time(&self, device: &DeviceDto, target_time: DateTime<Utc>) -> Result<String> {
        Ok(format!(
            "Đã đồng bộ giờ xuống Mock MCC '{}' thành {}",
            device.name,
            target_time.format("%Y-%m-%d %H:%M:%S UTC")
        ))
    }

    async fn pull_logs(
        &self,
        _device: &DeviceDto,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<Vec<RawLogInput>> {
        let mut logs = Vec::with_capacity(self.total_logs);
        let base = Utc::now() - Duration::hours(24);
        for i in 0..self.total_logs {
            if cancel_token.is_cancelled() {
                return Err(anyhow!("Tác vụ tải công đã bị hủy bởi người dùng"));
            }
            let punch_time = (base + Duration::minutes((i as i64) * 3)).to_rfc3339();
            logs.push(RawLogInput {
                enroll_id: ((i % 25) + 1) as i64,
                punch_time,
                verify_mode: if i % 2 == 0 { "fingerprint" } else { "face" }.to_string(),
                in_out_state: Some((i % 2) as i64),
            });

            if (i + 1) % 20 == 0 || i + 1 == self.total_logs {
                let _ = progress_tx
                    .send(PullProgress {
                        current: (i + 1) as u64,
                        total: self.total_logs as u64,
                    })
                    .await;
                if self.delay_per_batch_ms > 0 {
                    tokio::time::sleep(StdDuration::from_millis(self.delay_per_batch_ms)).await;
                }
            }
        }
        Ok(logs)
    }

    async fn reboot(&self, device: &DeviceDto) -> Result<String> {
        Ok(format!("Đã gửi lệnh khởi động lại Mock MCC '{}'", device.name))
    }

    async fn clear_logs(&self, device: &DeviceDto) -> Result<String> {
        Ok(format!("Đã xóa toàn bộ log trên Mock MCC '{}'", device.name))
    }

    async fn clear_admins(&self, device: &DeviceDto) -> Result<String> {
        Ok(format!("Đã xóa quyền quản lý (Admin) trên Mock MCC '{}'", device.name))
    }

    async fn backup_raw_dat(&self, device: &DeviceDto) -> Result<Vec<u8>> {
        let header = format!(
            "ZK_DAT_BACKUP_V1|DEVICE={}|SN={}|TIME={}\n",
            device.device_code,
            device.serial_number.as_deref().unwrap_or("UNKNOWN"),
            Utc::now().to_rfc3339()
        );
        Ok(header.into_bytes())
    }

    async fn backup_users_fingers_dat(&self, device: &DeviceDto) -> Result<Vec<u8>> {
        Ok(zkteco::build_mock_user_finger_dat(&device.device_code))
    }

    async fn push_users_and_fingers(
        &self,
        _device: &DeviceDto,
        users: &[Vec<u8>],
        fingers: &[zkteco::ZkFingerRecord],
        overwrite: bool,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<PushUsersResult> {
        let total = users.len() as u64;
        for i in 0..users.len() {
            if cancel_token.is_cancelled() {
                return Err(anyhow!("Đã hủy đồng bộ ngược Mock MCC"));
            }
            let _ = progress_tx
                .send(PullProgress {
                    current: (i + 1) as u64,
                    total: total.max(1),
                })
                .await;
            tokio::time::sleep(StdDuration::from_millis(10)).await;
        }
        Ok(PushUsersResult {
            total_users: total,
            added_users: if overwrite { total } else { total.saturating_sub(1) },
            skipped_users: if overwrite { 0 } else { total.min(1) },
            pushed_fingers: fingers.len() as u64,
            errors: 0,
        })
    }

    async fn pull_users(&self, _device: &DeviceDto) -> Result<Vec<zkteco::DeviceUserSummary>> {
        Ok((1..=5)
            .map(|i| zkteco::DeviceUserSummary {
                enroll_id: i,
                name: format!("Nhân viên Mock #{}", i),
                password: None,
                card_number: Some(format!("1000{}", i)),
                fingerprint_count: 2,
                privilege: "user".to_string(),
            })
            .collect())
    }

    async fn push_employees(&self, _device: &DeviceDto, employees: &[EmployeeDto]) -> Result<u64> {
        Ok(employees.len() as u64)
    }

    async fn delete_users_on_device(&self, _device: &DeviceDto, enroll_ids: &[i64]) -> Result<u64> {
        Ok(enroll_ids.len() as u64)
    }
}

// --- 2. ZKTeco TCP Driver (Port 4370) ---

pub struct ZktecoTcpDriver;

#[async_trait]
impl DeviceDriver for ZktecoTcpDriver {
    async fn test_connection(&self, device: &DeviceDto) -> Result<DeviceTestResult> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.test_connection(device).await;
        client.close().await;
        res
    }

    async fn get_device_info(&self, device: &DeviceDto) -> Result<DeviceInfoDto> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.get_device_info(device).await;
        client.close().await;
        res
    }

    async fn sync_time(&self, device: &DeviceDto, target_time: DateTime<Utc>) -> Result<String> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.sync_time(target_time, &device.name).await;
        client.close().await;
        res
    }

    async fn pull_logs(
        &self,
        device: &DeviceDto,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<Vec<RawLogInput>> {
        if cancel_token.is_cancelled() {
            return Err(anyhow!("Đã hủy tác vụ"));
        }
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.pull_logs(progress_tx, cancel_token).await;
        client.close().await;
        res
    }

    async fn reboot(&self, device: &DeviceDto) -> Result<String> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.reboot(&device.name).await;
        client.close().await;
        res
    }

    async fn clear_logs(&self, device: &DeviceDto) -> Result<String> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.clear_logs(&device.name).await;
        client.close().await;
        res
    }

    async fn clear_admins(&self, device: &DeviceDto) -> Result<String> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.clear_admins(&device.name).await;
        client.close().await;
        res
    }

    async fn backup_raw_dat(&self, device: &DeviceDto) -> Result<Vec<u8>> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let (tx, _rx) = mpsc::channel(16);
        let logs = client.pull_logs(tx, CancellationToken::new()).await?;
        client.close().await;

        let mut out = String::new();
        for log in &logs {
            let local_ts = DateTime::parse_from_rfc3339(&log.punch_time)
                .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_else(|_| log.punch_time.clone());
            out.push_str(&format!(
                "{}\t{}\t1\t{}\t1\t0\r\n",
                log.enroll_id,
                local_ts,
                log.in_out_state.unwrap_or(0)
            ));
        }
        Ok(out.into_bytes())
    }

    async fn backup_users_fingers_dat(&self, device: &DeviceDto) -> Result<Vec<u8>> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let (users_raw, fingers_raw) = client.pull_users_and_fingers_raw().await?;
        client.close().await;

        let mut out = Vec::with_capacity(64 + users_raw.len() + fingers_raw.len());
        let header = format!(
            "ZK_USER_FINGER_DAT_V1|DEVICE={}|USERS_BYTES={}|FINGERS_BYTES={}|TIME={}\n",
            device.device_code,
            users_raw.len(),
            fingers_raw.len(),
            Utc::now().to_rfc3339()
        );
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&users_raw);
        out.extend_from_slice(&fingers_raw);
        Ok(out)
    }

    async fn push_users_and_fingers(
        &self,
        device: &DeviceDto,
        users: &[Vec<u8>],
        fingers: &[zkteco::ZkFingerRecord],
        overwrite: bool,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<PushUsersResult> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client
            .push_users_and_fingers(users, fingers, overwrite, progress_tx, cancel_token)
            .await;
        client.close().await;
        res
    }

    async fn pull_users(&self, device: &DeviceDto) -> Result<Vec<zkteco::DeviceUserSummary>> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.pull_user_summaries().await;
        client.close().await;
        res
    }

    async fn push_employees(&self, device: &DeviceDto, employees: &[EmployeeDto]) -> Result<u64> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.push_employee_records(employees).await;
        client.close().await;
        res
    }

    async fn delete_users_on_device(&self, device: &DeviceDto, enroll_ids: &[i64]) -> Result<u64> {
        let mut client = zkteco::ZkClient::connect(device).await?;
        let res = client.delete_users_by_enroll_ids(enroll_ids).await;
        client.close().await;
        res
    }
}

// --- 3. Hikvision ISAPI Driver ---

pub struct HikvisionIsapiDriver;

#[async_trait]
impl DeviceDriver for HikvisionIsapiDriver {
    async fn test_connection(&self, device: &DeviceDto) -> Result<DeviceTestResult> {
        let url = format!("http://{}:{}/ISAPI/System/deviceInfo", device.ip_address, device.port);
        let client = reqwest::Client::builder()
            .timeout(StdDuration::from_secs(4))
            .build()?;

        let resp = client.get(&url).send().await.map_err(|e| {
            anyhow!(
                "Không thể kết nối Hikvision '{}' ({}) - Kiểm tra mạng/IP/Port: {}",
                device.name,
                url,
                e
            )
        })?;

        Ok(DeviceTestResult {
            connected: resp.status().is_success() || resp.status().as_u16() == 401,
            serial_number: device.serial_number.clone(),
            mac_address: device.mac_address.clone(),
            firmware: Some("Hikvision ISAPI".to_string()),
            message: format!("Thiết bị Hikvision '{}' phản hồi HTTP {}", device.name, resp.status()),
        })
    }

    async fn get_device_info(&self, device: &DeviceDto) -> Result<DeviceInfoDto> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa triển khai đọc thông số chi tiết phần cứng cho '{}'. Dùng IP='mock' để test giả lập.",
            device.name
        ))
    }

    async fn sync_time(&self, device: &DeviceDto, _target_time: DateTime<Utc>) -> Result<String> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa triển khai PUT /ISAPI/System/time cho '{}'. Dùng IP='mock' để test giả lập.",
            device.name
        ))
    }

    async fn pull_logs(
        &self,
        device: &DeviceDto,
        _progress_tx: mpsc::Sender<PullProgress>,
        _cancel_token: CancellationToken,
    ) -> Result<Vec<RawLogInput>> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa triển khai AcsEvent search cho '{}'. Dùng IP='mock' để test giả lập.",
            device.name
        ))
    }

    async fn reboot(&self, device: &DeviceDto) -> Result<String> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa triển khai PUT /ISAPI/System/reboot cho '{}'.",
            device.name
        ))
    }

    async fn clear_logs(&self, device: &DeviceDto) -> Result<String> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa triển khai xóa log cho '{}'.",
            device.name
        ))
    }

    async fn clear_admins(&self, device: &DeviceDto) -> Result<String> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa hỗ trợ xóa quyền quản lý cho '{}'.",
            device.name
        ))
    }

    async fn backup_raw_dat(&self, device: &DeviceDto) -> Result<Vec<u8>> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa hỗ trợ trích xuất file .dat cho '{}'.",
            device.name
        ))
    }

    async fn backup_users_fingers_dat(&self, device: &DeviceDto) -> Result<Vec<u8>> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa hỗ trợ trích xuất file User & Vân tay .dat cho '{}'.",
            device.name
        ))
    }

    async fn push_users_and_fingers(
        &self,
        device: &DeviceDto,
        _users: &[Vec<u8>],
        _fingers: &[zkteco::ZkFingerRecord],
        _overwrite: bool,
        _progress_tx: mpsc::Sender<PullProgress>,
        _cancel_token: CancellationToken,
    ) -> Result<PushUsersResult> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!(
            "Driver Hikvision ISAPI chưa hỗ trợ đồng bộ ngược User & Vân tay cho '{}'.",
            device.name
        ))
    }

    async fn pull_users(&self, device: &DeviceDto) -> Result<Vec<zkteco::DeviceUserSummary>> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!("Driver Hikvision ISAPI chưa hỗ trợ kéo nhân viên cho '{}'.", device.name))
    }

    async fn push_employees(&self, device: &DeviceDto, _employees: &[EmployeeDto]) -> Result<u64> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!("Driver Hikvision ISAPI chưa hỗ trợ đẩy nhân viên cho '{}'.", device.name))
    }

    async fn delete_users_on_device(&self, device: &DeviceDto, _enroll_ids: &[i64]) -> Result<u64> {
        let _ = self.test_connection(device).await?;
        Err(anyhow!("Driver Hikvision ISAPI chưa hỗ trợ xóa user cho '{}'.", device.name))
    }
}
