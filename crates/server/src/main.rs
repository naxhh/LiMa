use std::{env, net::SocketAddr};

use tokio::net::TcpListener;

mod app;
mod archive;
mod auth;
mod backups;
mod bundles;
mod collection_sync;
mod mcp;
mod models;
mod openapi;
mod routes;
mod state;
#[cfg(test)]
mod tests;
mod trash;
mod update;
mod uploads;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let server_port = env::var("LIMA_SERVER_PORT").unwrap_or_else(|_| "6767".to_string());
    let paths = lima_domain::config::Paths::from_env();
    for dir in paths.required_dirs() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    }
    tracing::info!(
        "Library: {} | State: {} | UI: {}",
        paths.library.display(),
        paths.state.display(),
        paths.ui.display()
    );

    let db = lima_db::Db::connect(&paths.database_url).await?;
    db.migrate().await?;

    let mut args = env::args().skip(1);
    if args.next().as_deref() == Some("reset-password") {
        if let Err(message) = reset_password(&db, args.next()).await {
            eprintln!("{message}");
            std::process::exit(1);
        }
        return Ok(());
    }

    lima_db::queries::collections::ensure_all_favourites(db.pool(), &backups::now()).await?;
    // LIMA_ADMIN_PASSWORD is only read here, when the admin has no password yet.
    let configured = env::var("LIMA_ADMIN_PASSWORD")
        .ok()
        .filter(|p| !p.is_empty());
    auth::bootstrap::log_first_passwords(
        &auth::bootstrap::ensure_first_passwords(db.pool(), configured.as_deref()).await?,
    );

    let settings = state::Settings::from_env();
    let state = state::AppState::new(db, paths, &settings).await?;
    start_background_tasks(&state, &settings).await;
    let pool = state.db.pool().clone();

    let addr: SocketAddr = format!("0.0.0.0:{server_port}").parse()?;
    tracing::info!("LIMA server started in port {server_port}");
    let listener = TcpListener::bind(addr).await?;

    // On SIGTERM or Ctrl-C the server stops accepting connections and lets in-flight requests
    // finish, but for at most SHUTDOWN_GRACE (a container engine kills after 10s by default).
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serve = axum::serve(
        listener,
        app::router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        let _ = stop_tx.send(());
    });
    tokio::select! {
        result = serve => result?,
        _ = async {
            let _ = stop_rx.await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => tracing::warn!("Requests still running after {SHUTDOWN_GRACE:?}, stopping anyway"),
    }

    // The background tasks die with the runtime. Closing the pool checkpoints the SQLite WAL.
    pool.close().await;
    tracing::info!("LIMA server stopped");
    Ok(())
}

const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(8);

/// Resolves on SIGTERM (`docker stop`) or Ctrl-C.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sigterm) => {
                sigterm.recv().await;
            }
            Err(e) => {
                tracing::warn!("Cannot listen for SIGTERM: {e}");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, finishing requests");
}

/// `lima-server reset-password <username>`: prints a new random password, once.
async fn reset_password(db: &lima_db::Db, username: Option<String>) -> Result<(), String> {
    let Some(username) = username else {
        return Err("usage: lima-server reset-password <username>".to_string());
    };
    match auth::bootstrap::reset_password(db.pool(), &username).await {
        Ok(password) => {
            println!("New password for \"{username}\": {password}");
            println!(
                "It must be changed at the next sign in. All sessions of this user were signed out."
            );
            Ok(())
        }
        Err(auth::bootstrap::ResetError::UnknownUser) => {
            Err(format!("No user named \"{username}\""))
        }
        Err(auth::bootstrap::ResetError::Other(e)) => Err(e),
    }
}

/// The watcher, automatic backups, trash purging and collection syncs.
async fn start_background_tasks(state: &state::AppState, settings: &state::Settings) {
    uploads::spawn_cleanup(state.clone());

    if settings.watcher {
        state
            .sync
            .start_watcher(lima_indexer::sync::WatcherConfig::default());
    } else {
        tracing::info!("Library watcher disabled (LIMA_WATCHER)");
    }

    // Thumbnails are cached on disk. When their format changed, one scan rebuilds them.
    if lima_indexer::thumbnails::needs_refresh(&state.paths.thumbnails()) {
        tracing::info!("Regenerating thumbnails made by an older version");
        let sync = state.sync.clone();
        tokio::spawn(async move {
            loop {
                match sync
                    .start(
                        lima_indexer::sync::SyncMode::Incremental,
                        lima_indexer::sync::SyncReason::Scheduled,
                    )
                    .await
                {
                    Ok(_) => break,
                    Err(lima_indexer::sync::StartSyncError::AlreadyRunning { .. }) => {
                        sync.wait_idle().await
                    }
                    Err(lima_indexer::sync::StartSyncError::Db(e)) => {
                        tracing::warn!("Could not start the thumbnail refresh scan: {e}");
                        break;
                    }
                }
            }
        });
    }

    match settings.disk.min_free() {
        0 => tracing::info!("Free disk space is not checked (LIMA_MIN_FREE_BYTES=0)"),
        bytes => tracing::info!(
            "Uploads and imports are refused when they would leave less than {} MiB free",
            bytes / (1024 * 1024)
        ),
    }

    match settings.auto_backup {
        Some(cfg) => {
            tracing::info!(
                "Metadata backups every {}h into {} (keeping {})",
                cfg.interval.as_secs() / 3600,
                state.paths.backups.display(),
                cfg.keep
            );
            backups::spawn_auto_backup(state.db.pool().clone(), state.paths.backups.clone(), cfg);
        }
        None => {
            tracing::info!("Automatic metadata backups disabled (LIMA_BACKUP_INTERVAL_HOURS=0)")
        }
    }

    if settings.trash_days > 0 {
        tracing::info!(
            "Deleted projects stay in the trash for {} days",
            settings.trash_days
        );
        trash::spawn_auto_purge(state.clone(), settings.trash_days);
    } else {
        tracing::info!("Trash disabled (LIMA_TRASH_DAYS=0): deletes are final");
    }

    if let Err(e) = lima_db::queries::collection_sources::fail_interrupted_runs(
        state.db.pool(),
        &backups::now(),
    )
    .await
    {
        tracing::warn!("Could not close interrupted collection syncs: {e}");
    }
    if settings.collection_sync_hours > 0 {
        collection_sync::spawn_scheduler(state.clone(), settings.collection_sync_hours);
    }
}
