# Bộ Tài liệu Kỹ thuật — Phần mềm Chấm công (Attendance Management System)

Chào mừng bạn đến với kho tài liệu kỹ thuật chính thức của **Phần mềm Chấm công** (kiến trúc **All-in-One Rust Tauri Desktop + Axum Full REST API + SQLx Dual-DB + React Webapp**).

Bộ tài liệu này được xây dựng dựa trên toàn bộ yêu cầu nghiệp vụ, kiến trúc và thiết kế trải nghiệm người dùng đã thống nhất, đóng vai trò là **nguồn chân lý duy nhất (Single Source of Truth)** cho quá trình phát triển, kiểm thử, triển khai và bảo trì.

---

## Mục lục Tài liệu

| STT | Tài liệu | Nội dung chính | Đối tượng đọc chính |
| :-: | :--- | :--- | :--- |
| 01 | [01-project-overview.md](./01-project-overview.md) | **Tổng quan dự án**: Bối cảnh, mục tiêu, phạm vi (In/Out-scope), mô hình vận hành LAN & Tech Stack | Tất cả thành viên, PO/PM |
| 02 | [02-project-specification.md](./02-project-specification.md) | **Đặc tả yêu cầu**: Vai trò RBAC, yêu cầu chức năng (FR) 8 phân hệ, yêu cầu phi chức năng (NFR) | BA, Dev, QA |
| 03 | [03-business-workflow.md](./03-business-workflow.md) | **Quy trình nghiệp vụ**: Sơ đồ luồng đồng bộ 2 chiều MCC, Xóa mềm/Thùng rác MCC, Tính công ca đêm, Backup `.dat`/DB | BA, Backend Dev, QA |
| 04 | [04-system-architecture.md](./04-system-architecture.md) | **Kiến trúc hệ thống**: Tauri Control Panel, Axum Embedded Server, Dual-DB, Plugin MCC, Bảo mật Anti-DDoS, Build & Deploy | Architect, Backend, DevOps |
| 05 | [05-database-design.md](./05-database-design.md) | **Thiết kế CSDL**: Sơ đồ ERD, thiết kế 18 bảng, Index, chiến lược tương thích kép **SQLite & PostgreSQL** | Backend Dev, DBA |
| 06 | [06-api-specification.md](./06-api-specification.md) | **Đặc tả API**: Full REST API (`/api/v1/*`), Realtime WebSocket/SSE (`/api/v1/events`), ADMS Push, Tauri IPC | Backend Dev, Frontend Dev |
| 07 | [07-ui-ux-specification.md](./07-ui-ux-specification.md) | **Đặc tả Giao diện (UI/UX)**: Bố cục 3 cột **15% - 65% - 20%**, Desktop Control Panel, Employee Drawer 4 Tab, Thông báo & Progress | Frontend Dev, UI/UX, QA |
| 08 | [08-source-code-structure.md](./08-source-code-structure.md) | **Cấu trúc Source Code**: Monorepo Cargo Workspace + Vite React Feature-based + Migrations & Scripts | Backend Dev, Frontend Dev |
| 09 | [09-mvp-roadmap.md](./09-mvp-roadmap.md) | **Kế hoạch phát triển (MVP Roadmap)**: Lộ trình 4 Phase, Definition of Done, SemVer, Changelog & Quy trình bảo trì | PM, Tech Lead, Dev |
| 10 | [10-test-plan.md](./10-test-plan.md) | **Kế hoạch kiểm thử (Test Plan)**: Unit/Integration/Mock MCC/E2E Test, Ma trận Test Case trọng yếu, Tiêu chí Go-Live | QA, Backend Dev, Frontend Dev |

---

## Quy ước trong bộ tài liệu
- **Ngôn ngữ**: Tiếng Việt, giữ nguyên các thuật ngữ kỹ thuật phổ biến (REST API, JWT, SSE, RBAC, Raw Logs, Enroll ID, Audit Log...).
- **MCC**: Máy chấm công vật lý (ZKTeco, Hikvision, Dahua...).
- **Enroll ID**: Mã chấm công định danh của nhân viên trên máy chấm công vật lý.
- **Tỷ lệ 15-65-20**: Bố cục 3 cột mặc định trên màn hình Desktop của Webapp (15% Menu trái, 65% Nội dung giữa, 20% Thông tin & Thông báo bên phải).
