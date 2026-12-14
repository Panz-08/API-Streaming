//! Konfigurasi aplikasi dari environment variable.

use std::{net::IpAddr, time::Duration};

use anyhow::{Context, Result};
use url::Url;

use crate::error::AppError;

const DEFAULT_OTAKUDESU: &str = "https://otakudesu.show";
const DEFAULT_OTAKUDESU_FALLBACK: &str = "https://otakudesu.blog";
const DEFAULT_KURAMANIME: &str = "https://v21.kuramanime.bet";
const DEFAULT_KURAMANIME_FALLBACK: &str = "https://v9.kuramanime.blog";
const DEFAULT_ANIMEKU: &str = "https://ww2.animeku.lol";
const DEFAULT_ANIMEKU_FALLBACK: &str = "https://animeku.lol";

#[derive(Debug, Clone)]
pub struct Config {
    pub host: IpAddr,
    pub port: u16,
    pub otakudesu_base_url: Url,
    pub otakudesu_fallback_urls: Vec<Url>,
    pub kuramanime_base_url: Url,
    pub kuramanime_fallback_urls: Vec<Url>,
    pub animeku_base_url: Url,
    pub animeku_fallback_urls: Vec<Url>,
    pub http_timeout: Duration,
    pub cache_ttl: Duration,
    /// Umur cache cadangan. Kalau semua mirror gagal, data yang sudah lewat
    /// `cache_ttl` tapi belum lewat batas ini masih boleh dipakai.
    pub cache_stale_ttl: Duration,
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

        let otakudesu_base_url = url_from_env("KAZE_OTAKUDESU_BASE_URL", DEFAULT_OTAKUDESU)?;
        let mut otakudesu_fallback_urls = url_list_from_env("KAZE_OTAKUDESU_FALLBACK_URLS")?;
        if otakudesu_fallback_urls.is_empty() {
            otakudesu_fallback_urls.push(
                Url::parse(DEFAULT_OTAKUDESU_FALLBACK)
                    .context("fallback Otakudesu bawaan tidak valid")?,
            );
        }

        let kuramanime_base_url = url_from_env("KAZE_KURAMANIME_BASE_URL", DEFAULT_KURAMANIME)?;
        let mut kuramanime_fallback_urls = url_list_from_env("KAZE_KURAMANIME_FALLBACK_URLS")?;
        if kuramanime_fallback_urls.is_empty() {
            kuramanime_fallback_urls.push(
                Url::parse(DEFAULT_KURAMANIME_FALLBACK)
                    .context("fallback Kuramanime bawaan tidak valid")?,
            );
        }

        let animeku_base_url = url_from_env("KAZE_ANIMEKU_BASE_URL", DEFAULT_ANIMEKU)?;
        let mut animeku_fallback_urls = url_list_from_env("KAZE_ANIMEKU_FALLBACK_URLS")?;
        if animeku_fallback_urls.is_empty() {
            animeku_fallback_urls.push(
                Url::parse(DEFAULT_ANIMEKU_FALLBACK)
                    .context("fallback Animeku bawaan tidak valid")?,
            );
        }

        let http_timeout = duration_from_env("KAZE_HTTP_TIMEOUT_SECS", 25)?;
        let cache_ttl = duration_from_env("KAZE_CACHE_TTL_SECS", 300)?;
        let cache_stale_ttl =
            duration_from_env("KAZE_CACHE_STALE_TTL_SECS", 21_600)?.max(cache_ttl);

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

        remove_duplicate_mirrors(&otakudesu_base_url, &mut otakudesu_fallback_urls);
        remove_duplicate_mirrors(&kuramanime_base_url, &mut kuramanime_fallback_urls);
        remove_duplicate_mirrors(&animeku_base_url, &mut animeku_fallback_urls);

        Ok(Self {
            host,
            port,
            otakudesu_base_url,
            otakudesu_fallback_urls,
            kuramanime_base_url,
            kuramanime_fallback_urls,
            animeku_base_url,
            animeku_fallback_urls,
            http_timeout,
            cache_ttl,
            cache_stale_ttl,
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
        for (name, url) in self
            .all_mirrors()
            .into_iter()
            .map(|url| ("sumber", url))
            .chain(std::iter::once((
                "KAZE_OTAKUDESU_BASE_URL",
                &self.otakudesu_base_url,
            )))
            .chain(std::iter::once((
                "KAZE_KURAMANIME_BASE_URL",
                &self.kuramanime_base_url,
            )))
            .chain(std::iter::once((
                "KAZE_ANIMEKU_BASE_URL",
                &self.animeku_base_url,
            )))
        {
            if url.cannot_be_a_base() {
                return Err(AppError::Internal(format!(
                    "{name} tidak dapat dipakai sebagai base URL"
                )));
            }
        }
        Ok(())
    }

    fn all_mirrors(&self) -> Vec<&Url> {
        self.otakudesu_fallback_urls
            .iter()
            .chain(self.kuramanime_fallback_urls.iter())
            .chain(self.animeku_fallback_urls.iter())
            .collect()
    }
}

fn remove_duplicate_mirrors(primary: &Url, fallbacks: &mut Vec<Url>) {
    let primary = mirror_key(primary);
    let mut seen = std::collections::HashSet::new();
    seen.insert(primary);

    fallbacks.retain(|url| seen.insert(mirror_key(url)));
}

fn mirror_key(url: &Url) -> String {
    url.as_str().trim_end_matches('/').to_ascii_lowercase()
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

fn url_from_env(key: &str, default: &str) -> Result<Url> {
    let value = env_optional(key).unwrap_or_else(|| default.to_string());
    Url::parse(&value).with_context(|| format!("{key} harus berupa URL yang valid"))
}

fn url_list_from_env(key: &str) -> Result<Vec<Url>> {
    let Some(value) = env_optional(key) else {
        return Ok(Vec::new());
    };

    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| {
            Url::parse(item).with_context(|| format!("{key} berisi URL yang tidak valid: {item}"))
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_ganda_dibuang() {
        let primary = Url::parse("https://otakudesu.show/").unwrap();
        let mut fallbacks = vec![
            Url::parse("https://otakudesu.show").unwrap(),
            Url::parse("https://otakudesu.blog").unwrap(),
            Url::parse("https://otakudesu.blog/").unwrap(),
        ];

        remove_duplicate_mirrors(&primary, &mut fallbacks);

        assert_eq!(fallbacks.len(), 1);
        assert_eq!(fallbacks[0].host_str(), Some("otakudesu.blog"));
    }
}
