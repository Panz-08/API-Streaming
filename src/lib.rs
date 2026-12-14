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
    error::{AppError, AppResult},
    providers::{animeku::Animeku, kuramanime::Kuramanime, otakudesu::Otakudesu, AnimeProvider},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Membangun router lengkap dari konfigurasi.
///
/// Dipakai oleh server lokal (`main.rs`) dan handler Vercel (`api/kaze.rs`)
/// supaya keduanya menjalankan perilaku yang sama.
///
/// Satu provider yang gagal dibuat tidak menggagalkan seluruh aplikasi; provider
/// lain tetap didaftarkan. Kalau semuanya gagal, baru aplikasi menolak jalan.
pub fn build_app(config: &Config) -> AppResult<Router> {
    config.validate()?;

    let mut providers: Vec<Arc<dyn AnimeProvider>> = Vec::new();

    match Otakudesu::new(config) {
        Ok(provider) => providers.push(Arc::new(provider)),
        Err(error) => tracing::error!(%error, "provider Otakudesu gagal disiapkan"),
    }
    match Kuramanime::new(config) {
        Ok(provider) => providers.push(Arc::new(provider)),
        Err(error) => tracing::error!(%error, "provider Kuramanime gagal disiapkan"),
    }
    match Animeku::new(config) {
        Ok(provider) => providers.push(Arc::new(provider)),
        Err(error) => tracing::error!(%error, "provider AnimeKu gagal disiapkan"),
    }

    if providers.is_empty() {
        return Err(AppError::Internal(
            "tidak ada provider yang berhasil disiapkan".to_string(),
        ));
    }

    let state = api::AppState::new(providers);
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
