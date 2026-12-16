# 02. Project Specification — Đặc tả Yêu cầu

## 2.1. Vai trò Người dùng & Phân quyền (RBAC)

Hệ thống chỉ cấp tài khoản đăng nhập cho cấp quản lý/điều hành. **Nhân viên phổ thông không có tài khoản đăng nhập**, chỉ thực hiện chấm công trên máy chấm công vật lý.

| Vai trò | Mô tả | Quyền hạn chính | Giới hạn |
| :--- | :--- | :--- | :--- |
| **Admin** | Quản trị viên tối cao | Toàn quyền hệ thống: Cấu hình DB/Port/Server, Quản lý tài khoản & phân quyền, Cấu hình **Retention thời gian lưu Log**, Xem **toàn bộ Log** (Hệ thống, Đăng nhập, DDoS, MCC, Chấm công), Backup/Restore, Thao tác nghiệp vụ | Không giới hạn |
| **HR (Nhân sự)** | Chuyên viên nhân sự / Kế toán công | Quản lý Phòng ban, Nhân viên (Import/Export, Thùng rác MCC), Ca làm việc, Tải công & Sửa công (có Audit), Duyệt đơn nghỉ phép/OT, Chốt công tháng, Xuất báo cáo, Xem **Log chấm công & Lỗi kết nối MCC** | **Không** xem được Log hệ thống, Log đăng nhập, Log DDoS; **không** sửa được Retention & cấu hình Server |
| **Manager (Trưởng bộ phận)** | Quản lý phòng ban được gán | Xem Dashboard, xem dữ liệu chấm công & báo cáo **thuộc phòng ban mình quản lý**, duyệt đơn nghỉ phép/OT cấp 1 | Không sửa cấu hình hệ thống, không xóa nhân viên trên MCC, không xem phòng ban khác |

---

## 2.2. Yêu cầu Chức năng (Functional Requirements)

### FR-01: Desktop App — Server Control Panel (Tauri)
- **FR-01.1**: Bật/tắt độc lập các dịch vụ: Axum REST API Server, Bộ lập lịch đồng bộ MCC (Sync Scheduler), Bộ lập lịch sao lưu (Backup Scheduler).
- **FR-01.2**: Cấu hình kết nối Database (chuyển đổi giữa SQLite local và PostgreSQL server, nút Test Connection).
- **FR-01.3**: Cấu hình Port lắng nghe của Webserver/API và hiển thị danh sách IP LAN + mã QR để truy cập Webapp từ máy khác.
- **FR-01.4**: Hỗ trợ thu nhỏ xuống **System Tray** (khay hệ thống) khi bấm đóng cửa sổ, chạy ngầm 24/7 và tùy chọn **Auto-start** cùng Windows.
- **FR-01.5**: Chức năng **Đổi mật khẩu Admin gốc** trực tiếp từ Desktop Control Panel (phòng trường hợp quên mật khẩu trên Webapp).

### FR-02: Dashboard (Webapp)
- **FR-02.1**: Hiển thị các thẻ KPI trong ngày: Tổng nhân sự, Đã chấm công, Đi muộn, Vắng mặt/Nghỉ phép, Đang tăng ca.
- **FR-02.2**: **Live Check-in Feed** cập nhật theo thời gian thực qua WebSocket/SSE ngay khi nhân viên chấm công trên MCC.
- **FR-02.3**: Biểu đồ tỷ lệ đi làm đúng giờ / đi muộn theo tuần, tháng và theo từng phòng ban.
- **FR-02.4**: Widget trạng thái kết nối từng MCC (Online/Offline, lần đồng bộ cuối) và cảnh báo bất thường (quên chấm công ra, thiết bị mất kết nối).
- **FR-02.5**: Khung **Log trạng thái lỗi** hiển thị trực tiếp theo định dạng `[time] error` (lỗi kết nối, lỗi tải dữ liệu...).

