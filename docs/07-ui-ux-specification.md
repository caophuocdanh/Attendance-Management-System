# 07. UI/UX Specification — Đặc tả Giao diện & Trải nghiệm Người dùng

## 7.1. Bố cục 3 Cột Chủ đạo (Tỷ lệ 15% - 65% - 20%)

Trên màn hình Desktop (`>= 1280px`), Webapp sử dụng khung `100vh` cố định, chia 3 cột với **thanh cuộn (scrollbar) mảnh và độc lập** cho từng cột:

```text
+--------------------+---------------------------------------------+-------------------------+
| CỘT TRÁI (15%)     | CỘT GIỮA (65% - CONTENT CHÍNH)              | CỘT PHẢI (20% - PANEL)  |
|--------------------|---------------------------------------------|-------------------------|
| [Logo] Tên Công Ty | [◀] Tiêu đề / Breadcrumb | [Tìm Ctrl+K] [▶]| [Pinned] Tiến trình chạy|
|                    | [Nút Đồng bộ nhanh]                  [🔔][▶]|  - Tải công: 320/1200   |
| - Tổng quan        |---------------------------------------------|  - Trạng thái Server/MCC|
| - Nhân sự & PB     |                                             |-------------------------|
| - Chấm công & Ca   |   VÙNG NỘI DUNG CHÍNH (CUỘN ĐỘC LẬP)        | [Thông báo] [Live] [Lỗi]|
| - Máy chấm công    |   (KPI Cards / Bảng Nhân viên /             |-------------------------|
| - Báo cáo          |    Bảng công Ma trận 31 ngày /              | [12:05] error: MCC Kho  |
| - Sao lưu & Tự động|    Cấu hình MCC / Báo cáo...)               | mất kết nối...          |
| - Cài đặt & Log    |                                             |                         |
|--------------------|                                             | (Cuộn độc lập)          |
| [User] Role        |                                             |                         |
| [🌙/☀️] [🎨 Màu]   |                                             |                         |
| [Đăng xuất]        |                                             |                         |
+--------------------+---------------------------------------------+-------------------------+
```

### Quy tắc Co giãn & Responsive
1. **Thu gọn linh hoạt**:
   - Bấm `[◀]` ở Topbar Cột Giữa: Cột Trái thu gọn từ `15%` thành **Icon-only (`64px`)**.
   - Bấm `[▶]` (hoặc icon Panel phải): Ẩn tạm Cột Phải (`20% -> 0%`) để **Cột Giữa mở rộng lên 80% - 95%** khi cần xem **Bảng chấm công ma trận 31 ngày** hoặc bảng nhiều cột.
2. **Màn hình nhỏ (`< 1200px` / Tablet / Mobile)**:
   - Cột Trái chuyển thành **Sidebar Drawer trượt từ trái**.
   - Cột Phải chuyển thành **Drawer trượt từ phải** (mở khi bấm icon Chuông trên Topbar).

---

## 7.2. Chi tiết Các Thành phần Giao diện

### 1. Cột Trái (15% — Navigation Sidebar)
- **Header**: Logo + Tên công ty (đồng bộ từ Cài đặt).
- **Menu phân nhóm**: Tổng quan, Nhân sự & Phòng ban, Chấm công & Ca, Máy chấm công, Báo cáo, Sao lưu & Tự động, Cài đặt & Log.
- **Footer**: Avatar + Tên + Role (`Admin` / `HR` / `Manager`), nút chuyển nhanh **Light/Dark Mode**, nút chọn **Màu chủ đạo (`[Xanh]`, `[Đỏ]`, `[Tím]`, `[Cam]`...)** và nút **Đăng xuất**.

### 2. Cột Giữa (65% — Main Content)
- **Topbar Sticky**: Nút thu gọn Cột Trái, Tiêu đề/Breadcrumb, Thanh tìm kiếm nhanh (`Ctrl+K`), Nút hành động nhanh (*Đồng bộ MCC ngay*), Nút Ẩn/Hiện Cột Phải.
- **Màn hình Quản lý Nhân viên**:
  - **Bảng danh sách + Bộ lọc nhanh**: Lọc theo Phòng ban, Trạng thái làm việc, Ca mặc định, Trạng thái sinh trắc học (Có/Chưa có vân tay/khuôn mặt); Tìm kiếm theo Tên / Mã NV / Enroll ID.
  - **Bulk Actions Toolbar**: Hiện khi tích chọn nhiều dòng -> *Gán ca*, *Chuyển phòng ban*, *Đồng bộ xuống MCC đã chọn*, *Xóa (đưa vào Thùng rác MCC)*.
  - **Tab "Nhân viên đã xóa" (Thùng rác)**: Cho phép chọn nhiều nhân viên để **Khôi phục** hoặc **Xóa hẳn trên MCC**.
  - **Drawer Chi tiết Nhân viên (4 Tab)**:
    1. *Thông tin cơ bản* (Mã NV, Enroll ID, Phòng ban, Trạng thái)
    2. *Chấm công & Ca làm việc*
    3. *Sinh trắc học trên MCC* (Thẻ từ, số vân tay, khuôn mặt)
    4. *Lịch sử điều chuyển & Nghỉ phép*.

