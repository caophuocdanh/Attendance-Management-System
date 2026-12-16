use crate::{build_router, rate_limit::RateLimiter, scheduler::spawn_schedulers, AppState};
use anyhow::Result;
use db_layer::{DbConfig, DbPool};
use shared_types::SseEventPayload;
use std::{net::SocketAddr, path::PathBuf, sync::Arc};
use tokio::sync::{broadcast, oneshot, Mutex};
use tokio_util::sync::CancellationToken;

pub struct ServerController {
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    scheduler_cancel: Mutex<Option<CancellationToken>>,
    running: Mutex<bool>,
    port: Mutex<u16>,
    db_pool: Mutex<Option<DbPool>>,
    last_error: Mutex<Option<String>>,
}

impl ServerController {
    pub fn new(initial_port: u16) -> Self {
        Self {
            shutdown_tx: Mutex::new(None),
            scheduler_cancel: Mutex::new(None),
            running: Mutex::new(false),
            port: Mutex::new(initial_port),
            db_pool: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    pub async fn is_running(&self) -> bool {
        *self.running.lock().await
    }

    pub async fn current_port(&self) -> u16 {
        *self.port.lock().await
    }

    pub async fn db_pool(&self) -> Option<DbPool> {
        self.db_pool.lock().await.clone()
    }

    pub async fn last_error(&self) -> Option<String> {
        self.last_error.lock().await.clone()
    }

    pub async fn set_error(&self, err: Option<String>) {
        *self.last_error.lock().await = err;
    }

    pub async fn start(
        &self,
        db_config: DbConfig,
        migrations_root: PathBuf,
        port: u16,
        jwt_secret: String,
    ) -> Result<()> {
        self.start_with_options(db_config, migrations_root, port, jwt_secret, true, false)
            .await
    }

    pub async fn start_with_options(
        &self,
        db_config: DbConfig,
        migrations_root: PathBuf,
        port: u16,
        jwt_secret: String,
        allow_remote: bool,
        trust_proxy: bool,
    ) -> Result<()> {
        if *self.running.lock().await {
            return Ok(());
        }

        let db = DbPool::connect(&db_config, &migrations_root).await?;
        *self.db_pool.lock().await = Some(db.clone());
        *self.port.lock().await = port;

        let (event_tx, _) = broadcast::channel::<SseEventPayload>(256);
        let state = Arc::new(AppState {
            db,
            jwt_secret,
            jwt_access_expires_minutes: 30,
            jwt_refresh_expires_days: 7,
            rate_limiter: RateLimiter::new(20, 40).with_trust_proxy(trust_proxy),
            event_tx,
            job_manager: crate::devices::JobManager::default(),
            backup_dir: PathBuf::from("data").join("backups"),
        });

        let sched_cancel = CancellationToken::new();
        *self.scheduler_cancel.lock().await = Some(sched_cancel.clone());
        spawn_schedulers(state.clone(), sched_cancel);

        let app = build_router(state);
        let bind_ip = if allow_remote {
            [0, 0, 0, 0]
        } else {
            [127, 0, 0, 1]
        };
        let addr = SocketAddr::from((bind_ip, port));
        let listener = tokio::net::TcpListener::bind(addr).await?;

        let (tx, rx) = oneshot::channel::<()>();
        *self.shutdown_tx.lock().await = Some(tx);
        *self.running.lock().await = true;
        *self.last_error.lock().await = None;

        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await;
        });

        Ok(())
    }

    pub async fn stop(&self) {
        if let Some(cancel) = self.scheduler_cancel.lock().await.take() {
            cancel.cancel();
        }
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        *self.running.lock().await = false;
    }
}
