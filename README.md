# Phần mềm Chấm công (Attendance Management System)

Hệ thống quản lý chấm công tập trung trên mạng LAN theo kiến trúc **All-in-One** (Desktop Control Panel + Embedded Web Server + Webapp Quản trị), hỗ trợ kết nối trực tiếp nhiều máy chấm công ZKTeco / Hikvision, tự động đồng bộ, tính công theo ca linh hoạt và xuất báo cáo Excel chuẩn doanh nghiệp.

---

## Mục lục
1. [Kiến trúc & Công nghệ](#-kiến-trúc--công-nghệ)
2. [Tính năng chính theo Phân hệ](#-tính-năng-chính-theo-phân-hệ)
3. [Phân quyền người dùng (RBAC)](#-phân-quyền-người-dùng-rbac)
4. [Cấu trúc Thư mục](#-cấu-trúc-thư-mục)
5. [Cài đặt & Chạy (Local Dev)](#-cài-đặt--chạy-local-dev)
6. [Cấu hình Biến môi trường (.env)](#-cấu-hình-biến-môi-trường-env)
7. [Kiểm thử (Tests)](#-kiểm-thử-tests)
8. [Build Release & Đóng gói Portable (Windows)](#-build-release--đóng-gói-portable-windows)
9. [Tài liệu Kỹ thuật](#-tài-liệu-kỹ-thuật)

---

## 1. Kiến trúc & Công nghệ

- **Desktop Server Control Panel**: Rust + **Tauri v2** (WebView2, System Tray chạy nền 24/7, Autostart cùng Windows, mở Port Windows Firewall, cấu hình Port & DB SQLite/PostgreSQL, khôi phục mật khẩu Admin).
- **Backend & REST API**: **Axum + Tokio + SQLx**
  - Hỗ trợ kép **SQLite** (mặc định, nhúng sẵn) và **PostgreSQL**.
  - Xác thực **JWT + Argon2**, phân quyền **RBAC** (`Admin`, `Manager`, `HR`).
  - **Anti-DDoS Rate Limiter** + quản lý chặn/gỡ chặn IP.
  - **SSE Realtime** (`/api/v1/events`) đẩy tiến trình tải công, check-in live, thông báo và log lỗi tức thì.
  - Nhúng sẵn frontend tĩnh vào binary qua **`rust-embed`**.
- **Webapp Quản trị**: **React 18 + TypeScript + Vite + TailwindCSS**
  - Bố cục 3 cột co giãn (**15% – 65% – 20%**), hỗ trợ thu gọn sidebar, ẩn/hiện panel thông báo, Dark/Light Mode và tùy chọn màu chủ đạo.
  - Mọi bảng dữ liệu trong tất cả các danh mục đều có cột **STT**, **Sort trực tiếp** trên tiêu đề cột (`Tăng dần → Giảm dần → Mặc định`) và lọc đa điều kiện.

---

## 2. Tính năng chính theo Phân hệ

### Tổng quan (Dashboard)
- **Thanh cảnh báo nhanh**: nhắc khi có máy chấm công Offline, đơn nghỉ phép chờ duyệt hoặc nhân viên chưa gán ca mặc định (bấm đi thẳng tới màn hình xử lý).
- **4 thẻ KPI vận hành**: Tỷ lệ đi làm hôm nay (kèm thanh tiến độ % và số NV chưa chấm), Chấm công & Đi muộn hôm nay + đơn chờ duyệt, Máy chấm công Online, Bản sao lưu & tổng lượt chấm.
- **Biểu đồ & Giám sát**: Xu hướng chấm công 7 ngày gần nhất, Chấm công hôm nay theo Phòng ban, Trạng thái từng Máy chấm công và 10 lượt chấm gần nhất.
- **Thao tác nhanh trên Header**: 2 nút **Tải NV** và **Tải công** cho toàn bộ máy chấm công đang kích hoạt.

### Quản lý Máy chấm công (MCC)
- Hỗ trợ driver **ZKTeco TCP** (`zkteco_tcp`), **ZKTeco ADMS/Push**, **Hikvision ISAPI** (`hikvision_isapi`) và **Mock Driver** (`mock` để test không cần phần cứng).
- Hiển thị dạng **Grid** hoặc **List**, Scan dải IP trong mạng LAN, kiểm tra kết nối hàng loạt.
- Thao tác trên từng máy: **Tải NV** (kèm vân tay/thẻ/mật khẩu MCC), **Tải công** realtime (có nút Hủy tác vụ), đồng bộ giờ (`± phút` hoặc giờ tùy chọn), lấy thông tin thiết bị, khởi động lại, xóa dữ liệu chấm công / quyền Admin trên máy, sao lưu file `.dat` (`attlog.dat`, `user.dat`, `template.dat`) có ghi log lỗi chi tiết khi thất bại.

### Quản lý Nhân viên & Phòng ban
- **Đồng bộ 2 chiều MCC**:
  - Kéo nhân viên từ MCC về phần mềm (`skip` vẫn tự động bổ sung vân tay tăng thêm, thẻ từ và mật khẩu MCC còn thiếu; `overwrite` cập nhật thông tin từ MCC).
  - Đọc và hiển thị **Mật khẩu trên MCC** (tối đa 8 ký tự, ẩn/hiện bằng nút mắt; phân quyền cho `Admin` & `Manager`).
  - Phân biệt quyền trên MCC (**Admin** / **User**) bằng cột và bộ lọc riêng.
- **Chỉnh sửa hồ sơ dạng Modal 4 Tab**: *Cơ bản*, *Chấm công*, *Sinh trắc*, *Lịch sử điều chuyển* — hỗ trợ **Lưu & Đẩy xuống MCC** ngay.
- **Thao tác hàng loạt**: Gán phòng ban, gán ca nhanh hàng loạt (*Gán ca nhanh* chỉ cho NV chưa có ca hoặc toàn bộ), **Phân ca nâng cao**, đổi trạng thái, đẩy xuống MCC, chuyển vào Thùng rác / khôi phục / xóa hẳn trên MCC.
- Import danh sách nhân viên từ CSV.

### Chấm công, Ca làm việc & Quy tắc Tăng ca (OT)
- **Tự động tính công sau khi đồng bộ**: ngay sau khi tải log từ MCC (thủ công, tự động theo lịch hoặc ADMS push), hệ thống tự động tính bảng công ngày (giới hạn cửa sổ tối đa 31 ngày gần nhất, giữ nguyên các ngày đã khóa hoặc đã sửa tay).
- **Ca mặc định bất biến**: Hệ thống luôn tự khởi tạo Ca mặc định (`08:00–17:00`, nghỉ trưa `12:00–13:00`, `8.0h`, trễ `15p`, sớm `15p`, OT `30p`), không thể xóa (chỉ có thể sửa thông số/đổi tên) và tự động gán cho nhân viên mới.
- **Phân ca nâng cao**:
  - Gán theo **Thứ trong tuần** (VD: Thứ 7 + Chủ nhật làm Ca 1 `06:00–12:00`, Thứ 2–Thứ 6 làm Ca 2 `12:00–18:00`).
  - Gán theo **Khoảng ngày** (VD: ngày 1–15 làm Ca 1, ngày 16–30 làm Ca 2).
  - Thứ tự ưu tiên khi tính công: **Khoảng ngày → Thứ trong tuần → Ca mặc định**.
- **Nghỉ phép, Ngày lễ & Chốt công tháng**: Duyệt đơn nghỉ phép/tăng ca/công tác, khai báo ngày lễ hưởng lương, điều chỉnh/giải trình công ngày và chốt khóa sổ công tháng.
- **Cài đặt Quy tắc Tăng ca (OT)** (trong *Cài đặt → Cài đặt chung*):
  - Ngưỡng tối thiểu bắt đầu tính OT (phút, VD `30`).
  - Cách tính thời gian OT: *Vượt giờ công chuẩn* hoặc *Từ sau giờ tan ca*.
  - Làm tròn OT (`Không làm tròn`, `15 phút`, `30 phút`, `60 phút`).
  - Tùy chọn *Chỉ tính phần vượt quá ngưỡng miễn trừ*.
  - Giới hạn OT tối đa/ngày (phút, `0 = Không giới hạn`) và hệ số OT ngày thường / cuối tuần / ngày lễ.

### Báo cáo Chấm công & Xuất Excel
- **6 góc nhìn báo cáo**: *Tổng hợp công & OT*, *Tổng hợp theo Phòng ban*, *Ma trận tháng (1..31)*, *Chi tiết vào/ra theo ngày* (có nút **Tính công theo Ca** ngay tại trang), *Vi phạm / Bất thường*, *Tăng ca & Quỹ phép*.
- **Ký hiệu công phân biệt bằng màu chữ rõ ràng**: `X` (Đủ công), `X+OT` (Có tăng ca), `M` (Đi muộn/Về sớm), `1C` (Thiếu giờ ra 0.5), `P` (Nghỉ phép), `L`/`L+` (Lễ), `V` (Vắng), `X/2` (Nửa công).
- **Xuất Excel (`.xlsx`) 4 sheet chuẩn báo cáo**: `MaTran_Thang`, `TongHop_Cong_OT`, `ChiTiet_VaoRa`, `ViPham_BatThuong` — đầy đủ tên & địa chỉ công ty, tiêu đề, kỳ công, cột `STT`, tự động giãn độ rộng cột, cố định dòng tiêu đề, căn lề/định dạng số `0.00`, dòng `TỔNG CỘNG`, khối ký duyệt (*Người lập biểu · Trưởng bộ phận · Giám đốc*) và khổ in ngang.
- **Xuất CSV** (UTF-8 BOM) mở trực tiếp bằng Excel.

### Sao lưu, Khôi phục & Cài đặt Hệ thống
- **Backup `.zip` thủ công & tự động theo lịch**: đóng gói database SQLite + dữ liệu `.dat` từ MCC, tự động xoay vòng giữ lại theo số lượng cấu hình (`retention_count`).
- **Đồng bộ ngược từ `.zip`**: giải nén xem trước danh sách user/vân tay và đẩy ngược lên máy chấm công đích.
- **Nhật ký hệ thống & Bảo mật**: lọc nhật ký theo phân loại/mức độ, xem log lỗi realtime, cấu hình chặn IP tự động/thủ công.

---

## 3. Phân quyền người dùng (RBAC)

| Vai trò | Phạm vi & Quyền hạn chính |
| :--- | :--- |
| **`Admin`** | Toàn quyền hệ thống: cấu hình hệ thống & OT, quản lý mọi tài khoản & phân quyền, xem/sửa mật khẩu MCC, quản lý toàn bộ nhân viên/MCC/báo cáo/backup. |
| **`Manager`** | Quản lý theo phòng ban được giao: xem/sửa nhân viên & mật khẩu MCC trong phòng ban, xem chấm công/báo cáo/duyệt phép phòng ban, đổi mật khẩu tài khoản `HR` cấp dưới (không được sửa mật khẩu `Admin`/`Manager` khác và không được phân quyền user). |
| **`HR`** | Nghiệp vụ nhân sự & chấm công toàn công ty (tạo/sửa nhân viên, ca làm việc, tính công, xuất báo cáo, lịch backup), không xem/sửa mật khẩu MCC và không quản lý tài khoản người dùng. |

---

## 4. Cấu trúc Thư mục

```text
├── apps/
│   ├── desktop-panel/       # UI Desktop Server Control Panel (Tauri WebView2)
│   └── web-admin/           # Webapp Quản trị (React 18 + TypeScript + Vite + TailwindCSS)
├── crates/
│   ├── shared-types/        # DTOs, Enums, Query & Request/Response dùng chung
│   ├── db-layer/            # SQLx Dual-DB (SQLite & PostgreSQL), seed mặc định, truy vấn
│   ├── device-drivers/      # DeviceDriver trait (ZKTeco TCP, Hikvision ISAPI, Mock)
│   ├── attendance-engine/   # Tính công ngày, đi muộn/về sớm, chính sách Tăng ca (OT)
│   ├── report-generator/    # Xuất Excel (.xlsx 4 sheet chuẩn báo cáo) & CSV (UTF-8 BOM)
│   └── server-core/         # Axum REST API, SSE, Scheduler, JWT/RBAC, Rate Limiter, rust-embed
├── docs/                    # Bộ tài liệu kỹ thuật đặc tả (01..10)
├── migrations/
│   ├── sqlite/              # 0001_init .. 0004_shift_schedules
│   └── postgres/            # 0001_init .. 0004_shift_schedules
├── scripts/
│   ├── build-portable.ps1   # Đóng gói bản Portable Windows 64-bit (.zip)
│   └── build.bat            # Script build nhanh frontend + desktop-app
├── src-tauri/               # Ứng dụng Desktop Tauri v2 (crate: desktop-app)
├── .env.example             # Mẫu cấu hình biến môi trường
└── build-release.bat        # Tự động taskkill process cũ & build release desktop-app + server-core
```

---

## 5. Cài đặt & Chạy (Local Dev)

### Yêu cầu môi trường
- **Rust** (stable toolchain, `cargo`)
- **Node.js** >= 20 (`npm`)

### Bước 1: Cài đặt & Build Webapp
```bash
npm install
npm --workspace=apps/web-admin run build
```
> **Lưu ý**: Lệnh trên tạo `apps/web-admin/dist/` để `server-core` nhúng trực tiếp vào file thực thi qua `rust-embed`. Nếu sửa giao diện frontend, cần chạy lại bước này trước khi build Rust.

### Bước 2: Chạy ứng dụng
- **Chạy Desktop Control Panel + Embedded Server (Tauri)**:
  ```bash
  cargo run -p desktop-app
  ```
- **Hoặc chạy riêng Backend Server (Headless)**:
  ```bash
  cargo run -p server-core
  ```
- Mở trình duyệt truy cập **`http://localhost:8080`** (hoặc IP LAN của máy chủ ở port `8080`).
- Tài khoản mặc định: **`admin` / `admin123`** *(nên đổi mật khẩu sau khi đăng nhập lần đầu)*.
- Để test giả lập máy chấm công không cần phần cứng thật: thêm MCC với Địa chỉ IP = **`mock`**.

---

## 6. Cấu hình Biến môi trường (`.env`)

Sao chép `.env.example` thành `.env` ở thư mục gốc (hoặc cạnh file `.exe` khi triển khai) để tùy chỉnh:

| Biến | Mặc định | Mô tả |
| :--- | :--- | :--- |
| `DB_TYPE` | `sqlite` | Loại CSDL: `sqlite` hoặc `postgres` |
| `DATABASE_URL` | `sqlite://data/attendance.db?mode=rwc` | Chuỗi kết nối SQLite hoặc PostgreSQL (`postgres://user:pass@host:5432/db`) |
| `SERVER_HOST` | `0.0.0.0` | Địa chỉ lắng nghe |
| `SERVER_PORT` | `8080` | Cổng HTTP server |
| `JWT_SECRET` | *(tự sinh ngẫu nhiên nếu thiếu)* | Khóa ký JWT (>= 16 ký tự; khuyến nghị đặt cố định ở production) |
| `TRUST_PROXY` | `false` | Đặt `true` nếu chạy sau reverse proxy (`X-Forwarded-For`) |
| `AUTO_FIREWALL` | `true` | Tự động mở port Windows Firewall khi khởi động |
| `RATE_LIMIT_PER_SECOND` | `20` | Giới hạn số request/giây mỗi IP |
| `RATE_LIMIT_BURST` | `40` | Ngưỡng burst cho phép mỗi IP |
| `BACKUP_DIR` | `./data/backups` | Thư mục lưu file sao lưu `.zip` |
| `RUST_LOG` | `info` | Mức log (`info,server_core=debug,db_layer=debug`) |

---

## 7. Kiểm thử (Tests)

```bash
# Kiểm thử Frontend (Vitest)
npm --workspace=apps/web-admin run test

# Kiểm thử toàn bộ các crate Backend Rust
cargo test -p shared-types -p attendance-engine -p report-generator -p device-drivers -p db-layer
cargo test -p server-core --lib
```

---

## 8. Build Release & Đóng gói Portable (Windows)

- **Build Release nhanh** (tự động `taskkill` `desktop-app.exe`, `Attendance Control Panel.exe`, `server-core.exe` đang chạy để tránh lỗi khóa file trước khi build):
  ```bat
  build-release.bat
  ```
  Kết quả tạo tại `target\release\desktop-app.exe` và `target\release\server-core.exe`.

- **Đóng gói bản Portable Windows 64-bit** (tạo thư mục `dist-portable\AttendanceControlPanel\` kèm `WebView2Loader.dll`, `migrations\`, `HUONG_DAN_CHAY.txt` và file nén `dist-portable\AttendanceControlPanel_Portable.zip`):
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\build-portable.ps1
  ```

---

## 9. Tài liệu Kỹ thuật

Xem mục lục đầy đủ tại [docs/README.md](./docs/README.md) (gồm 10 tài liệu đặc tả từ Tổng quan, Nghiệp vụ, Kiến trúc, Thiết kế CSDL, API, UI/UX đến Kế hoạch phát triển & Kiểm thử).
