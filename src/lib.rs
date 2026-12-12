//! Kaze Anime API
//!
//! API anime subtitle Indonesia yang berjalan mandiri. Seluruh implementasi
//! scraper, model data, routing, dan cache ditulis dari nol.

use std::sync::Arc;

use axum::Router;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

pub mod api;
pub mod config;
pub mod error;
pub mod http_client;
pub mod models;
pub mod providers;
pub mod security;
pub mod util;

use crate::{
    config::Config,
    error::AppResult,
    providers::{otakudesu::Otakudesu, AnimeProvider},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Membangun router lengkap dari konfigurasi.
///
/// Dipakai oleh server lokal (`main.rs`) dan handler Vercel (`api/kaze.rs`)
/// supaya keduanya menjalankan perilaku yang sama.
pub fn build_app(config: &Config) -> AppResult<Router> {
    let provider: Arc<dyn AnimeProvider> = Arc::new(Otakudesu::new(config)?);
    let state = api::AppState::new(vec![provider]);
    Ok(api::build_router(state, config))
}

pub fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("kaze_anime_api=info,tower_http=info"));

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .try_init();
}
