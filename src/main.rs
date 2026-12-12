use std::net::SocketAddr;

use anyhow::{Context, Result};
use kaze_anime_api::{build_app, config::Config, init_tracing};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();

    let config = Config::from_env().context("gagal membaca konfigurasi")?;
    config.validate().map_err(|error| anyhow::anyhow!(error))?;

    let app = build_app(&config).map_err(|error| anyhow::anyhow!(error))?;

    let address = (config.host, config.port);
    let listener = TcpListener::bind(address)
        .await
        .with_context(|| format!("gagal bind ke {}:{}", config.host, config.port))?;

    tracing::info!(
        host = %config.host,
        port = config.port,
        version = kaze_anime_api::VERSION,
        auth = config.api_key.is_some(),
        "Kaze Anime API berjalan"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("server berhenti tidak normal")?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("gagal memasang handler Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("gagal memasang handler SIGTERM")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("menghentikan server...");
}
