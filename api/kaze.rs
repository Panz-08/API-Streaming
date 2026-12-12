//! Entry point untuk Vercel Functions (runtime Rust native).
//!
//! Logika aplikasi tetap di library. File ini hanya pembungkus tipis supaya
//! router Axum bisa dijalankan di serverless tanpa mengubah `src/main.rs`.

use kaze_anime_api::{build_app, config::Config, init_tracing};
use tower::ServiceBuilder;
use vercel_runtime::{axum::VercelLayer, Error};

#[tokio::main]
async fn main() -> Result<(), Error> {
    init_tracing();

    let config = Config::from_env().map_err(|error| error.to_string())?;
    config.validate().map_err(|error| error.to_string())?;

    let app = build_app(&config).map_err(|error| error.to_string())?;

    let app = ServiceBuilder::new().layer(VercelLayer::new()).service(app);

    vercel_runtime::run(app).await
}
