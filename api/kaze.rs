//! Entry point untuk Vercel Functions (runtime Rust native).
//!
//! Logika aplikasi tetap di library. File ini hanya pembungkus tipis supaya
//! router Axum bisa dijalankan di serverless tanpa mengubah `src/main.rs`.
//!
//! Satu hal yang penting: proyek ini sengaja **tanpa framework preset** di
//! Vercel. Preset `Rust` menganggap entrypoint-nya `src/main.rs` dan mematikan
//! deteksi `api/**/*.rs`, sehingga yang jalan malah server lokal yang tidak
//! berbicara protokol function Vercel.

use axum::{http::StatusCode, response::Json, Router};
use kaze_anime_api::{build_app, config::Config, init_tracing};
use serde_json::json;
use tower::ServiceBuilder;
use vercel_runtime::{axum::VercelLayer, Error};

#[tokio::main]
async fn main() -> Result<(), Error> {
    init_tracing();

    // Jangan biarkan salah set environment membuat seluruh function mati.
    // Kalau konfigurasi tidak valid, tetap sediakan router yang menjawab 503
    // supaya penyebabnya kelihatan dari response dan log.
    let app = match start_app() {
        Ok(app) => app,
        Err(message) => {
            tracing::error!(%message, "konfigurasi tidak valid, memakai fallback 503");
            unavailable_app()
        }
    };

    let app = ServiceBuilder::new().layer(VercelLayer::new()).service(app);

    vercel_runtime::run(app).await
}

fn start_app() -> Result<Router, String> {
    let config = Config::from_env().map_err(|error| error.to_string())?;
    config.validate().map_err(|error| error.to_string())?;
    build_app(&config).map_err(|error| error.to_string())
}

fn unavailable_app() -> Router {
    Router::new().fallback(|| async {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "success": false,
                "message": "Konfigurasi server tidak valid. Periksa environment variable.",
                "error": { "code": "UNAVAILABLE" }
            })),
        )
    })
}
