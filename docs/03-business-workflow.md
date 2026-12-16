# 03. Business Workflow — Quy trình Nghiệp vụ

Tài liệu này mô tả chi tiết các luồng nghiệp vụ cốt lõi của hệ thống bằng sơ đồ tuần tự/luồng xử lý và quy tắc nghiệp vụ đi kèm.

---

## 3.1. Luồng Thu thập Dữ liệu Chấm công & Tính công

Hệ thống tách biệt rõ ràng **Dữ liệu thô (Raw Logs)** và **Dữ liệu công đã xử lý (Processed Timesheets)** để đảm bảo không mất dữ liệu gốc khi thay đổi ca làm việc hoặc quy tắc tính công.

```mermaid
flowchart TD
    A["MCC Vật lý (ZKTeco / Hikvision / USB)"] -->|ADMS Push / Polling / Import| B["DeviceDriver Adapter"]
    B -->|Chuẩn hóa bản ghi| C["Kiểm tra trùng lặp (Device + EnrollID + Timestamp)"]
    C -->|Mới| D["Lưu vào raw_attendance_logs (Bất biến)"]
    C -->|Đã tồn tại| E["Bỏ qua & Tăng bộ đếm Trùng"]
    D -->|Phát sự kiện SSE| F["Live Check-in Feed trên Dashboard"]
    D --> G["Attendance Engine (Tính công theo Ca & Quy tắc)"]
    G --> H["Anti-duplicate / Debounce (VD: 5 phút)"]
    H --> I["Ghép cặp Vào / Ra (Hỗ trợ Ca đêm qua 0h)"]
    I --> J["Tính Đi muộn / Về sớm / Làm tròn / OT / Phép"]
    J --> K["Lưu vào daily_timesheets"]
    K -->|HR cần sửa| L["Sửa công thủ công (Bắt buộc nhập Lý do)"]
    L --> M["Ghi Audit Log (timesheet_adjustments)"]
    K --> N["Chốt công tháng (monthly_closures - Khóa chỉnh sửa)"]
```

### Quy tắc nghiệp vụ chính:
1. **Không bao giờ xóa/sửa Raw Logs**: Mọi chỉnh sửa của HR chỉ tác động lên `daily_timesheets` và lưu vết lịch sử tại `timesheet_adjustments`.
2. **Phản hồi tiến trình tải công**: Khi tải thủ công hoặc theo lịch, Backend đẩy sự kiện SSE cập nhật bộ đếm (`Tổng | Mới | Trùng | Lỗi`), cho phép HR bấm **Hủy** giữa chừng. Khi xong, hiển thị **Bảng tóm tắt kết quả** + **Toast Notification**.

---

## 3.2. Luồng Đồng bộ 2 chiều Nhân viên & Thùng rác Xóa trên MCC

```mermaid
flowchart LR
    subgraph PhanMem ["Phần mềm (Database)"]
        E1["Nhân viên Active"]
        E2["Danh sách Nhân viên đã xóa (Thùng rác)"]
    end

    subgraph MCC ["Máy chấm công vật lý"]
        M1["User + Thẻ + Vân tay + Khuôn mặt"]
    end

    E1 <-->|"Đồng bộ 2 chiều (Kiểm tra xung đột Enroll ID -> Ghi đè / Bỏ qua)"| M1
    E1 -->|"Xóa nhiều nhân viên (Soft Delete)"| E2
    E2 -->|"Khôi phục"| E1
    E2 -->|"Xóa hẳn trên MCC (Xác nhận 2 bước)"| M1
```

### Quy tắc xử lý xung đột & Xóa:
- **Kiểm tra xung đột trước khi ghi**: Nếu phát hiện `Enroll ID` đã tồn tại trên MCC (hoặc trên DB khi kéo từ MCC về), hệ thống hiện **Cảnh báo xung đột** cho phép HR chọn **Ghi đè** hoặc **Bỏ qua**.
- **Xóa nhiều nhân viên (Bulk Delete)**:
  1. HR chọn nhiều nhân viên -> Bấm Xóa -> Xác nhận Modal 2 bước -> Chuyển vào tab/màn hình **Nhân viên đã xóa** (`deleted_at != NULL`).
  2. Tại danh sách **Nhân viên đã xóa**, HR có thể chọn:
     - **Khôi phục**: Đưa nhân viên quay lại trạng thái hoạt động bình thường.
     - **Xóa trên MCC**: Chọn các MCC cần xóa -> Hệ thống gửi lệnh xóa User/Sinh trắc học xuống từng MCC kèm thanh tiến trình đếm số lượng -> Đánh dấu đã xóa sạch trên MCC.

---

## 3.3. Luồng Quản lý Máy chấm công & Đồng bộ Thời gian thực

```mermaid
sequenceDiagram
    actor HR as HR / Admin
    participant Web as Webapp (Cột Giữa / Phải)
    participant API as Axum Backend
    participant MCC as Máy chấm công

    HR->>Web: Bấm "Đồng bộ giờ" (chọn bù trừ ± phút, VD: +2 phút)
    Web->>API: POST /api/v1/devices/{id}/sync-time { offset_minutes: 2 }
    API->>MCC: Gửi lệnh SetTime(Now + 2 phút)
    alt Thành công
        MCC-->>API: ACK OK
        API-->>Web: Toast "Đồng bộ giờ thành công"
    else Lỗi kết nối / Timeout
        MCC--xAPI: Timeout / Connection Refused
        API->>API: Ghi system_logs (category: device_error)
        API-->>Web: SSE đẩy "[time] error" vào Tab Log lỗi (Cột Phải) + Toast gợi ý khắc phục
    end
```

---

## 3.4. Luồng Sao lưu Database & Sao lưu File `.dat` gốc

Hệ thống hỗ trợ 2 cơ chế sao lưu song song:
1. **Sao lưu Database (Backup/Restore DB)**:
   - Chạy thủ công hoặc tự động theo lịch (Cron).
   - Nén thành file `.zip` / `.bak` / `.sql` kèm chính sách giữ lại N bản gần nhất (**Retention Policy**).
   - Cho phép Restore trực tiếp từ giao diện hoặc tải file về máy quản trị.
2. **Sao lưu File `.dat` gốc từ MCC**:
   - Kết nối trực tiếp tới MCC để trích xuất gói dữ liệu thô (`user.dat`, `attlog.dat`, `template.dat`/vân tay, ảnh khuôn mặt) đúng chuẩn phần cứng của hãng.
   - Đóng gói lưu trữ theo từng MCC + ngày sao lưu; khi cần thay thế MCC hỏng, Admin chỉ cần chép file này vào **USB** và cắm trực tiếp lên MCC mới để **Import**.

---

## 3.5. Luồng Bảo mật, Chống DDoS & Phân quyền Xem Log

1. **Đăng nhập**: Mọi lần đăng nhập thành công hoặc thất bại đều ghi vào `system_logs` với `category = 'login'` (kèm IP, User-Agent, thời gian, lý do thất bại).
2. **Phát hiện DDoS / Spam API**:
   - Middleware Rate Limiter kiểm soát tần suất request theo IP/Token.
   - Khi vượt ngưỡng bất thường, hệ thống trả về `429 Too Many Requests`, tạm chặn IP theo cửa sổ thời gian và ghi `system_logs` với `category = 'ddos'`.
3. **Phân quyền xem Log**:
   - **Admin**: Xem tất cả (`login`, `ddos`, `system`, `device_error`, `attendance`) và cấu hình thời gian lưu trữ log (Retention).
   - **HR / Manager**: Chỉ xem được `attendance` và `device_error` (lỗi kết nối MCC).
