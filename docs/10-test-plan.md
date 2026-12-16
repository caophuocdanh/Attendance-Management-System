# 10. Test Plan — Kế hoạch Kiểm thử

## 10.1. Chiến lược Kiểm thử Đa tầng

| Tầng kiểm thử | Công cụ | Mục tiêu & Phạm vi |
| :--- | :--- | :--- |
| **1. Unit Test (Rust)** | `cargo test` | Kiểm thử 100% logic của `attendance-engine` (Debounce, Ca đêm qua ngày, Làm tròn, OT, Phép) và `shared-types` validation. |
| **2. Integration Test (DB & API)** | `cargo test` + `sqlx::test` + `tower::ServiceExt` | Kiểm thử đồng bộ trên cả **SQLite (in-memory/temp)** và **PostgreSQL (test container)**; test toàn bộ REST API, JWT, RBAC, và Anti-DDoS Rate Limiter. |
| **3. Device Driver Mock Test** | `MockDeviceDriver` | Giả lập MCC phản hồi chậm, timeout, đứt kết nối giữa chừng khi đang tải 1,000 log, trùng Enroll ID, và hủy tác vụ (`CancellationToken`). |
| **4. Frontend Component & E2E Test** | Vitest + Playwright | Kiểm thử bố cục **3 cột 15-65-20** (thu gọn, responsive, scrollbar độc lập), Progress Widget SSE, Bulk Actions, Thùng rác MCC, Import Excel lỗi từng dòng. |

---

## 10.2. Ma trận Test Case Trọng yếu

### A. Nghiệp vụ Tính công & Dữ liệu Thô
| ID | Kịch bản kiểm thử | Kết quả mong đợi |
| :--- | :--- | :--- |
| **TC-ATT-01** | Nhân viên quẹt thẻ 3 lần liên tiếp trong 2 phút (cấu hình Debounce = 5 phút) | `raw_attendance_logs` lưu đủ hoặc ghi nhận log; `daily_timesheets` chỉ tính 1 lần quẹt hợp lệ. |
| **TC-ATT-02** | **Ca đêm qua 0h**: Ca 22:00 hôm nay đến 06:00 sáng hôm sau; NV check-in 21:55 ngày D, check-out 06:10 ngày D+1 | Hệ thống ghép đúng 1 cặp công thuộc ngày làm việc `D`, không bị tách thành 2 ngày thiếu log. |
| **TC-ATT-03** | HR sửa giờ công thủ công nhưng để trống ô "Lý do" | API trả về `400 Validation Error`, UI highlight đỏ ô Lý do. Khi nhập đủ lý do -> lưu `timesheet_adjustments`. |
| **TC-ATT-04** | Thử sửa công hoặc Recalculate trong tháng đã bị **Chốt công (`monthly_closures`)** | Hệ thống từ chối (`403/409`) và báo lỗi "Bảng công tháng đã được khóa". |

### B. Tích hợp MCC, Thùng rác & Sao lưu `.dat`
| ID | Kịch bản kiểm thử | Kết quả mong đợi |
| :--- | :--- | :--- |
| **TC-DEV-01** | Tải 2,000 bản ghi công từ MCC và bấm **Hủy** ở bản ghi thứ 800 | Tác vụ dừng an toàn, SSE cập nhật trạng thái `Cancelled`, dữ liệu đã kéo trước đó nhất quán không rác DB. |
| **TC-DEV-02** | Đồng bộ nhân viên từ phần mềm xuống MCC gặp trùng `Enroll ID` | Hiển thị **Cảnh báo xung đột**; chọn "Bỏ qua" thì giữ nguyên user trên MCC, chọn "Ghi đè" thì cập nhật mới. |
| **TC-DEV-03** | Xóa 5 nhân viên -> Vào **Thùng rác** -> Chọn 2 người "Khôi phục", 3 người "Xóa trên MCC" | 2 người quay lại danh sách Active; 3 người bị xóa user/vân tay trên MCC và cập nhật `mcc_deleted_at`. |
| **TC-DEV-04** | Đồng bộ giờ thực với bù trừ `-3 phút` | Thời gian trên MCC bằng `ServerTime - 3 phút`. |
| **TC-BAK-01** | Chạy sao lưu file `.dat` từ MCC -> kiểm tra cấu trúc file xuất ra | Tạo được file `.dat` hợp lệ chứa user + vân tay + ảnh, có thể tải về chép USB. |

### C. Bảo mật, Phân quyền & Log
| ID | Kịch bản kiểm thử | Kết quả mong đợi |
| :--- | :--- | :--- |
| **TC-SEC-01** | Đăng nhập với tài khoản **HR**, gọi `GET /api/v1/logs?category=login` hoặc `ddos` | API trả về `403 Forbidden`; trên Tab Log lỗi của HR chỉ hiện `attendance` và `device_error`. |
| **TC-SEC-02** | Đăng nhập tài khoản **HR**, thử thay đổi `log_retention_days` trong Cài đặt | API từ chối `403 Forbidden` (chỉ Admin được cấu hình). |
| **TC-SEC-03** | Gửi liên tiếp 100 request/giây vào `/api/v1/auth/login` từ 1 IP | Rate Limiter chặn trả về `429 Too Many Requests` và ghi 1 bản ghi vào `system_logs` (`category = 'ddos'`). |

### D. Giao diện 3 Cột (15-65-20) & Desktop Control Panel
| ID | Kịch bản kiểm thử | Kết quả mong đợi |
| :--- | :--- | :--- |
| **TC-UI-01** | Mở Webapp ở độ phân giải `1440x900`, cuộn bảng nhân viên dài ở Cột Giữa | Cột Trái (20%) và Cột Phải (25%) đứng yên, chỉ Cột Giữa cuộn độc lập. |
| **TC-UI-02** | Đổi màu chủ đạo sang `[Đỏ]` và bật `Dark Mode` ở Footer Cột Trái | Toàn bộ nút bấm, active menu, badge đổi sang tông Đỏ trên nền Tối ngay lập tức. |
| **TC-UI-03** | Bấm nút đóng `[X]` cửa sổ Tauri Desktop App | App thu nhỏ xuống System Tray, Axum REST API và Webapp trên trình duyệt vẫn hoạt động bình thường. |

---

## 10.3. Tiêu chí Nghiệm thu Go-Live
1. **100%** Unit Test của `attendance-engine` pass, độ phủ code (coverage) >= 85%.
2. **100%** Integration Test pass trên cả 2 chế độ **SQLite** và **PostgreSQL**.
3. Toàn bộ Test Case mức Critical (Tính công ca đêm, Xóa MCC, Audit Log, Bảo mật RBAC/DDoS, Backup DB & `.dat`) đạt 100%.
4. Không có lỗi crash/memory leak khi chạy ngầm Tauri Desktop liên tục 72 giờ trong môi trường mạng LAN giả lập.
