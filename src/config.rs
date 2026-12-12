//! Konfigurasi aplikasi dari environment variable.

use std::{net::IpAddr, time::Duration};

use anyhow::{Context, Result};
use url::Url;

use crate::error::AppError;

#[derive(Debug, Clone)]
pub struct Config {
    pub host: IpAddr,
    pub port: u16,
    pub otakudesu_base_url: Url,
    pub http_timeout: Duration,
    pub cache_ttl: Duration,
    pub cache_capacity: u64,
    pub cors_allow_origin: Option<String>,
    pub user_agent: String,
    /// Kunci akses. Kalau diisi, semua endpoint data butuh header yang cocok.
    pub api_key: Option<String>,
    /// True saat berjalan di Vercel, dipakai untuk mengaktifkan proteksi ketat.
    pub is_vercel: bool,
    /// Percaya header `x-forwarded-for`/`x-real-ip` untuk menentukan IP client.
    pub trust_proxy: bool,
    /// Batas request per IP per menit. 0 berarti tanpa batas.
    pub rate_limit_per_min: u32,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        dotenvy::dotenv().ok();

        let host = env_string("KAZE_HOST")
            .unwrap_or_else(|| "0.0.0.0".to_string())
            .parse()
            .context("KAZE_HOST harus berupa alamat IP yang valid")?;

        let port = env_optional("KAZE_PORT")
            .or_else(|| env_optional("PORT"))
            .map(|value| value.parse::<u16>())
            .transpose()
            .context("KAZE_PORT/PORT harus berupa angka 1-65535")?
            .unwrap_or(3000);

        let otakudesu_base_url = Url::parse(
            &env_optional("KAZE_OTAKUDESU_BASE_URL")
                .unwrap_or_else(|| "https://otakudesu.blog".to_string()),
        )
        .context("KAZE_OTAKUDESU_BASE_URL harus berupa URL yang valid")?;

        let http_timeout = duration_from_env("KAZE_HTTP_TIMEOUT_SECS", 25)?;
        let cache_ttl = duration_from_env("KAZE_CACHE_TTL_SECS", 300)?;

        let cache_capacity = env_optional("KAZE_CACHE_CAPACITY")
            .map(|value| value.parse::<u64>())
            .transpose()
            .context("KAZE_CACHE_CAPACITY harus berupa angka positif")?
            .filter(|value| *value > 0)
            .unwrap_or(512);

        let cors_allow_origin = env_optional("KAZE_CORS_ALLOW_ORIGIN");

        let user_agent = env_optional("KAZE_USER_AGENT").unwrap_or_else(|| {
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 KazeAnimeAPI/0.1"
                .to_string()
        });

        let is_vercel = env_optional("VERCEL").is_some_and(|value| value == "1")
            || env_optional("VERCEL_ENV").is_some();

        let api_key = env_optional("KAZE_API_KEY");
        if let Some(key) = &api_key {
            anyhow::ensure!(
                key.len() >= 16,
                "KAZE_API_KEY minimal 16 karakter agar tidak mudah ditebak"
            );
        }

        let trust_proxy = env_optional("KAZE_TRUST_PROXY")
            .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
            .unwrap_or(is_vercel);

        let rate_limit_per_min = env_optional("KAZE_RATE_LIMIT_PER_MIN")
            .map(|value| value.parse::<u32>())
            .transpose()
            .context("KAZE_RATE_LIMIT_PER_MIN harus berupa angka 0 atau lebih")?
            .unwrap_or(90);

        Ok(Self {
            host,
            port,
            otakudesu_base_url,
            http_timeout,
            cache_ttl,
            cache_capacity,
            cors_allow_origin,
            user_agent,
            api_key,
            is_vercel,
            trust_proxy,
            rate_limit_per_min,
        })
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if self.otakudesu_base_url.cannot_be_a_base() {
            return Err(AppError::Internal(
                "KAZE_OTAKUDESU_BASE_URL tidak dapat dipakai sebagai base URL".to_string(),
            ));
        }
        Ok(())
    }
}

fn duration_from_env(key: &str, default_secs: u64) -> Result<Duration> {
    let secs = env_optional(key)
        .map(|value| value.parse::<u64>())
        .transpose()
        .with_context(|| format!("{key} harus berupa angka detik"))?
        .filter(|value| *value > 0)
        .unwrap_or(default_secs);

    Ok(Duration::from_secs(secs))
}

fn env_optional(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn env_string(key: &str) -> Option<String> {
    env_optional(key)
}
