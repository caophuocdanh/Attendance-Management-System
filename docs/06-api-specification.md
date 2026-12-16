# 06. API Specification — Đặc tả API

## 6.1. Quy ước Chung
- **Base URL**: `http://<server-ip>:<port>/api/v1`
- **Authentication**: Header `Authorization: Bearer <access_token>` (trừ `/auth/login`, `/auth/refresh`, `/health`, và endpoint ADMS Push của MCC).
- **Format Phản hồi Chuẩn**:
```json
// Thành công
{
  "success": true,
  "data": { ... },
  "meta": { "page": 1, "limit": 50, "total": 240 }
}

// Lỗi
{
  "success": false,
  "error": {
    "code": "DEVICE_CONNECTION_TIMEOUT",
    "message": "Không thể kết nối MCC Cổng 1 (192.168.1.201:4370) - Kiểm tra dây mạng hoặc nguồn điện",
    "details": { "device_id": "dev_01", "timeout_ms": 5000 }
  }
}
```

---

## 6.2. Danh sách Endpoint Chính (Full REST API)

### 1. Auth & Profile
| Method | Endpoint | Quyền | Mô tả |
| :--- | :--- | :--- | :--- |
| `POST` | `/auth/login` | Public | Đăng nhập (ghi `system_logs` category `login`, áp dụng Rate Limit) |
| `POST` | `/auth/refresh` | Public | Cấp lại Access Token từ Refresh Token |
| `POST` | `/auth/logout` | Auth | Thu hồi Refresh Token |
| `GET` | `/auth/me` | Auth | Lấy thông tin user, Role & quyền hạn |

### 2. Dashboard
| Method | Endpoint | Quyền | Mô tả |
| :--- | :--- | :--- | :--- |
| `GET` | `/dashboard/summary` | All Roles | KPI trong ngày (Tổng NV, Đã chấm công, Đi muộn, Vắng, OT) |
| `GET` | `/dashboard/charts/attendance` | All Roles | Biểu đồ tỷ lệ đi làm/muộn theo tuần/tháng & phòng ban |

### 3. Phòng ban & Nhân viên
| Method | Endpoint | Quyền | Mô tả |
| :--- | :--- | :--- | :--- |
| `GET/POST` | `/departments` | HR, Admin | Danh sách phòng ban phẳng / Tạo phòng ban |
| `PUT/DELETE` | `/departments/{id}` | HR, Admin | Cập nhật / Xóa phòng ban |
| `GET/POST` | `/employees` | All (Manager theo PB) | Tìm kiếm, lọc (phòng ban, trạng thái, ca, sinh trắc học), tạo mới |
| `GET/PUT` | `/employees/{id}` | HR, Admin | Chi tiết 4 Tab (cơ bản, chấm công, sinh trắc học, lịch sử) / Cập nhật |
| `POST` | `/employees/bulk-action` | HR, Admin | Gán ca, Chuyển phòng ban, Đồng bộ xuống MCC đã chọn |
| `POST` | `/employees/bulk-delete` | HR, Admin | Xóa mềm nhiều nhân viên -> đưa vào **Thùng rác MCC** |
| `GET` | `/employees/trash` | HR, Admin | Danh sách nhân viên đã xóa |
| `POST` | `/employees/trash/restore` | HR, Admin | Khôi phục nhân viên từ Thùng rác |
| `POST` | `/employees/trash/purge-mcc` | HR, Admin | Xóa hẳn User/Vân tay/Khuôn mặt trên các MCC đã chọn |
| `POST` | `/employees/import` | HR, Admin | Import Excel (trả về lỗi chi tiết từng dòng nếu có) |
| `GET` | `/employees/export` | All | Xuất danh sách nhân viên ra Excel |

