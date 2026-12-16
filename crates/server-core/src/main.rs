use anyhow::Result;
use db_layer::{DbConfig, DbPool};
use server_core::{build_router, rate_limit::RateLimiter, scheduler::spawn_schedulers, AppState};
use shared_types::SseEventPayload;
use std::{net::SocketAddr, path::{Path, PathBuf}, sync::Arc};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("migrations").exists() {
                let _ = std::env::set_current_dir(dir);
            }
        }
    }
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db_type = std::env::var("DB_TYPE").unwrap_or_else(|_| "sqlite".to_string());
    let db_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://data/attendance.db?mode=rwc".to_string());

    let db_config = match db_type.as_str() {
        "postgres" => DbConfig::Postgres { url: db_url },
        _ => DbConfig::Sqlite { url: db_url },
    };

    let port: u16 = std::env::var("SERVER_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let jwt_secret = match std::env::var("JWT_SECRET") {
        Ok(s) if s.trim().len() >= 16 => s,
        _ => {
            tracing::warn!(
                "Biến môi trường JWT_SECRET chưa được cấu hình (hoặc < 16 ký tự). Đang sinh JWT secret ngẫu nhiên cho phiên chạy này."
            );
            db_layer::generate_random_secret()
        }
    };
    let trust_proxy = std::env::var("TRUST_PROXY")
        .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    let per_second: u32 = std::env::var("RATE_LIMIT_PER_SECOND")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20);
    let burst: u32 = std::env::var("RATE_LIMIT_BURST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(40);

    let db = DbPool::connect(&db_config, Path::new("migrations")).await?;
    let (event_tx, _) = broadcast::channel::<SseEventPayload>(256);
    let state = Arc::new(AppState {
        db,
        jwt_secret,
        jwt_access_expires_minutes: 30,
        jwt_refresh_expires_days: 7,
        rate_limiter: RateLimiter::new(per_second, burst).with_trust_proxy(trust_proxy),
        event_tx,
        job_manager: server_core::devices::JobManager::default(),
        backup_dir: PathBuf::from("data").join("backups"),
    });

    spawn_schedulers(state.clone(), CancellationToken::new());
    let auto_fw = std::env::var("AUTO_FIREWALL")
        .map(|v| !matches!(v.to_lowercase().as_str(), "0" | "false" | "no"))
        .unwrap_or(true);
    if auto_fw {
        let fw = server_core::firewall::ensure_port_allowed(port, false);
        tracing::info!("Windows Firewall status: {} ({})", fw.is_open, fw.message);
    }
    let app = build_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("Axum server đang lắng nghe tại http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;

    Ok(())
}
