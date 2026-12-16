use anyhow::{anyhow, Result};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use shared_types::{DeviceDto, DeviceInfoDto, DeviceTestResult, PushUsersResult, RawLogInput};
use std::time::Duration as StdDuration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use crate::PullProgress;

const TCP_MAGIC: [u8; 4] = [0x50, 0x50, 0x82, 0x7D];

const CMD_CONNECT: u16 = 1000;
const CMD_EXIT: u16 = 1001;
const CMD_ENABLEDEVICE: u16 = 1002;
const CMD_DISABLEDEVICE: u16 = 1003;
const CMD_RESTART: u16 = 1004;
const CMD_VERSION: u16 = 1100;
const CMD_AUTH: u16 = 1102;

const CMD_USER_WRQ: u16 = 8;
const CMD_USERTEMP_RRQ: u16 = 9;
const CMD_USERTEMP_WRQ: u16 = 10;
const CMD_OPTIONS_RRQ: u16 = 11;
const CMD_ATTLOG_RRQ: u16 = 13;
const CMD_CLEAR_ATTLOG: u16 = 15;
const CMD_DELETE_USER: u16 = 18;
const CMD_CLEAR_ADMIN: u16 = 20;
const CMD_GET_FREE_SIZES: u16 = 50;
const CMD_GET_TIME: u16 = 201;
const CMD_SET_TIME: u16 = 202;
const CMD_REFRESHDATA: u16 = 1013;

const CMD_PREPARE_DATA: u16 = 1500;
const CMD_DATA: u16 = 1501;
const CMD_FREE_DATA: u16 = 1502;
const CMD_DATA_WRRQ: u16 = 1503;
const CMD_DATA_RDY: u16 = 1504;

const CMD_ACK_OK: u16 = 2000;
const CMD_ACK_DATA: u16 = 2002;
const CMD_ACK_UNAUTH: u16 = 2005;

const FCT_ATTLOG: u8 = 1;
const FCT_FINGERTMP: u8 = 2;
const FCT_USER: u8 = 5;

pub struct ZkPacket {
    pub command: u16,
    pub session_id: u16,
    pub reply_id: u16,
    pub payload: Vec<u8>,
}

