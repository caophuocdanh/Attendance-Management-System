# Phần mềm Chấm công (Attendance Management System)

Hệ thống quản lý chấm công tập trung trên mạng LAN theo kiến trúc **All-in-One**:
- **Desktop Server Control Panel**: Rust + **Tauri v2** (giao diện WinForms Windows 10, System Tray 24/7, Autostart, cấu hình Port & DB, khôi phục mật khẩu Admin).
- **Backend & Full REST API**: **Axum + Tokio + SQLx** (hỗ trợ kép **SQLite** & **PostgreSQL**, JWT/RBAC, Anti-DDoS Rate Limiter, SSE Realtime `/api/v1/events`, `rust-embed`).
- **Webapp Quản trị**: **React 18 + TypeScript + Vite + TailwindCSS** với bố cục 3 cột co giãn **15% - 65% - 20%**, Dark/Light Mode, Color Picker, Trung tâm Thông báo & Log phân quyền.
- **Tích hợp Máy chấm công (MCC)**: Kiến trúc Plugin `DeviceDriver` (ZKTeco TCP/ADMS, Hikvision ISAPI, Mock Driver, Scan mạng LAN, Đồng bộ giờ ± phút, Tải công realtime có nút Hủy).

---

## Tài liệu Kỹ thuật
Xem mục lục đầy đủ tại [docs/README.md](./docs/README.md) (gồm 10 tài liệu đặc tả từ Tổng quan, Nghiệp vụ, Kiến trúc, CSDL, API, UI/UX đến Kế hoạch phát triển & Kiểm thử).

---

## Cấu trúc Thư mục
```text
├── apps/
│   ├── desktop-panel/   # UI Server Control Panel (Tauri)
│   └── web-admin/       # Webapp Quản trị (React + Vite + Tailwind)
├── crates/
│   ├── shared-types/    # DTOs, Enums dùng chung
│   ├── db-layer/        # SQLx Dual-DB (SQLite & PostgreSQL)
│   ├── device-drivers/  # DeviceDriver trait (ZKTeco, Hikvision, Mock)
│   ├── attendance-engine/
│   ├── report-generator/
│   └── server-core/     # Axum REST API, SSE, Auth, Rate Limiter, rust-embed
├── docs/                # Bộ tài liệu kỹ thuật (01..10)
├── migrations/          # SQL migrations (sqlite/ & postgres/)
└── src-tauri/           # Ứng dụng Desktop Tauri v2
```

---

## Hướng dẫn Cài đặt & Chạy (Local Dev)

### Yêu cầu môi trường
- **Rust** (stable, `cargo`)
- **Node.js** >= 20 (`npm`)

### 1. Cài đặt & Build Webapp
```bash
npm install
npm --workspace=apps/web-admin run build
```
*(Lưu ý: Bước `vite build` tạo thư mục `apps/web-admin/dist/` để `server-core` nhúng qua `rust-embed`).*

### 2. Chạy Kiểm thử (Tests)
```bash
# Kiểm thử Frontend
npm --workspace=apps/web-admin run test

# Kiểm thử Backend Rust
cargo test -p shared-types -p db-layer -p device-drivers -p server-core
```

### 3. Chạy Ứng dụng Desktop (Tauri Control Panel + Embedded Server)
```bash
cargo run -p desktop-app
```
- Tài khoản đăng nhập mặc định trên Webapp: **`admin` / `admin123`**.
- Để test giả lập máy chấm công không cần phần cứng thật: thêm MCC với Địa chỉ IP = **`mock`**.