### 3. Cột Phải (20% — Thông tin & Thông báo)
- **Phần Ghim trên cùng (Pinned Top)**:
  - **Progress Widget**: Chỉ hiện khi có tác vụ nặng đang chạy (Tải công, Tải nhân viên, Backup `.dat`, Tính công lại). Hiển thị bộ đếm số lượng trực tiếp (VD: `320/1,200`) + nút **Hủy**.
  - **Tóm tắt Server/MCC**: Số máy Online/Offline.
- **Phần Thân (3 Tab)**:
  - **Tab `Thông báo`**: Danh sách thông báo từ hệ thống kèm badge số chưa đọc và nút đánh dấu đã đọc.
  - **Tab `Live & MCC`**: Dòng quẹt thẻ realtime (Live Check-in Feed) và trạng thái chi tiết từng MCC.
  - **Tab `Log lỗi`**: Hiển thị trực tiếp dạng `[time] error` (tự động lọc theo quyền Admin vs HR).

### 4. Desktop App — Server Control Panel (Tauri)
Giao diện riêng gọn nhẹ cho máy chủ:
- Công tắc Bật/Tắt: **REST API Server**, **Sync MCC Scheduler**, **Backup Scheduler**.
- Form cấu hình nhanh: Port, Loại DB (SQLite / PostgreSQL + Connection String + Test), URL/QR truy cập Webapp trên LAN.
- Tùy chọn hệ thống: **Run on Startup (Autostart)**, **Minimize to System Tray**.
- Nút **Đổi mật khẩu Admin gốc**.

### 5. Màn hình Quản lý Máy chấm công (MCC)
- **Toolbar**: Chuyển đổi 2 chế độ hiển thị **Grid** (mặc định, icon máy chấm công lớn màu xanh khi Online / đỏ khi Offline) và **List** (bảng), nút *Làm mới*, *Kiểm tra kết nối*, *Scan MCC* trên LAN, *Thêm Máy chấm công*.
- **Thanh thao tác đồng nhất** trên mỗi MCC: *Tải công*, *Thông tin MCC* (Modal hiển thị Tên, Loại máy/Firmware, Màn hình, IP:Port, MAC, SN, Thời gian trên MCC, User/Vân tay/Data & thanh dung lượng), *Tiện ích MCC* (Modal 2 tab: Đồng bộ thời gian ± phút; Khởi động lại MCC, Xóa dữ liệu chấm công, Xóa quản lý Admin MCC), *Backup `.dat`*, *Sửa*, *Xóa máy*.

---

## 7.3. Trải nghiệm Thông báo & Xử lý Lỗi Tương tác
1. **Toast Notification**: Tự ẩn sau 3-5s cho thao tác CRUD nhanh và báo ngay khi tải xong nhân viên / tải xong công.
2. **Bảng Tóm tắt Kết quả (Summary Modal/Card)**: Sau khi tác vụ tải dữ liệu kết thúc, hiển thị rõ: `Tổng xử lý | Thêm mới | Trùng (Bỏ qua) | Lỗi`.
3. **Modal Xác nhận 2 bước & Cảnh báo xung đột**:
   - Nêu rõ số lượng bản ghi bị ảnh hưởng khi xóa/khởi động lại MCC/ghi đè đồng bộ.
   - Khi đồng bộ nhân viên trùng Enroll ID -> hỏi rõ **Ghi đè** hay **Bỏ qua**.
4. **Validation & Báo lỗi thân thiện**:
   - Form lỗi: Highlight đỏ dưới input + tự cuộn tới ô lỗi đầu tiên.
   - Lỗi MCC/Backend: Thông báo tiếng Việt kèm gợi ý xử lý + nút **Thử lại** + nút **Xem chi tiết kỹ thuật**.
   - Lỗi Import Excel: Bảng liệt kê lỗi theo **từng dòng**, cho phép tải file đánh dấu lỗi hoặc bỏ qua dòng lỗi để import phần hợp lệ.

---

## 7.4. Hệ thống Theme (CSS Variables)
Sử dụng CSS Variables để chuyển đổi tức thì không cần reload trang:
- `--bg-primary`, `--bg-secondary`, `--text-primary`, `--border-color` (cho **Light / Dark Mode**).
- `--color-accent`, `--color-accent-hover`, `--color-accent-soft` (cho **Color Picker**: Xanh dương, Đỏ, Xanh lá, Tím, Cam...).