### FR-03: Quản lý Phòng ban & Nhân viên
- **FR-03.1**: Quản lý danh sách Phòng ban theo cấu trúc **phẳng** (không phân cấp cha-con).
- **FR-03.2**: Hồ sơ nhân viên gắn liền với **Enroll ID** (mã chấm công trên MCC), phòng ban, chức vụ, ca mặc định, trạng thái làm việc (Đang làm việc, Thử việc, Nghỉ thai sản, Đã nghỉ việc), lịch sử điều chuyển phòng ban/ca.
- **FR-03.3**: Import/Export danh sách nhân viên qua Excel kèm báo lỗi chi tiết theo từng dòng.
- **FR-03.4**: Đồng bộ **2 chiều** thông tin nhân viên (Mã NV/Enroll ID, Tên, Thẻ từ, Vân tay, Khuôn mặt nếu MCC hỗ trợ) giữa phần mềm và MCC.
- **FR-03.5**: **Thùng rác & Xóa trên MCC**: Xóa nhiều nhân viên trên phần mềm sẽ chuyển vào danh sách "Nhân viên đã xóa"; từ đây HR có thể chọn **Khôi phục** hoặc **Xóa hẳn trên MCC**.

### FR-04: Quản lý Máy chấm công (MCC)
- **FR-04.1**: Quản lý thông tin chi tiết MCC: Mã máy, Tên máy, Serial Number (SN), Địa chỉ IP, Port, Địa chỉ MAC, Hãng/Driver, Vùng/Chi nhánh đặt máy, Mật khẩu giao tiếp (CommKey), Trạng thái Online/Offline; hỗ trợ 2 chế độ hiển thị **Grid** (icon MCC xanh/đỏ theo trạng thái) và **List**, cùng tính năng **Scan MCC** trên mạng LAN.
- **FR-04.2**: Nút **Kiểm tra kết nối** toàn bộ MCC và **Thông tin MCC** đọc trực tiếp từ phần cứng (Model, Firmware, Màn hình, IP:Port, MAC, SN, Thời gian trên MCC, số lượng/dung lượng User, Vân tay, Data chấm công).
- **FR-04.3**: Tải dữ liệu chấm công thủ công (theo dõi tiến trình realtime + nút Hủy) và tự động theo lịch (Polling / **ADMS Push** `/iclock/cdata`).
- **FR-04.4**: Modal **Tiện ích MCC** gồm: **Đồng bộ thời gian** (giờ máy chủ hoặc tự chỉnh + `± phút`), **Khởi động lại MCC**, **Xóa dữ liệu chấm công trên MCC**, **Xóa quyền quản lý (Admin) trên MCC** (tất cả thao tác nguy hiểm đều có xác nhận 2 bước).
- **FR-04.5**: Sao lưu dữ liệu chấm công ra file **`.dat`** chuẩn USB trực tiếp từ MCC.
- **FR-04.6**: Ghi nhận lỗi kết nối và lịch sử sự kiện MCC vào `system_logs` (`device_error`, `attendance`).

### FR-05: Dữ liệu Chấm công & Động cơ Tính công
- **FR-05.1**: Lưu tách biệt **Raw Logs** (bất biến từ MCC) và **Processed Timesheet** (bảng công đã tính).
- **FR-05.2**: Chống quẹt trùng (anti-duplicate/debounce trong khoảng thời gian cấu hình) và xác định Vào/Ra linh hoạt.
- **FR-05.3**: Hỗ trợ đa dạng loại ca: **Ca hành chính cố định**, **Ca linh hoạt** (đủ số giờ quy định), **Ca kíp / Ca đêm qua 0h sáng**.
- **FR-05.4**: Áp dụng quy tắc đi muộn/về sớm (grace period, làm tròn phút, mức trừ công), tính tăng ca (**OT** ngày thường, cuối tuần, ngày lễ), quản lý quỹ phép năm, nghỉ bù, ngày lễ.
- **FR-05.5**: Cho phép HR chỉnh sửa/bổ sung giờ công thủ công (bắt buộc nhập lý do, lưu vào Audit Log) và chạy tính lại công (**Recalculate**) hàng loạt.
- **FR-05.6**: Chốt bảng công tháng (**Khóa công**) để ngăn chỉnh sửa ngoài ý muốn trước khi tính lương.