pub fn calc_checksum(buf: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut i = 0;
    while i + 1 < buf.len() {
        sum += u16::from_le_bytes([buf[i], buf[i + 1]]) as u32;
        i += 2;
    }
    if i < buf.len() {
        sum += buf[i] as u32;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

pub fn build_tcp_packet(command: u16, session_id: u16, reply_id: u16, data: &[u8]) -> Vec<u8> {
    let body_len = 8 + data.len();
    let mut body = Vec::with_capacity(body_len);
    body.extend_from_slice(&command.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    body.extend_from_slice(&session_id.to_le_bytes());
    body.extend_from_slice(&reply_id.to_le_bytes());
    body.extend_from_slice(data);

    let cksum = calc_checksum(&body);
    body[2..4].copy_from_slice(&cksum.to_le_bytes());

    let mut pkt = Vec::with_capacity(8 + body_len);
    pkt.extend_from_slice(&TCP_MAGIC);
    pkt.extend_from_slice(&(body_len as u32).to_le_bytes());
    pkt.extend_from_slice(&body);
    pkt
}

pub fn make_commkey(key: u32, session_id: u16, ticks: u8) -> [u8; 4] {
    let mut k: u32 = 0;
    for i in 0..32 {
        if (key & (1 << i)) != 0 {
            k = (k << 1) | 1;
        } else {
            k <<= 1;
        }
    }
    k = k.wrapping_add(session_id as u32);
    let mut bytes = k.to_le_bytes();
    bytes[0] ^= b'Z';
    bytes[1] ^= b'K';
    bytes[2] ^= b'S';
    bytes[3] ^= b'O';

    let hi = u16::from_le_bytes([bytes[0], bytes[1]]);
    let lo = u16::from_le_bytes([bytes[2], bytes[3]]);
    let swapped = ((hi as u32) << 16) | (lo as u32);
    let s = swapped.to_le_bytes();
    let t = ticks ^ 0x55;
    [s[0] ^ t, s[1] ^ t, t, s[3] ^ t]
}

pub fn encode_zk_time(dt: DateTime<Utc>) -> u32 {
    use chrono::Datelike;
    use chrono::Timelike;
    let local = dt.with_timezone(&Local);
    let year = (local.year() - 2000).max(0) as u32;
    let month = local.month() - 1;
    let day = local.day() - 1;
    ((year * 12 * 31 + month * 31 + day) * 86400)
        + local.hour() * 3600
        + local.minute() * 60
        + local.second()
}

pub fn decode_zk_time(mut t: u32) -> Option<DateTime<Utc>> {
    let sec = t % 60;
    t /= 60;
    let min = t % 60;
    t /= 60;
    let hour = t % 24;
    t /= 24;
    let day = (t % 31) + 1;
    t /= 31;
    let month = (t % 12) + 1;
    t /= 12;
    let year = (t + 2000) as i32;

    let d = NaiveDate::from_ymd_opt(year, month, day)?;
    let tm = NaiveTime::from_hms_opt(hour, min, sec)?;
    let ndt = NaiveDateTime::new(d, tm);
    Local
        .from_local_datetime(&ndt)
        .single()
        .or_else(|| Local.from_local_datetime(&ndt).earliest())
        .map(|ldt| ldt.with_timezone(&Utc))
}

pub struct ZkClient {
    stream: TcpStream,
    session_id: u16,
    reply_id: u16,
}

impl ZkClient {
    pub async fn connect(device: &DeviceDto) -> Result<Self> {
        let addr = format!("{}:{}", device.ip_address, device.port);
        let stream = timeout(StdDuration::from_secs(5), TcpStream::connect(&addr))
            .await
            .map_err(|_| {
                anyhow!(
                    "Không thể kết nối MCC '{}' ({}) - Hết thời gian chờ (Timeout 5s). Kiểm tra dây mạng hoặc nguồn điện.",
                    device.name,
                    addr
                )
            })?
            .map_err(|e| {
                anyhow!(
                    "Không thể kết nối MCC '{}' ({}) - Lỗi: {}. Kiểm tra IP/Port hoặc tường lửa.",
                    device.name,
                    addr,
                    e
                )
            })?;

        let mut client = Self {
            stream,
            session_id: 0,
            reply_id: 0,
        };

        let resp = client.send_command(CMD_CONNECT, &[]).await?;
        client.session_id = resp.session_id;

        if resp.command == CMD_ACK_UNAUTH {
            let key: u32 = device
                .comm_password
                .as_deref()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            let auth_payload = make_commkey(key, client.session_id, 50);
            let auth_resp = client.send_command(CMD_AUTH, &auth_payload).await?;
            if auth_resp.command != CMD_ACK_OK {
                return Err(anyhow!(
                    "Sai mật khẩu giao tiếp (CommKey) cho MCC '{}' ({})",
                    device.name,
                    addr
                ));
            }
        } else if resp.command != CMD_ACK_OK {
            return Err(anyhow!(
                "MCC '{}' từ chối kết nối (mã phản hồi: {})",
                device.name,
                resp.command
            ));
        }

        Ok(client)
    }

    async fn read_packet(&mut self) -> Result<ZkPacket> {
        self.read_packet_with_timeout(8, 10).await
    }

    async fn read_packet_with_timeout(&mut self, hdr_secs: u64, body_secs: u64) -> Result<ZkPacket> {
        let mut hdr = [0u8; 8];
        timeout(StdDuration::from_secs(hdr_secs), self.stream.read_exact(&mut hdr))
            .await
            .map_err(|_| anyhow!("Hết thời gian chờ phản hồi từ MCC ({}s)", hdr_secs))??;

        if hdr[0..4] != TCP_MAGIC {
            return Err(anyhow!("Gói tin phản hồi từ MCC không đúng chuẩn ZKTeco TCP"));
        }
        let body_len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
        if body_len < 8 || body_len > 16 * 1024 * 1024 {
            return Err(anyhow!("Độ dài gói tin ZKTeco không hợp lệ: {}", body_len));
        }

        let mut body = vec![0u8; body_len];
        timeout(StdDuration::from_secs(body_secs), self.stream.read_exact(&mut body))
            .await
            .map_err(|_| anyhow!("Hết thời gian đọc dữ liệu từ MCC ({}s)", body_secs))??;

        let command = u16::from_le_bytes([body[0], body[1]]);
        let session_id = u16::from_le_bytes([body[4], body[5]]);
        let reply_id = u16::from_le_bytes([body[6], body[7]]);
        let payload = body[8..].to_vec();

        Ok(ZkPacket {
            command,
            session_id,
            reply_id,
            payload,
        })
    }

    async fn send_command(&mut self, command: u16, data: &[u8]) -> Result<ZkPacket> {
        self.send_command_with_timeout(command, data, 8, 10).await
    }

    async fn send_command_with_timeout(
        &mut self,
        command: u16,
        data: &[u8],
        hdr_secs: u64,
        body_secs: u64,
    ) -> Result<ZkPacket> {
        let pkt = build_tcp_packet(command, self.session_id, self.reply_id, data);
        timeout(StdDuration::from_secs(5), self.stream.write_all(&pkt))
            .await
            .map_err(|_| anyhow!("Hết thời gian gửi lệnh tới MCC"))??;
        let resp = self.read_packet_with_timeout(hdr_secs, body_secs).await?;
        self.reply_id = resp.reply_id.wrapping_add(1);
        Ok(resp)
    }

    pub async fn get_option(&mut self, key: &str) -> Option<String> {
        let mut req = key.as_bytes().to_vec();
        req.push(0);
        let resp = self.send_command(CMD_OPTIONS_RRQ, &req).await.ok()?;
        if resp.command != CMD_ACK_OK {
            return None;
        }
        let text = String::from_utf8_lossy(&resp.payload)
            .trim_end_matches('\0')
            .to_string();
        if let Some((_, val)) = text.split_once('=') {
            let trimmed = val.trim().trim_end_matches('\0').trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
        None
    }

    pub async fn get_time(&mut self) -> Option<String> {
        let resp = self.send_command(CMD_GET_TIME, &[]).await.ok()?;
        if resp.command == CMD_ACK_OK && resp.payload.len() >= 4 {
            let ts = u32::from_le_bytes([
                resp.payload[0],
                resp.payload[1],
                resp.payload[2],
                resp.payload[3],
            ]);
            if let Some(dt) = decode_zk_time(ts) {
                return Some(dt.with_timezone(&Local).format("%d/%m/%Y %H:%M:%S").to_string());
            }
        }
        None
    }

    pub async fn get_firmware(&mut self) -> Option<String> {
        let resp = self.send_command(CMD_VERSION, &[]).await.ok()?;
        if resp.command == CMD_ACK_OK {
            let s = String::from_utf8_lossy(&resp.payload)
                .trim_end_matches('\0')
                .trim()
                .to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }

    pub async fn get_free_sizes(&mut self) -> Option<ZkFreeSizes> {
        let resp = self.send_command(CMD_GET_FREE_SIZES, &[]).await.ok()?;
        if resp.command != CMD_ACK_OK || resp.payload.len() < 48 {
            return None;
        }
        let read_i32 = |idx: usize| -> u64 {
            let off = idx * 4;
            if off + 4 <= resp.payload.len() {
                let v = i32::from_le_bytes([
                    resp.payload[off],
                    resp.payload[off + 1],
                    resp.payload[off + 2],
                    resp.payload[off + 3],
                ]);
                v.max(0) as u64
            } else {
                0
            }
        };
        let users = read_i32(4);
        let fingers = read_i32(6);
        let records = read_i32(8);
        let mut fingers_cap = read_i32(15);
        let mut users_cap = read_i32(16);
        let mut records_cap = read_i32(17);

        // Một số firmware ZKTeco dịch vị trí hoặc trả về giá trị nhỏ hơn số lượng thực tế ở index 17
        if records_cap < records {
            records_cap = [read_i32(16), read_i32(18), read_i32(19), read_i32(14)]
                .into_iter()
                .find(|&c| c >= records && c >= 1000)
                .unwrap_or(0);
        }
        if users_cap < users {
            users_cap = 0;
        }
        if fingers_cap < fingers {
            fingers_cap = 0;
        }

        Some(ZkFreeSizes {
            users,
            fingers,
            records,
            fingers_cap,
            users_cap,
            records_cap,
        })
    }

    pub async fn test_connection(&mut self, device: &DeviceDto) -> Result<DeviceTestResult> {
        let serial = self
            .get_option("~SerialNumber")
            .await
            .or_else(|| device.serial_number.clone());
        let mac = self
            .get_option("MAC")
            .await
            .or_else(|| device.mac_address.clone());
        let fw = self
            .get_firmware()
            .await
            .or_else(|| Some("ZKTeco TCP/4370".to_string()));

        Ok(DeviceTestResult {
            connected: true,
            serial_number: serial,
            mac_address: mac,
            firmware: fw,
            message: format!(
                "Kết nối TCP tới MCC '{}' ({}:{}) thành công",
                device.name, device.ip_address, device.port
            ),
        })
    }

    pub async fn get_device_info(&mut self, device: &DeviceDto) -> Result<DeviceInfoDto> {
        let serial = self
            .get_option("~SerialNumber")
            .await
            .or_else(|| device.serial_number.clone());
        let mac = self
            .get_option("MAC")
            .await
            .or_else(|| device.mac_address.clone());
        let model = match self.get_option("~DeviceName").await {
            Some(v) => v,
            None => self
                .get_option("~Platform")
                .await
                .unwrap_or_else(|| "ZKTeco Terminal".to_string()),
        };
        let screen = match self.get_option("~ScreenSize").await {
            Some(v) => v,
            None => self
                .get_option("ScreenSize")
                .await
                .unwrap_or_else(|| "TFT Color LCD".to_string()),
        };
        let fw = self.get_firmware().await;
        let device_time = self.get_time().await;
        let mut sizes = self.get_free_sizes().await.unwrap_or_default();

        if sizes.records_cap < sizes.records {
            if let Some(raw) = self.get_option("~MaxAttLogCount").await {
                if let Ok(v) = raw.parse::<u64>() {
                    let cap = if v > 0 && v < 1000 { v * 10_000 } else { v };
                    if cap >= sizes.records {
                        sizes.records_cap = cap;
                    }
                }
            }
        }
        if sizes.users_cap < sizes.users {
            if let Some(raw) = self.get_option("~MaxUserCount").await {
                if let Ok(v) = raw.parse::<u64>() {
                    let cap = if v > 0 && v < 500 { v * 100 } else { v };
                    if cap >= sizes.users {
                        sizes.users_cap = cap;
                    }
                }
            }
        }
        if sizes.fingers_cap < sizes.fingers {
            if let Some(raw) = self.get_option("~MaxFingerCount").await {
                if let Ok(v) = raw.parse::<u64>() {
                    let cap = if v > 0 && v < 500 { v * 100 } else { v };
                    if cap >= sizes.fingers {
                        sizes.fingers_cap = cap;
                    }
                }
            }
        }

        Ok(DeviceInfoDto {
            device_id: device.id.clone(),
            device_code: device.device_code.clone(),
            name: device.name.clone(),
            driver_type: device.driver_type.clone(),
            device_model: model,
            screen_info: screen,
            ip_address: device.ip_address.clone(),
            port: device.port,
            mac_address: mac,
            serial_number: serial,
            firmware: fw,
            user_count: sizes.users,
            user_capacity: sizes.users_cap,
            fingerprint_count: sizes.fingers,
            fingerprint_capacity: sizes.fingers_cap,
            attendance_log_count: sizes.records,
            attendance_log_capacity: sizes.records_cap,
            device_time,
            status: "online".to_string(),
        })
    }

    pub async fn sync_time(&mut self, target_time: DateTime<Utc>, device_name: &str) -> Result<String> {
        let encoded = encode_zk_time(target_time);
        let resp = self.send_command(CMD_SET_TIME, &encoded.to_le_bytes()).await?;
        if resp.command != CMD_ACK_OK {
            return Err(anyhow!(
                "MCC '{}' từ chối đồng bộ thời gian (mã lỗi: {})",
                device_name,
                resp.command
            ));
        }
        Ok(format!(
            "Đã đồng bộ giờ {} xuống ZKTeco '{}'",
            target_time.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S"),
            device_name
        ))
    }

    pub async fn reboot(&mut self, device_name: &str) -> Result<String> {
        let resp = self.send_command(CMD_RESTART, &[]).await?;
        if resp.command != CMD_ACK_OK {
            return Err(anyhow!(
                "MCC '{}' không phản hồi OK cho lệnh reboot (mã: {})",
                device_name,
                resp.command
            ));
        }
        Ok(format!("Đã gửi lệnh khởi động lại ZKTeco '{}'", device_name))
    }

    pub async fn clear_logs(&mut self, device_name: &str) -> Result<String> {
        let resp = self.send_command(CMD_CLEAR_ATTLOG, &[]).await?;
        if resp.command != CMD_ACK_OK {
            return Err(anyhow!(
                "MCC '{}' từ chối xóa log (mã: {})",
                device_name,
                resp.command
            ));
        }
        Ok(format!("Đã xóa toàn bộ log chấm công trên ZKTeco '{}'", device_name))
    }

    pub async fn clear_admins(&mut self, device_name: &str) -> Result<String> {
        let resp = self.send_command(CMD_CLEAR_ADMIN, &[]).await?;
        if resp.command != CMD_ACK_OK {
            return Err(anyhow!(
                "MCC '{}' từ chối xóa quyền quản lý (mã: {})",
                device_name,
                resp.command
            ));
        }
        Ok(format!("Đã xóa toàn bộ quyền quản lý (Admin) trên ZKTeco '{}'", device_name))
    }

    pub async fn pull_logs(
        &mut self,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<Vec<RawLogInput>> {
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let result = self.read_attlogs_internal(progress_tx, cancel_token).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        result
    }

    pub async fn pull_user_summaries(&mut self) -> Result<Vec<DeviceUserSummary>> {
        let (users_raw, fingers_raw) = self.pull_users_and_fingers_raw().await?;
        let fingers = parse_finger_records(&fingers_raw);
        let mut finger_counts = std::collections::HashMap::<u16, i64>::new();
        for f in fingers {
            *finger_counts.entry(f.uid).or_insert(0) += 1;
        }
        let mut out = Vec::new();
        for rec in split_72_byte_users(&users_raw) {
            if rec.len() < 72 {
                continue;
            }
            let uid = u16::from_le_bytes([rec[0], rec[1]]);
            let role = rec[2];
            let pw_end = rec[3..11]
                .iter()
                .position(|&b| b == 0 || b == 0xff)
                .unwrap_or(8);
            let password_str: String = rec[3..3 + pw_end]
                .iter()
                .filter(|b| b.is_ascii_graphic())
                .map(|&b| b as char)
                .collect();
            let password = if password_str.is_empty() { None } else { Some(password_str) };
            let name_end = rec[11..35].iter().position(|&b| b == 0).unwrap_or(24);
            let name = String::from_utf8_lossy(&rec[11..11 + name_end]).trim().to_string();
            let card_num = u32::from_le_bytes([rec[35], rec[36], rec[37], rec[38]]);
            let id_end = rec[48..57].iter().position(|&b| b == 0).unwrap_or(9);
            let enroll_id = std::str::from_utf8(&rec[48..48 + id_end])
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(uid as i64);

            out.push(DeviceUserSummary {
                enroll_id,
                name: if name.is_empty() { format!("User #{}", enroll_id) } else { name },
                password,
                card_number: if card_num > 0 { Some(card_num.to_string()) } else { None },
                fingerprint_count: *finger_counts.get(&uid).unwrap_or(&0),
                privilege: if role >= 14 { "admin" } else { "user" }.to_string(),
            });
        }
        Ok(out)
    }

    pub async fn push_employee_records(&mut self, employees: &[shared_types::EmployeeDto]) -> Result<u64> {
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let mut ok_count = 0u64;
        for emp in employees {
            let device_name = emp
                .mcc_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&emp.full_name);
            let rec = encode_72_byte_user(
                emp.enroll_id,
                device_name,
                emp.card_number.as_deref(),
                emp.mcc_password.as_deref(),
            );
            if let Ok(resp) = self.send_command(CMD_USER_WRQ, &rec).await {
                if resp.command == CMD_ACK_OK {
                    ok_count += 1;
                }
            }
        }
        let _ = self.send_command(CMD_REFRESHDATA, &[]).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        Ok(ok_count)
    }

    pub async fn delete_users_by_enroll_ids(&mut self, enroll_ids: &[i64]) -> Result<u64> {
        let (users_raw, _) = self.pull_users_and_fingers_raw().await?;
        let mut enroll_to_uid = std::collections::HashMap::<i64, u16>::new();
        for rec in split_72_byte_users(&users_raw) {
            if rec.len() < 72 {
                continue;
            }
            let uid = u16::from_le_bytes([rec[0], rec[1]]);
            let id_end = rec[48..57].iter().position(|&b| b == 0).unwrap_or(9);
            let eid = std::str::from_utf8(&rec[48..48 + id_end])
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(uid as i64);
            enroll_to_uid.insert(eid, uid);
        }

        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let mut deleted = 0u64;
        for eid in enroll_ids {
            let uid = enroll_to_uid
                .get(eid)
                .copied()
                .unwrap_or_else(|| (*eid).clamp(1, u16::MAX as i64) as u16);
            if let Ok(resp) = self.send_command(CMD_DELETE_USER, &uid.to_le_bytes()).await {
                if resp.command == CMD_ACK_OK {
                    deleted += 1;
                }
            }
        }
        let _ = self.send_command(CMD_REFRESHDATA, &[]).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        Ok(deleted)
    }

    pub async fn pull_users_and_fingers_raw(&mut self) -> Result<(Vec<u8>, Vec<u8>)> {
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;
        let (tx, _rx) = mpsc::channel(16);
        let cancel = CancellationToken::new();
        let users_res = self
            .read_fct_bytes(FCT_USER, CMD_USERTEMP_RRQ, &[FCT_USER], &tx, &cancel)
            .await;
        let fingers_res = self
            .read_fct_bytes(FCT_FINGERTMP, CMD_USERTEMP_RRQ, &[FCT_FINGERTMP], &tx, &cancel)
            .await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
        Ok((users_res.unwrap_or_default(), fingers_res.unwrap_or_default()))
    }

    pub async fn push_users_and_fingers(
        &mut self,
        users: &[Vec<u8>],
        fingers: &[ZkFingerRecord],
        overwrite: bool,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<PushUsersResult> {
        let _ = self.send_command(CMD_DISABLEDEVICE, &[]).await;

        let mut existing_uids = std::collections::HashSet::<u16>::new();
        if !overwrite {
            let (tx, _rx) = mpsc::channel(4);
            let dummy_cancel = CancellationToken::new();
            if let Ok(raw_users) = self
                .read_fct_bytes(FCT_USER, CMD_USERTEMP_RRQ, &[FCT_USER], &tx, &dummy_cancel)
                .await
            {
                for rec in split_72_byte_users(&raw_users) {
                    if rec.len() >= 2 {
                        existing_uids.insert(u16::from_le_bytes([rec[0], rec[1]]));
                    }
                }
            }
        }

        let total_users = users.len() as u64;
        let mut added_users = 0u64;
        let mut skipped_users = 0u64;
        let mut pushed_fingers = 0u64;
        let mut errors = 0u64;
        let mut pushed_uids = std::collections::HashSet::<u16>::new();

        for (idx, urec) in users.iter().enumerate() {
            if cancel_token.is_cancelled() {
                let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
                return Err(anyhow!("Tác vụ đồng bộ ngược đã bị hủy bởi người dùng"));
            }
            if urec.len() != 72 {
                errors += 1;
                continue;
            }
            let uid = u16::from_le_bytes([urec[0], urec[1]]);
            if !overwrite && existing_uids.contains(&uid) {
                skipped_users += 1;
            } else {
                match self.send_command(CMD_USER_WRQ, urec).await {
                    Ok(resp) if resp.command == CMD_ACK_OK => {
                        added_users += 1;
                        pushed_uids.insert(uid);
                    }
                    _ => {
                        errors += 1;
                    }
                }
            }
            let _ = progress_tx
                .send(PullProgress {
                    current: (idx + 1) as u64,
                    total: total_users.max(1),
                })
                .await;
        }

        for f in fingers {
            if cancel_token.is_cancelled() {
                let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;
                return Err(anyhow!("Tác vụ đồng bộ ngược đã bị hủy bởi người dùng"));
            }
            if !overwrite && !pushed_uids.contains(&f.uid) {
                continue;
            }
            let mut payload = Vec::with_capacity(6 + f.template.len());
            payload.extend_from_slice(&f.uid.to_le_bytes());
            payload.push(f.fid);
            payload.push(f.valid);
            payload.extend_from_slice(&(f.template.len() as u16).to_le_bytes());
            payload.extend_from_slice(&f.template);

            let prep = self
                .send_command(CMD_PREPARE_DATA, &(payload.len() as u32).to_le_bytes())
                .await;
            let sent = if let Ok(p) = prep {
                if p.command == CMD_ACK_OK {
                    let _ = self.send_command(CMD_DATA, &payload).await;
                    let mut wrq = [0u8; 6];
                    wrq[0..2].copy_from_slice(&f.uid.to_le_bytes());
                    wrq[2] = f.fid;
                    wrq[3] = f.valid;
                    wrq[4..6].copy_from_slice(&(f.template.len() as u16).to_le_bytes());
                    let r = self.send_command(CMD_USERTEMP_WRQ, &wrq).await;
                    let _ = self.send_command(CMD_FREE_DATA, &[]).await;
                    matches!(r, Ok(pkt) if pkt.command == CMD_ACK_OK)
                } else {
                    false
                }
            } else {
                false
            };
            if sent {
                pushed_fingers += 1;
            } else {
                errors += 1;
            }
        }

        let _ = self.send_command(CMD_REFRESHDATA, &[]).await;
        let _ = self.send_command(CMD_ENABLEDEVICE, &[]).await;

        Ok(PushUsersResult {
            total_users,
            added_users,
            skipped_users,
            pushed_fingers,
            errors,
        })
    }

    async fn read_attlogs_internal(
        &mut self,
        progress_tx: mpsc::Sender<PullProgress>,
        cancel_token: CancellationToken,
    ) -> Result<Vec<RawLogInput>> {
        let raw_data = self
            .read_fct_bytes(FCT_ATTLOG, CMD_ATTLOG_RRQ, &[], &progress_tx, &cancel_token)
            .await?;

        let logs = parse_attlog_bytes(&raw_data);
        if !raw_data.is_empty() && logs.is_empty() {
            let preview: String = raw_data
                .iter()
                .take(16)
                .map(|b| format!("{:02x}", b))
                .collect::<Vec<_>>()
                .join(" ");
            tracing::error!(
                raw_len = raw_data.len(),
                preview = %preview,
                "Đọc được {} bytes attlog nhưng không parse được bản ghi nào",
                raw_data.len()
            );
            return Err(anyhow!(
                "Đọc được {} bytes dữ liệu chấm công từ MCC nhưng không phân tích được bản ghi hợp lệ (preview: {})",
                raw_data.len(),
                preview
            ));
        }
        let total = logs.len() as u64;
        let _ = progress_tx.try_send(PullProgress { current: total, total });
        Ok(logs)
    }

    async fn read_fct_bytes(
        &mut self,
        fct: u8,
        fallback_cmd: u16,
        fallback_data: &[u8],
        progress_tx: &mpsc::Sender<PullProgress>,
        cancel_token: &CancellationToken,
    ) -> Result<Vec<u8>> {
        let mut req = [0u8; 11];
        req[0] = 1;
        req[1] = fct;
        let resp = self.send_command_with_timeout(CMD_DATA_WRRQ, &req, 30, 60).await?;

        if resp.command == CMD_DATA {
            return Ok(resp.payload);
        }
        if resp.command == CMD_ACK_OK || resp.command == CMD_PREPARE_DATA {
            let total_size = if resp.payload.len() >= 4 {
                u32::from_le_bytes([
                    resp.payload[0],
                    resp.payload[1],
                    resp.payload[2],
                    resp.payload[3],
                ]) as usize
            } else {
                0
            };

            if resp.command == CMD_ACK_OK && total_size == 0 {
                return self
                    .read_fct_legacy(fallback_cmd, fallback_data, progress_tx, cancel_token)
                    .await;
            }

            let mut buf = Vec::with_capacity(total_size);
            let chunk_size: u32 = 1024 * 32;
            let mut offset: u32 = 0;

            while (offset as usize) < total_size {
                if cancel_token.is_cancelled() {
                    let _ = self.send_command(CMD_FREE_DATA, &[]).await;
                    return Err(anyhow!("Tác vụ đã bị hủy bởi người dùng"));
                }
                let rem = (total_size as u32).saturating_sub(offset).min(chunk_size);
                let mut creq = [0u8; 8];
                creq[0..4].copy_from_slice(&offset.to_le_bytes());
                creq[4..8].copy_from_slice(&rem.to_le_bytes());

                let chunk_resp = self
                    .send_command_with_timeout(CMD_DATA_RDY, &creq, 20, 60)
                    .await?;
                if chunk_resp.command == CMD_DATA || chunk_resp.command == CMD_ACK_DATA {
                    if chunk_resp.payload.is_empty() {
                        tracing::error!(fct, offset, total_size, "MCC trả về chunk rỗng khi đọc dữ liệu");
                        break;
                    }
                    buf.extend_from_slice(&chunk_resp.payload);
                    offset += chunk_resp.payload.len() as u32;
                } else if chunk_resp.command == CMD_PREPARE_DATA {
                    let data_pkt = self.read_packet_with_timeout(20, 60).await?;
                    if data_pkt.payload.is_empty() {
                        tracing::error!(fct, offset, total_size, "MCC trả về CMD_DATA rỗng sau CMD_PREPARE_DATA");
                        break;
                    }
                    buf.extend_from_slice(&data_pkt.payload);
                    offset += data_pkt.payload.len() as u32;
                    // Một số firmware ZKTeco gửi thêm gói CMD_ACK_OK kết thúc mỗi chunk CMD_PREPARE_DATA
                    let _ = timeout(StdDuration::from_millis(300), self.read_packet()).await;
                } else {
                    tracing::error!(
                        fct,
                        offset,
                        total_size,
                        cmd = chunk_resp.command,
                        "MCC trả về mã lệnh không mong đợi khi đọc chunk dữ liệu"
                    );
                    let _ = self.send_command(CMD_FREE_DATA, &[]).await;
                    return Err(anyhow!(
                        "MCC trả về mã không mong đợi ({}) tại offset {}/{} bytes",
                        chunk_resp.command,
                        offset,
                        total_size
                    ));
                }

                let _ = progress_tx.try_send(PullProgress {
                    current: (buf.len() / 40) as u64,
                    total: (total_size / 40).max(1) as u64,
                });
            }
            let _ = self.send_command(CMD_FREE_DATA, &[]).await;
            if buf.len() < total_size {
                tracing::error!(
                    fct,
                    read_bytes = buf.len(),
                    total_size,
                    "Đọc dữ liệu từ MCC bị thiếu ({}/{} bytes)",
                    buf.len(),
                    total_size
                );
                return Err(anyhow!(
                    "Đọc dữ liệu từ MCC bị gián đoạn ({}/{} bytes)",
                    buf.len(),
                    total_size
                ));
            }
            return Ok(buf);
        }

        // Fallback cho firmware không hỗ trợ CMD_DATA_WRRQ (vd mã 4989/2001)
        self.read_fct_legacy(fallback_cmd, fallback_data, progress_tx, cancel_token)
            .await
    }

    async fn read_fct_legacy(
        &mut self,
        cmd: u16,
        data: &[u8],
        progress_tx: &mpsc::Sender<PullProgress>,
        cancel_token: &CancellationToken,
    ) -> Result<Vec<u8>> {
        let leg = self.send_command_with_timeout(cmd, data, 30, 60).await?;
        if leg.command == CMD_DATA {
            return Ok(leg.payload);
        }
        if leg.command == CMD_ACK_OK && leg.payload.is_empty() {
            return Ok(Vec::new());
        }
        if leg.command == CMD_PREPARE_DATA {
            let total_size = if leg.payload.len() >= 4 {
                u32::from_le_bytes([leg.payload[0], leg.payload[1], leg.payload[2], leg.payload[3]]) as usize
            } else {
                0
            };
            let mut buf = Vec::with_capacity(total_size);
            loop {
                if cancel_token.is_cancelled() {
                    return Err(anyhow!("Tác vụ đã bị hủy bởi người dùng"));
                }
                let pkt = self.read_packet_with_timeout(20, 60).await?;
                if pkt.command == CMD_DATA || pkt.command == CMD_ACK_DATA {
                    buf.extend_from_slice(&pkt.payload);
                    let _ = progress_tx.try_send(PullProgress {
                        current: (buf.len() / 40) as u64,
                        total: (total_size / 40).max(1) as u64,
                    });
                    if total_size > 0 && buf.len() >= total_size {
                        let _ = timeout(StdDuration::from_millis(200), self.read_packet()).await;
                        break;
                    }
                } else if pkt.command == CMD_ACK_OK {
                    break;
                } else {
                    break;
                }
            }
            return Ok(buf);
        }
        Err(anyhow!(
            "MCC trả về mã không mong đợi khi đọc dữ liệu (cmd {}): {}",
            cmd,
            leg.command
        ))
    }

    pub async fn close(mut self) {
        let _ = self.send_command(CMD_EXIT, &[]).await;
    }
}

#[derive(Default)]
pub struct ZkFreeSizes {
    pub users: u64,
    pub fingers: u64,
    pub records: u64,
    pub users_cap: u64,
    pub fingers_cap: u64,
    pub records_cap: u64,
}

#[derive(Debug, Clone)]
pub struct DeviceUserSummary {
    pub enroll_id: i64,
    pub name: String,
    pub password: Option<String>,
    pub card_number: Option<String>,
    pub fingerprint_count: i64,
    pub privilege: String,
}

pub fn encode_72_byte_user(
    enroll_id: i64,
    name: &str,
    card_number: Option<&str>,
    password: Option<&str>,
) -> Vec<u8> {
    let mut rec = vec![0u8; 72];
    let uid = enroll_id.clamp(1, u16::MAX as i64) as u16;
    rec[0..2].copy_from_slice(&uid.to_le_bytes());
    if let Some(pw) = password.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = pw.as_bytes();
        let plen = pb.len().min(8);
        rec[3..3 + plen].copy_from_slice(&pb[..plen]);
    }
    let nb = name.as_bytes();
    let nlen = nb.len().min(24);
    rec[11..11 + nlen].copy_from_slice(&nb[..nlen]);
    if let Some(card) = card_number.and_then(|s| s.trim().parse::<u32>().ok()) {
        rec[35..39].copy_from_slice(&card.to_le_bytes());
    }
    let id_str = enroll_id.to_string();
    let ib = id_str.as_bytes();
    let ilen = ib.len().min(9);
    rec[48..48 + ilen].copy_from_slice(&ib[..ilen]);
    rec
}

#[derive(Debug, Clone)]
pub struct ZkFingerRecord {
    pub uid: u16,
    pub fid: u8,
    pub valid: u8,
    pub template: Vec<u8>,
}

pub fn split_72_byte_users(raw: &[u8]) -> Vec<Vec<u8>> {
    if raw.is_empty() {
        return Vec::new();
    }
    let data = if raw.len() >= 76 && (raw.len() - 4) % 72 == 0 {
        &raw[4..]
    } else {
        raw
    };
    if data.len() % 72 != 0 {
        return Vec::new();
    }
    data.chunks_exact(72).map(|c| c.to_vec()).collect()
}

pub fn parse_finger_records(raw: &[u8]) -> Vec<ZkFingerRecord> {
    if raw.len() < 6 {
        return Vec::new();
    }
    let data = if raw.len() >= 10 {
        let declared = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        if declared == raw.len() - 4 {
            &raw[4..]
        } else {
            raw
        }
    } else {
        raw
    };

    let mut out = Vec::new();
    let mut off = 0usize;
    while off + 6 <= data.len() {
        let size = u16::from_le_bytes([data[off], data[off + 1]]) as usize;
        if size < 6 || off + size > data.len() {
            break;
        }
        let uid = u16::from_le_bytes([data[off + 2], data[off + 3]]);
        let fid = data[off + 4];
        let valid = data[off + 5];
        let template = data[off + 6..off + size].to_vec();
        out.push(ZkFingerRecord {
            uid,
            fid,
            valid,
            template,
        });
        off += size;
    }
    out
}

/// Giải mã file `*_user_finger.dat` do hệ thống xuất ra.
pub fn parse_user_finger_dat(raw: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<ZkFingerRecord>)> {
    let nl = raw
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| anyhow!("File user_finger.dat không có header hợp lệ"))?;
    let header = std::str::from_utf8(&raw[..nl])
        .map_err(|_| anyhow!("Header user_finger.dat không phải UTF-8"))?;
    if !header.starts_with("ZK_USER_FINGER_DAT_V1") {
        return Err(anyhow!("Định dạng header user_finger.dat không được hỗ trợ"));
    }

    let mut users_bytes: usize = 0;
    let mut fingers_bytes: usize = 0;
    for part in header.split('|') {
        if let Some(v) = part.strip_prefix("USERS_BYTES=") {
            users_bytes = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = part.strip_prefix("FINGERS_BYTES=") {
            fingers_bytes = v.trim().parse().unwrap_or(0);
        }
    }

    let body = &raw[nl + 1..];
    if body.len() < users_bytes + fingers_bytes {
        return Err(anyhow!("Kích thước payload user_finger.dat bị thiếu hoặc hỏng"));
    }
    let users = split_72_byte_users(&body[..users_bytes]);
    let fingers = parse_finger_records(&body[users_bytes..users_bytes + fingers_bytes]);
    Ok((users, fingers))
}

/// Tạo payload mẫu 72-byte user + finger cho Mock MCC.
pub fn build_mock_user_finger_dat(device_code: &str) -> Vec<u8> {
    let mut users_raw = Vec::new();
    let mut fingers_raw = Vec::new();
    for uid in 1u16..=5 {
        let mut u = [0u8; 72];
        u[0..2].copy_from_slice(&uid.to_le_bytes());
        let name = format!("Nhan vien {}", uid);
        let nb = name.as_bytes();
        u[11..11 + nb.len().min(24)].copy_from_slice(&nb[..nb.len().min(24)]);
        let id_str = uid.to_string();
        u[48..48 + id_str.len()].copy_from_slice(id_str.as_bytes());
        users_raw.extend_from_slice(&u);

        let tpl = vec![0xAAu8; 24];
        let rec_len = (6 + tpl.len()) as u16;
        fingers_raw.extend_from_slice(&rec_len.to_le_bytes());
        fingers_raw.extend_from_slice(&uid.to_le_bytes());
        fingers_raw.push(0); // fid 0
        fingers_raw.push(1); // valid
        fingers_raw.extend_from_slice(&tpl);
    }

    let mut out = Vec::new();
    let header = format!(
        "ZK_USER_FINGER_DAT_V1|DEVICE={}|USERS_BYTES={}|FINGERS_BYTES={}|TIME={}\n",
        device_code,
        users_raw.len(),
        fingers_raw.len(),
        Utc::now().to_rfc3339()
    );
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&users_raw);
    out.extend_from_slice(&fingers_raw);
    out
}

pub fn parse_attlog_bytes(raw: &[u8]) -> Vec<RawLogInput> {
    if raw.len() < 40 {
        return Vec::new();
    }
    // 4 byte đầu có thể là tổng kích thước nếu đi qua CMD_PREPARE_DATA
    let declared = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let data = if declared == raw.len() - 4 || (raw.len() >= 44 && (raw.len() - 4) % 40 == 0) {
        &raw[4..]
    } else {
        raw
    };

    let mut logs = Vec::new();
    for rec in data.chunks_exact(40) {
        let user_bytes = &rec[2..26];
        let end = user_bytes.iter().position(|&b| b == 0).unwrap_or(user_bytes.len());
        let enroll_id: i64 = std::str::from_utf8(&user_bytes[..end])
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or_else(|| u16::from_le_bytes([rec[0], rec[1]]) as i64);
        let verify_code = rec[26];
        let ts = u32::from_le_bytes([rec[27], rec[28], rec[29], rec[30]]);
        let punch_state = rec[31] as i64;

        if let Some(dt) = decode_zk_time(ts) {
            logs.push(RawLogInput {
                enroll_id,
                punch_time: dt.to_rfc3339(),
                verify_mode: map_verify_mode(verify_code).to_string(),
                in_out_state: Some(punch_state),
            });
        }
    }
    logs
}

fn map_verify_mode(code: u8) -> &'static str {
    match code {
        0 => "password",
        1 => "fingerprint",
        2 => "card",
        15 => "face",
        _ => "fingerprint",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zkteco_checksum_and_packet() {
        let pkt = build_tcp_packet(CMD_CONNECT, 0, 0, &[]);
        assert_eq!(&pkt[0..4], &TCP_MAGIC);
        assert_eq!(u32::from_le_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]), 8);
        assert_eq!(u16::from_le_bytes([pkt[8], pkt[9]]), CMD_CONNECT);
    }

    #[test]
    fn test_zkteco_time_roundtrip() {
        let now = Utc::now();
        let encoded = encode_zk_time(now);
        let decoded = decode_zk_time(encoded).unwrap();
        assert!((now.timestamp() - decoded.timestamp()).abs() <= 1);
    }

    #[test]
    fn test_parse_attlog_40_bytes() {
        let mut rec = [0u8; 40];
        rec[0..2].copy_from_slice(&1u16.to_le_bytes());
        rec[2..5].copy_from_slice(b"105");
        rec[26] = 1; // fingerprint
        let ts = encode_zk_time(Utc::now());
        rec[27..31].copy_from_slice(&ts.to_le_bytes());
        rec[31] = 0; // check-in

        let logs = parse_attlog_bytes(&rec);
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].enroll_id, 105);
        assert_eq!(logs[0].verify_mode, "fingerprint");
        assert_eq!(logs[0].in_out_state, Some(0));
    }

    #[test]
    fn test_parse_mock_user_finger_dat_roundtrip() {
        let dat = build_mock_user_finger_dat("MCC-TEST");
        let (users, fingers) = parse_user_finger_dat(&dat).unwrap();
        assert_eq!(users.len(), 5);
        assert_eq!(fingers.len(), 5);
        assert_eq!(fingers[0].uid, 1);
    }

    #[test]
    fn test_encode_72_byte_user_with_password() {
        let rec = encode_72_byte_user(42, "Nguyen Van A", Some("12345"), Some("987654"));
        assert_eq!(rec.len(), 72);
        assert_eq!(&rec[3..9], b"987654");
        assert_eq!(&rec[9..11], &[0, 0]);
    }
}
