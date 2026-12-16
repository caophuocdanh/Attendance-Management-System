# 01. Project Overview — Tổng quan Dự án

## 1.1. Bối cảnh & Bài toán
Trong các doanh nghiệp vừa và nhỏ tại Việt Nam, việc quản lý chấm công thường gặp các vấn đề phổ biến:
- Phần mềm đi kèm máy chấm công (MCC) thường cũ, giao diện đơn điệu, chỉ chạy cục bộ trên 1 máy tính đơn lẻ (khó cho nhiều quản lý/HR truy cập đồng thời trên mạng LAN).
- Dữ liệu chấm công thô dễ bị lẫn lộn khi xử lý **ca đêm qua 0h sáng**, **ca linh hoạt**, hoặc khi nhân viên quẹt thẻ nhiều lần liên tiếp.
- Việc đồng bộ nhân viên, vân tay/khuôn mặt xuống nhiều máy chấm công và xử lý xóa nhân viên trên MCC thường làm thủ công, dễ sót hoặc mất đồng bộ.
- Sao lưu dữ liệu thường chỉ sao lưu DB mà thiếu sao lưu định dạng **`.dat` gốc** để chép USB phục hồi trực tiếp lên phần cứng MCC khi máy hỏng.

Dự án này xây dựng một **Phần mềm Chấm công thế hệ mới**, kết hợp sức mạnh hiệu năng và độ an toàn của **Rust** làm Backend & Desktop Server Control Panel, cùng giao diện **Webapp hiện đại** cho phép HR và Quản lý làm việc trực tiếp qua trình duyệt trong mạng LAN.

---

## 1.2. Mục tiêu Sản phẩm
1. **Đóng gói All-in-One dễ triển khai**: Chỉ cần cài đặt và chạy 1 ứng dụng Desktop (**Tauri**) trên máy chủ/máy HR; ứng dụng tự động khởi chạy **Axum REST API Server**, **Webapp tĩnh**, **Bộ lập lịch đồng bộ (Scheduler)** và thu nhỏ xuống **System Tray** chạy ngầm 24/7.
2. **Tương tác Webapp đa người dùng**: Mọi tài khoản quản trị (Admin, HR, Trưởng bộ phận) truy cập trực tiếp qua trình duyệt (`http://<IP-LAN>:<Port>`) với bố cục 3 cột trực quan (**15% - 65% - 20%**).
3. **Tích hợp MCC linh hoạt & 2 chiều**: Hỗ trợ ZKTeco (TCP 4370 / ADMS Push), Hikvision/Dahua (ISAPI) và Import USB/Excel thông qua kiến trúc Plugin/Adapter (`DeviceDriver`).
4. **Tính công chính xác & Minh bạch**: Tách biệt hoàn toàn dữ liệu thô (`raw_attendance_logs`) và bảng công đã xử lý (`daily_timesheets`); mọi thao tác chỉnh sửa công thủ công đều lưu Audit Log.
5. **An toàn dữ liệu & Bảo mật**: Hỗ trợ cả **SQLite** (mặc định local) và **PostgreSQL** (mở rộng), sao lưu DB + sao lưu file `.dat` gốc từ MCC, ghi nhận đầy đủ **Login Log** và **DDoS/Rate-limit Log**.

---

## 1.3. Phạm vi Dự án (Scope)

### Trong phạm vi (In-Scope)
- **Desktop App (Tauri)**: Đóng vai trò **Server Control Panel** (Bật/Tắt service, cấu hình DB SQLite/PostgreSQL, cấu hình Port, System Tray, Autostart Windows, Đổi mật khẩu Admin gốc).
- **Full REST API & Realtime Engine (Axum)**: Phục vụ toàn bộ nghiệp vụ CRUD, đồng bộ MCC, tính công, báo cáo, bảo mật JWT/RBAC, WebSocket/SSE đẩy tiến trình và sự kiện live.
- **Webapp Quản trị (React + TypeScript + TailwindCSS)**:
  - Bố cục 3 cột `15% - 65% - 20%` responsive, đổi màu chủ đạo theo sở thích & Light/Dark mode.
  - Quản lý Phòng ban (phẳng), Nhân viên (gắn Enroll ID, Bulk actions, Đồng bộ 2 chiều MCC, Thùng rác xóa trên MCC).
  - Quản lý MCC (Mã máy, SN, IP, MAC, Test kết nối, Đồng bộ giờ thực ± phút, Tải công, Sao lưu `.dat`).
  - Động cơ tính công (Ca hành chính, Linh hoạt, Ca đêm qua ngày, Đi muộn/Về sớm, Làm tròn, OT, Quỹ phép, Chốt công tháng).
  - Báo cáo Excel (`.xlsx`) & PDF (Bảng công ma trận 31 ngày, chi tiết vào/ra, OT/phép).
  - Quản lý Sao lưu, Cấu hình tự động (Scheduler), Trung tâm thông báo & Hệ thống Log phân quyền.

### Ngoài phạm vi (Out-of-Scope ở giai đoạn hiện tại)
- Nhân viên tự đăng nhập Webapp để check-in bằng GPS/Selfie (Nhân viên chỉ chấm công trên máy chấm công vật lý).
- Module tính lương chi tiết (Payroll), thuế TNCN, BHXH (Hệ thống chỉ xuất bảng công chuẩn để kế toán tính lương).
- Ứng dụng Mobile Native (iOS/Android).

---

## 1.4. Ngăn xếp Công nghệ (Tech Stack)

| Thành phần | Công nghệ lựa chọn | Lý do lựa chọn |
| :--- | :--- | :--- |
| **Desktop Wrapper & Tray** | **Tauri v2 (Rust)** | Nhẹ, tiêu tốn ít RAM khi chạy ngầm 24/7, hỗ trợ System Tray & Autostart native |
| **Backend & REST API** | **Rust + Axum + Tokio** | Hiệu năng cực cao, an toàn bộ nhớ, xử lý đồng thời tốt kết nối TCP/HTTP tới nhiều MCC |
| **Database & ORM** | **SQLx (SQLite & PostgreSQL)** | Type-safe SQL, hỗ trợ chạy không cần cài DB rời (SQLite) hoặc nâng cấp lên PostgreSQL |
| **Static Webapp Embedding** | **`rust-embed` / `tower-http`** | Nhúng trực tiếp bản build React vào file thực thi Rust, không cần Nginx rời |
| **Frontend Webapp** | **React 18 + TypeScript + Vite** | Hệ sinh thái mạnh cho bảng dữ liệu lớn, biểu đồ, dễ bảo trì |
| **UI & Styling** | **TailwindCSS + Lucide Icons** | Dễ tùy biến CSS Variables cho Light/Dark Mode và bộ chọn màu chủ đạo |
| **State & Realtime** | **TanStack Query + Zustand + SSE/WS** | Cache API thông minh, cập nhật tiến trình tải công & Live Feed mượt mà |
| **Xuất Báo cáo** | **`rust_xlsxwriter` / `printpdf` (hoặc Typst)** | Tạo file Excel nhiều sheet có định dạng & PDF ngay từ Backend Rust |
