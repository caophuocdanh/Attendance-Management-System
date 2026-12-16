#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod tray;

use commands::{
    build_db_config, close_firewall_port, get_server_status, open_firewall_port, open_webapp,
    reset_admin_password, set_autostart, test_db_connection, toggle_api_server,
    update_server_config, AppConfigState, DesktopState,
};
use server_core::controller::ServerController;
use std::sync::Arc;
use tauri::WindowEvent;
use tauri_plugin_autostart::MacosLauncher;
use tokio::sync::Mutex;

#[cfg(target_os = "windows")]
fn terminate_existing_instances() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let current_pid = std::process::id();
    let exe_stem = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_else(|| "desktop-app".to_string());

    let ps_script = format!(
        "$names = @('{0}', 'desktop-app', 'Attendance Control Panel', 'PhanMemChamCong') | Select-Object -Unique; \
         $procs = Get-Process -ErrorAction SilentlyContinue | Where-Object {{ $_.Id -ne {1} -and $names -contains $_.ProcessName }}; \
         if ($procs) {{ $procs | Stop-Process -Force -ErrorAction SilentlyContinue; Write-Output 'KILLED' }}",
        exe_stem.replace('\'', "''"),
        current_pid
    );

    if let Ok(output) = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("KILLED") {
            std::thread::sleep(std::time::Duration::from_millis(450));
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn terminate_existing_instances() {}

fn ensure_portable_cwd() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("migrations").exists() {
                let _ = std::env::set_current_dir(dir);
            }
        }
    }
}

fn main() {
    ensure_portable_cwd();
    terminate_existing_instances();

    let default_cfg = AppConfigState::load_or_default();
    let controller = Arc::new(ServerController::new(default_cfg.port));
    let desktop_state = DesktopState {
        controller: controller.clone(),
        config: Mutex::new(default_cfg.clone()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(desktop_state)
        .setup(move |app| {
            tray::setup_tray(app.handle())?;

            let ctrl = controller.clone();
            let cfg = default_cfg.clone();
            tauri::async_runtime::spawn(async move {
                if cfg.allow_remote && cfg.auto_firewall {
                    let _ = server_core::firewall::ensure_port_allowed(cfg.port, false);
                }
                if let Err(e) = ctrl
                    .start_with_options(
                        build_db_config(&cfg),
                        cfg.migrations_root.clone(),
                        cfg.port,
                        cfg.jwt_secret.clone(),
                        cfg.allow_remote,
                        cfg.trust_proxy,
                    )
                    .await
                {
                    ctrl.set_error(Some(format!("Lỗi khởi động Server: {}", e))).await;
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            // Đóng cửa sổ [X] sẽ ẩn xuống System Tray để Server chạy ngầm 24/7
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_server_status,
            toggle_api_server,
            update_server_config,
            open_firewall_port,
            close_firewall_port,
            reset_admin_password,
            set_autostart,
            open_webapp,
            test_db_connection,
        ])
        .run(tauri::generate_context!())
        .expect("Lỗi khởi chạy Tauri Desktop App");
}
