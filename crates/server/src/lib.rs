//! NEKOSTATUS server library (the binary in `main.rs` is a thin CLI).

pub mod auth;
pub mod config;
pub mod core;
pub mod db;
#[cfg(feature = "discord-bot")]
pub mod discord;
pub mod history;
pub mod routes;
pub mod state;

use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;

pub use config::Config;
pub use state::AppState;

/// Open the database, load state and build the router.
pub async fn build(config: Config) -> anyhow::Result<(Router, AppState)> {
    let db = db::connect(&config.database).await?;
    let state = AppState::init(config, db).await?;
    Ok((routes::router(state.clone()), state))
}

/// Periodic re-evaluation (offline detection, hysteresis commits) and
/// once-a-minute flushing of usage stats.
pub fn spawn_background(state: AppState) {
    let tick = Duration::from_secs(state.config.tick_secs);
    let st = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tick);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_flush = state::now_ms();
        loop {
            interval.tick().await;
            let now = state::now_ms();
            st.refresh(now).await;
            if now - last_flush >= 60_000 {
                st.flush(now).await;
                last_flush = now;
            }
        }
    });

    #[cfg(feature = "discord-bot")]
    match (
        state.config.discord.bot_token.clone(),
        state.config.discord.user_id,
    ) {
        (Some(token), Some(user)) if !token.trim().is_empty() => {
            tokio::spawn(discord::run(state.clone(), token, user));
        }
        _ => tracing::info!("discord bot not configured; skipping"),
    }
}

pub async fn serve(config: Config) -> anyhow::Result<()> {
    let listen = config.listen;
    let (app, state) = build(config).await?;
    spawn_background(state.clone());
    let listener = tokio::net::TcpListener::bind(listen).await?;
    tracing::info!("NEKOSTATUS listening on http://{listen}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    state.flush(state::now_ms()).await;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = term => {},
    }
    tracing::info!("shutting down");
}
