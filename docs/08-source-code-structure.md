# 08. Source Code Structure — Cấu trúc Source Code

Dự án được tổ chức theo mô hình **Monorepo** kết hợp **Cargo Workspace (Rust)** và **PNPM Workspace (TypeScript/React)**.

---

## 8.1. Cây Thư mục Dự án

```text
phan-mem-cham-cong/
├── Cargo.toml                        # Cargo workspace root
├── pnpm-workspace.yaml               # PNPM workspace root
├── package.json
├── .env.example                      # Mẫu biến môi trường (DB_TYPE, PORT, JWT_SECRET...)
├── docs/                             # Bộ tài liệu kỹ thuật (01..10 + README.md)
│
├── crates/                           # Các thư viện & dịch vụ Rust Backend
│   ├── shared-types/                 # Structs, Enums, DTOs dùng chung (Serde)
│   ├── db-layer/                     # SQLx Repositories & Dialect (SQLite + PostgreSQL)
│   ├── device-drivers/               # Trait DeviceDriver + ZKTeco (TCP/ADMS) + Hikvision + USB .dat
│   ├── attendance-engine/            # Thuật toán Debounce, Ca đêm, OT, Phép, Làm tròn
│   ├── report-generator/             # Xuất Excel (.xlsx) & PDF
│   └── server-core/                  # Axum REST API, SSE Event Bus, JWT/RBAC, Anti-DDoS, Scheduler, rust-embed
│
├── src-tauri/                        # Ứng dụng Desktop Tauri v2 (Server Control Panel)
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── icons/
│   └── src/
│       ├── main.rs                   # Entry point
│       ├── lib.rs                    # Khởi tạo Tauri, System Tray, Autostart, nhúng server-core
│       ├── commands.rs               # Tauri IPC Commands (Start/Stop, Config DB/Port, Reset Pass)
│       └── tray.rs                   # Quản lý menu & sự kiện System Tray
│
├── apps/
│   ├── web-admin/                    # Webapp React + TypeScript + Vite + TailwindCSS (Bố cục 15-65-20)
│   │   ├── package.json
│   │   ├── vite.config.ts
│   │   └── src/
│   │       ├── app/                  # Router, Providers (QueryClient, ThemeProvider, SSEProvider)
│   │       ├── layouts/              # ThreeColumnLayout.tsx (15-65-20, Collapse, Responsive)
│   │       ├── components/           # UI Kit dùng chung (Toast, Modal, ProgressWidget, DataTable)
│   │       ├── features/             # Tổ chức theo từng nghiệp vụ
│   │       │   ├── auth/
│   │       │   ├── dashboard/        # KPI, Live Feed, Charts, Error Log
│   │       │   ├── departments/
│   │       │   ├── employees/        # List, Filter, Drawer 4 Tab, Bulk Actions, Trash MCC
│   │       │   ├── devices/          # MCC List, Test, Sync Time ±m, Backup .dat
│   │       │   ├── attendance/       # Raw Logs, Timesheets, Adjust + Audit, Recalculate, Close
│   │       │   ├── reports/          # Monthly Matrix, Excel/PDF Export
│   │       │   ├── backups/          # DB Backup/Restore, .dat Archive, Scheduler
│   │       │   ├── notifications/    # Bell Center, Right Panel Tabs
│   │       │   └── settings/         # Company Info, Theme Color Picker, Users/RBAC, Retention, Logs
│   │       └── lib/                  # Axios/Fetch client, Formatters, Constants
│   │
│   └── desktop-panel/                # UI gọn nhẹ cho cửa sổ Tauri Server Control Panel
│       └── src/                      # ControlPanel.tsx (Service switches, DB/Port config, QR LAN)
│
├── migrations/
│   ├── sqlite/                       # SQL migrations cho SQLite
│   └── postgres/                     # SQL migrations cho PostgreSQL
│
└── scripts/                          # Script build All-in-One, kiểm thử, đóng gói
```

---

## 8.2. Quy tắc Phụ thuộc (Dependency Rule)
- `shared-types` không phụ thuộc vào bất kỳ crate nội bộ nào.
- `attendance-engine` và `device-drivers` chỉ phụ thuộc `shared-types` (dễ viết Unit Test độc lập không cần DB).
- `db-layer` phụ thuộc `shared-types`.
- `server-core` kết nối `db-layer`, `device-drivers`, `attendance-engine`, `report-generator` và nhúng `apps/web-admin/dist`.
- `src-tauri` điều phối `server-core` và phục vụ `apps/desktop-panel`.