### FR-06: Quản lý Sao lưu & Cấu hình Tự động
- **FR-06.1**: Sao lưu Database thủ công & tự động theo lịch (hàng ngày/tuần) ra file nén (`.zip`/`.bak`/`.sql`) kèm **Retention Policy** (giữ N bản gần nhất).
- **FR-06.2**: Phục hồi Database (Restore) trực tiếp từ giao diện hoặc tải file backup về máy.
- **FR-06.3**: **Sao lưu file `.dat` gốc từ MCC**: Trích xuất dữ liệu gốc (data + user + vân tay + hình ảnh khuôn mặt) thành file `.dat` chuẩn để có thể chép vào USB import trực tiếp lại lên MCC.
- **FR-06.4**: Cấu hình bộ lập lịch tự động (Scheduler): Chu kỳ đồng bộ MCC, giờ tự động tính công cuối ngày.

### FR-07: Báo cáo
- **FR-07.1**: Bảng chấm công tổng hợp tháng dạng **ma trận ngày 1..31** theo từng nhân viên với ký hiệu công (X, P, KL, OT...).
- **FR-07.2**: Báo cáo chi tiết giờ vào/ra hàng ngày, tổng hợp đi muộn / về sớm / quên chấm công.
- **FR-07.3**: Báo cáo tổng hợp tăng ca (OT), nghỉ phép, quỹ phép năm và báo cáo Raw Logs đối soát.
- **FR-07.4**: Xuất định dạng **Excel (`.xlsx`)** và **PDF** định dạng đẹp sẵn sàng in, cho phép tùy biến cột và gắn tiêu đề/logo công ty.

### FR-08: Cài đặt Hệ thống, Thông báo & Log
- **FR-08.1**: Thông tin doanh nghiệp (Tên công ty, Logo, Địa chỉ, MST, SĐT).
- **FR-08.2**: Giao diện: Light/Dark Mode, **Chọn màu chủ đạo theo sở thích (`[Xanh]`, `[Đỏ]`...)**, Đa ngôn ngữ (Vi/En), Định dạng ngày giờ & Timezone.
- **FR-08.3**: Quy tắc chung (Ký hiệu công, Ngày chốt công hàng tháng, SMTP gửi mail).
- **FR-08.4**: Hệ thống Thông báo tương tác: Toast, Trung tâm thông báo (Icon Chuông), Progress Widget có bộ đếm số lượng tải nhân viên/tải công & nút Hủy, OS Native Notification, Modal xác nhận & cảnh báo xung đột.
- **FR-08.5**: Lưu trữ toàn bộ Log vào DB (Chấm công, Lỗi kết nối MCC, Hệ thống, **Log đăng nhập**, **Log phát hiện DDoS**), phân quyền xem log chặt chẽ giữa Admin và HR, và cấu hình thời gian lưu log chỉ dành cho Admin.

---

## 2.3. Yêu cầu Phi chức năng (Non-Functional Requirements)

| Hạng mục | Chỉ tiêu yêu cầu |
| :--- | :--- |
| **Hiệu năng** | Thời gian phản hồi REST API CRUD < 100ms trên mạng LAN; Tính công lại cho 500 nhân viên x 31 ngày < 3 giây; Bảng công ma trận render mượt với Virtual Scrolling. |
| **Độ tin cậy** | Ứng dụng Desktop chạy ổn định 24/7 ở System Tray, tự phục hồi kết nối khi mất mạng tạm thời tới MCC; Raw Logs không bao giờ bị ghi đè hay mất mát. |
| **Bảo mật** | Mật khẩu hash bằng **Argon2id**; API xác thực **JWT**; Chống tấn công **DDoS / Brute-force** bằng Rate Limiting & ghi nhận Security Log; Phân quyền RBAC ở mọi endpoint. |
| **Khả năng mở rộng** | Hỗ trợ chuyển đổi Database giữa **SQLite** và **PostgreSQL** qua cấu hình; Kiến trúc `DeviceDriver` trait cho phép thêm hãng MCC mới không sửa code lõi. |
| **Trải nghiệm (UX)** | Bố cục 3 cột `15-65-20` responsive, thanh cuộn độc lập, tác vụ nặng chạy nền không khóa thao tác người dùng. |