### 4. Máy chấm công (MCC)
| Method | Endpoint | Quyền | Mô tả |
| :--- | :--- | :--- | :--- |
| `GET/POST` | `/devices` | HR, Admin | Danh sách MCC (Mã, SN, IP, MAC, trạng thái) / Thêm MCC |
| `PUT/DELETE` | `/devices/{id}` | Admin, HR | Cập nhật / Xóa MCC |
| `GET` | `/devices/{id}/info` | HR, Admin | Đọc thông số phần cứng trực tiếp (Model, Màn hình, Thời gian MCC, User/Vân tay/Data) |
| `POST` | `/devices/{id}/test` | HR, Admin | Test kết nối trực tiếp tới MCC (tự động cập nhật SN/MAC) |
| `POST` | `/devices/test-all` | HR, Admin | Kiểm tra kết nối đồng loạt tất cả MCC |
| `GET` | `/devices/network-subnets` | All | Liệt kê dải mạng LAN của máy chủ phục vụ Scan |
| `POST` | `/devices/scan` | HR, Admin | Quét dải IP LAN tìm MCC đang mở cổng |
| `POST` | `/devices/{id}/sync-time` | HR, Admin | Đồng bộ giờ thực hoặc giờ tùy chỉnh kèm `offset_minutes` (`± phút`) |
| `POST` | `/devices/{id}/pull-logs` | HR, Admin | Khởi chạy tác vụ nền tải log (trả về `job_id` để theo dõi SSE) |
| `POST` | `/devices/{id}/sync-employees` | HR, Admin | Đồng bộ 2 chiều nhân viên (`direction`: `push`/`pull`, `conflict`: `overwrite`/`skip`) |
| `POST` | `/devices/{id}/backup-dat` | HR, Admin | Trích xuất & tải trực tiếp file `.dat` chuẩn USB từ MCC |
| `POST` | `/devices/{id}/reboot` | Admin, HR | Khởi động lại MCC |
| `POST` | `/devices/{id}/clear-logs` | Admin | Xóa dữ liệu chấm công trên MCC (yêu cầu xác nhận) |
| `POST` | `/devices/{id}/clear-admins` | Admin | Xóa quyền quản lý (Admin) trên MCC (yêu cầu xác nhận) |
| `POST` | `/jobs/{job_id}/cancel` | HR, Admin | Hủy tác vụ tải công / đồng bộ đang chạy |
| `GET/POST` | `/iclock/cdata`, `/iclock/getrequest` | Public (MCC) | Endpoint ADMS Push nhận dữ liệu chấm công realtime từ MCC theo `SN` |

### 5. Ca làm việc, Dữ liệu chấm công & Báo cáo
| Method | Endpoint | Quyền | Mô tả |
| :--- | :--- | :--- | :--- |
| `GET/POST/PUT/DELETE` | `/shifts` | HR, Admin | Quản lý ca hành chính, linh hoạt, ca đêm & quy tắc làm tròn/OT |
| `GET` | `/attendance/raw` | All | Xem dữ liệu thô bất biến (lọc theo ngày, MCC, NV) |
| `GET` | `/attendance/timesheets` | All | Xem bảng công đã tính |
| `PUT` | `/attendance/timesheets/{id}` | HR, Admin | Sửa/bổ sung công thủ công (bắt buộc `reason` -> ghi Audit Log) |
| `POST` | `/attendance/recalculate` | HR, Admin | Tính lại công hàng loạt theo khoảng ngày/phòng ban |
| `POST` | `/attendance/close-month` | HR, Admin | Chốt & khóa bảng công tháng (`YYYY-MM`) |
| `GET/POST` | `/leaves` | All | Quản lý đơn nghỉ phép / OT |
| `POST` | `/reports/export` | All | Xuất báo cáo (`type`: `monthly_matrix` \| `daily_detail` \| `ot_leave` \| `raw`, `format`: `xlsx` \| `pdf`) |

### 6. Sao lưu, Thông báo, Log & Cài đặt
| Method | Endpoint | Quyền | Mô tả |
| :--- | :--- | :--- | :--- |
| `GET/POST` | `/backups` | Admin, HR | Danh sách bản sao lưu DB & `.dat` / Tạo backup thủ công |
| `GET` | `/backups/{id}/download` | Admin, HR | Tải file backup hoặc gói `.dat` USB |
| `POST` | `/backups/{id}/restore` | Admin | Phục hồi Database từ bản backup |
| `GET` | `/notifications` | All | Danh sách thông báo (Icon Chuông) & số chưa đọc |
| `POST` | `/notifications/mark-read` | All | Đánh dấu đã đọc |
| `GET` | `/logs` | **Phân quyền** | Admin xem tất cả (`login`, `ddos`, `system`, `device_error`, `attendance`); HR chỉ xem `attendance` & `device_error` |
| `GET/PUT` | `/settings` | Admin (HR đọc) | Thông tin công ty, Theme Color, Ngôn ngữ, Ký hiệu công, **Retention Log (chỉ Admin)** |

---

## 6.3. Kênh Realtime (SSE / WebSocket: `/api/v1/events`)
Các sự kiện đẩy từ Backend xuống Webapp (hiển thị ở Cột Phải & Progress Widget):
- `checkin_live`: `{ employee_name, enroll_id, device_name, punch_time, verify_mode }`
- `sync_progress`: `{ job_id, type, device_name, current, total, added, skipped, errors, status }`
- `device_status`: `{ device_id, status: "online" | "offline", last_error }`
- `error_log`: `{ time, category, message }` (đẩy vào Tab Log lỗi `[time] error`)
- `notification_new`: `{ id, title, message, level }`

---

## 6.4. Tauri IPC Commands (Desktop Server Control Panel)
- `get_server_status()`: Trả về trạng thái Axum Server, Scheduler, DB connection, Port, danh sách IP LAN.
- `toggle_service(service_name, enabled)`: Bật/Tắt API Server hoặc Scheduler.
- `update_server_config(port, db_type, db_url)`: Lưu cấu hình & khởi động lại dịch vụ.
- `reset_admin_password(new_password)`: Đổi mật khẩu Admin gốc trực tiếp từ máy chủ.
- `set_autostart(enabled)`: Bật/Tắt khởi động cùng Windows.
