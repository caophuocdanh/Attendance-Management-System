# 09. MVP Roadmap — Kế hoạch Phát triển & Bảo trì

## 9.1. Lộ trình Phát triển (4 Phases)

### Phase 1: Khung Hệ thống, Bảo mật & Bố cục 3 Cột (Tuần 1 - 2)
- **Backend**: Khởi tạo Cargo Workspace (`server-core`, `db-layer`), migrations kép SQLite & PostgreSQL, Auth JWT + Argon2id + RBAC + Rate Limiter (chống DDoS & ghi Login/DDoS Log).
- **Desktop**: Khung Tauri v2 + Server Control Panel (Start/Stop Axum, Port, DB Config, System Tray, Autostart, Đổi mật khẩu Admin).
- **Frontend**: Khung Webapp React + Vite + TailwindCSS với **Bố cục 3 cột 15% - 65% - 20%**, Light/Dark Mode, Color Picker, Toast & Notification Center, Kênh SSE `/api/v1/events`.
- **Definition of Done (DoD)**: Cài được app Tauri, mở Webapp từ trình duyệt khác trong LAN, đăng nhập Admin/HR thành công và thấy đúng phân quyền Log.

### Phase 2: Nhân sự, Phòng ban & Tích hợp Máy chấm công (Tuần 3 - 4)
- **Backend**: `DeviceDriver` trait + Driver ZKTeco (TCP 4370 / ADMS Push) + Hikvision ISAPI + Import USB/Excel.
- **Nghiệp vụ**: CRUD Phòng ban (phẳng), Quản lý Nhân viên (Drawer 4 Tab, Bulk Actions), Đồng bộ 2 chiều với MCC (xử lý xung đột Enroll ID), **Thùng rác & Xóa hẳn trên MCC**, Đồng bộ giờ thực ± phút.
- **Realtime**: Progress Widget đếm số lượng tải nhân viên/tải công + nút Hủy + Bảng tóm tắt kết quả.
- **DoD**: Kết nối được MCC thật (hoặc mock), tải nhân viên & đẩy nhân viên 2 chiều, xóa mềm -> xóa trên MCC hoạt động chính xác.

### Phase 3: Động cơ Tính công, Dashboard & Báo cáo (Tuần 5 - 6)
- **Backend**: `attendance-engine` (Debounce, Ca hành chính, Ca linh hoạt, Ca đêm qua 0h, Đi muộn/Về sớm, Làm tròn, OT ngày thường/cuối tuần/lễ, Phép năm, Chốt công tháng).
- **Frontend**: Dashboard (KPI, Live Feed, Biểu đồ, `[time] error` Log), Màn hình Dữ liệu thô & Bảng công, Sửa công thủ công (bắt buộc Lý do -> Audit Log), Virtualized Table cho Bảng công ma trận 31 ngày.
- **Báo cáo**: Xuất Excel (`.xlsx`) & PDF gắn Logo/Thông tin công ty.
- **DoD**: Tính công chính xác cho ca đêm qua ngày và ca hành chính; xuất được file Excel bảng công 31 ngày đúng định dạng.

### Phase 4: Sao lưu `.dat`/DB, Tự động hóa & Đóng gói Release (Tuần 7 - 8)
- **Tính năng**: Backup/Restore DB (`.zip/.bak`) + Retention Policy; **Sao lưu file `.dat` gốc từ MCC** dùng cho USB; Tokio Cron Scheduler (Auto Sync, Auto Calc, Auto Backup, Log Retention).
- **Đóng gói & Bảo trì**: Nhúng Webapp qua `rust-embed`, build bộ cài `.exe`/`.msi`, kiểm thử toàn diện theo `10-test-plan.md`, viết `CHANGELOG.md` v1.0.0.
- **DoD**: Chạy ổn định liên tục 72 giờ ở System Tray, vượt qua toàn bộ Test Cases trọng yếu.

---

## 9.2. Quản lý Phiên bản, Changelog & Quy trình Bảo trì

### 1. Quy ước Phiên bản (Semantic Versioning)
Áp dụng chuẩn `MAJOR.MINOR.PATCH` (VD: `1.0.0`):
- `MAJOR`: Thay đổi kiến trúc lớn hoặc phá vỡ tương thích API/DB.
- `MINOR`: Thêm tính năng mới (VD: thêm driver hãng MCC mới, mẫu báo cáo mới).
- `PATCH`: Vá lỗi, tối ưu hiệu năng, cập nhật bảo mật.

### 2. Quy trình Cập nhật & Di trú Dữ liệu An toàn
1. Trước khi ứng dụng phiên bản mới chạy SQLx Migration, hệ thống **tự động sao lưu** DB hiện tại thành file `pre_upgrade_vX.Y.Z.zip`.
2. Chạy migration tương ứng với `db_type` (`sqlite` hoặc `postgres`).
3. Hỗ trợ cập nhật offline qua file `.exe`/`.msi` trên mạng LAN (do máy chủ doanh nghiệp có thể không mở Internet).

### 3. Mẫu `CHANGELOG.md` (Keep a Changelog)
```markdown
# Changelog

## [1.0.0] - 2026-XX-XX
### Added
- Ra mắt phiên bản All-in-One Tauri Desktop Control Panel + Axum REST API + React Webapp (15-65-20).
- Hỗ trợ đồng bộ 2 chiều ZKTeco/Hikvision, tính công ca đêm, sao lưu DB & file .dat USB.
- Hệ thống Log bảo mật (Login, DDoS) và phân quyền Admin/HR.
```
