# 04. System Architecture — Kiến trúc Hệ thống

## 4.1. Sơ đồ Kiến trúc Tổng thể

Ứng dụng được thiết kế theo mô hình **All-in-One Desktop Server + Embedded Webapp**:

```mermaid
flowchart TB
    subgraph ClientSide ["Trình duyệt trên Mạng LAN (Admin / HR / Manager)"]
        Browser["Webapp React + TypeScript (Bố cục 15-65-20)"]
    end

    subgraph DesktopApp ["Ứng dụng Desktop Rust (Tauri v2 - Chạy ngầm System Tray)"]
        TauriUI["Server Control Panel UI (Start/Stop, Port, DB, Tray, Autostart, Đổi Pass Admin)"]
        
        subgraph AxumServer ["Axum Embedded Server (Tokio Async Runtime)"]
            Static["Static Webapp Assets (rust-embed)"]
            Security["Security Layer: Rate Limiter (Anti-DDoS) + JWT + RBAC Middleware"]
            RestAPI["Full REST API (/api/v1/*)"]
            SSE["Realtime Event Bus (WebSocket / SSE /api/v1/events)"]
            ADMS["ADMS Push Receiver (Nhận log đẩy từ MCC)"]
        end

        subgraph CoreEngine ["Core Services & Background Workers"]
            Scheduler["Tokio Cron Scheduler (Auto Sync MCC, Auto Calc, Auto Backup, Log Retention)"]
            AttEngine["Attendance Calculation Engine (Debounce, Ca đêm, OT, Phép)"]
            DriverPool["DeviceDriver Trait Layer (ZKTeco TCP/ADMS | Hikvision ISAPI | USB/Excel)"]
        end

        subgraph DataLayer ["Data Access Layer (SQLx Dual-DB)"]
            SQLite[("SQLite (Mặc định Local)")]
            Postgres[("PostgreSQL (Mở rộng / Server rời)")]
        end
    end

    subgraph Hardware ["Thiết bị Chấm công Mạng LAN"]
        ZK["Máy chấm công ZKTeco (TCP 4370 / HTTP ADMS)"]
        Hik["Máy chấm công Hikvision / Dahua (ISAPI)"]
    end

    Browser <-->|"HTTP REST & SSE/WS"| Security
    Security --> RestAPI
    Browser -->|"Static HTML/JS/CSS"| Static
    TauriUI <-->|"Tauri IPC Commands"| AxumServer
    RestAPI --> CoreEngine
    ADMS --> CoreEngine
    Scheduler --> CoreEngine
    CoreEngine --> DataLayer
    DriverPool <-->|"TCP / HTTP LAN"| ZK
    DriverPool <-->|"HTTP ISAPI LAN"| Hik
```

---

## 4.2. Kiến trúc Hỗ trợ Kép Database (SQLite & PostgreSQL)
Để chạy được ngay trên máy đơn (SQLite) mà vẫn sẵn sàng nâng cấp lên PostgreSQL khi doanh nghiệp mở rộng:
- Sử dụng **SQLx** kết hợp **Repository Pattern** (`trait EmployeeRepo`, `trait AttendanceRepo`, `trait DeviceRepo`...).
- Tách biệt thư mục migration: `migrations/sqlite/` và `migrations/postgres/`.
- Các câu truy vấn dùng chuẩn ANSI SQL tối đa; những điểm khác biệt cú pháp (như `RETURNING`, `UPSERT`, `DATETIME`) được đóng gói trong module `db::dialect` hoặc compile-time/runtime repository implementation.

---

## 4.3. Kiến trúc Plugin Thiết bị (`DeviceDriver` Trait)
Mọi giao tiếp với phần cứng máy chấm công được trừu tượng hóa qua trait `DeviceDriver` bất đồng bộ (`async_trait`):
- `test_connection(&self, config) -> Result<DeviceInfo>` (lấy SN, Firmware, MAC, dung lượng).
- `sync_time(&self, config, target_time_with_offset) -> Result<()>` (đồng bộ giờ thực ± phút).
- `pull_logs(&self, config, range, progress_tx) -> Result<Vec<RawLogRecord>>` (có `CancellationToken` để hủy giữa chừng và `mpsc::Sender` báo tiến trình).
- `push_employees(&self, config, employees, conflict_policy, progress_tx) -> Result<SyncSummary>`.
- `pull_employees(&self, config, progress_tx) -> Result<Vec<DeviceEmployee>>`.
- `delete_employees(&self, config, enroll_ids, progress_tx) -> Result<SyncSummary>`.
- `backup_raw_dat(&self, config, output_dir) -> Result<BackupArtifact>` (xuất file `.dat` gốc dùng cho USB).
- `reboot(&self, config) -> Result<()>` / `clear_logs(&self, config) -> Result<()>`.

---

## 4.4. Kiến trúc Bảo mật & Giám sát

1. **Xác thực & Phân quyền**:
   - Mật khẩu lưu dạng **Argon2id** hash + salt ngẫu nhiên.
   - **JWT Access Token** (ngắn hạn, vd 30 phút) + **Refresh Token** (dài hạn, lưu hash trong DB để có thể thu hồi).
   - RBAC Middleware kiểm tra `Role` (`Admin`, `HR`, `Manager`) trên từng route API.
2. **Chống DDoS & Brute-force**:
   - Tích hợp `tower_governor` (Token Bucket Rate Limiter theo IP).
   - Khi phát hiện vượt ngưỡng (nghi ngờ DDoS hoặc Brute-force `/auth/login`), tự động ghi bản ghi vào bảng `system_logs` (`category = 'ddos'`) kèm IP, endpoint, số lượng request và bắn cảnh báo cho Admin.
3. **Audit & Security Logging**:
   - Mọi thao tác đăng nhập, sửa công thủ công, xóa nhân viên trên MCC, thay đổi cài đặt hệ thống đều được ghi log bất biến.
   - Cơ chế **Log Retention Worker** chạy hàng ngày dọn dẹp log quá hạn theo số ngày do **Admin** cấu hình.

---

## 4.5. Kiến trúc Build, Triển khai & Cập nhật Phiên bản

### Quy trình Build All-in-One
1. Build Frontend React: `pnpm --filter web-admin build` -> xuất ra `apps/web-admin/dist/`.
2. Rust crate `server-core` dùng `rust-embed` đóng gói toàn bộ `dist/` vào binary.
3. Build Tauri Desktop (`cargo tauri build`) -> tạo file cài đặt `.exe` / `.msi` (Windows) hoặc `.AppImage` / `.deb` (Linux).

### Triển khai & Giám sát trên Mạng LAN
- Máy chủ cài 1 file `.exe`, mở cổng Firewall (VD: TCP `8080`), bật tùy chọn **Autostart cùng Windows** và **Minimize to Tray**.
- Endpoint `/api/v1/health` trả về trạng thái Server, kết nối DB, số lượng MCC Online/Offline và dung lượng đĩa.
- Khi ứng dụng chạy ngầm gặp lỗi nghiêm trọng (mất DB, MCC offline hàng loạt), Tauri gửi **OS Native Notification** ngay trên màn hình máy chủ.

### Quản lý Phiên bản & Bảo trì
- Tuân thủ **Semantic Versioning (`MAJOR.MINOR.PATCH`)**.
- **An toàn nâng cấp (Safe Migration)**: Trước khi chạy SQLx migration của phiên bản mới, ứng dụng tự động tạo 1 bản sao lưu DB (`pre_upgrade_vX.Y.Z.zip`); nếu migration lỗi sẽ tự rollback.
- Ghi nhận thay đổi theo chuẩn `CHANGELOG.md` (Keep a Changelog).
