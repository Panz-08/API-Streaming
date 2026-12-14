//! HTTP client ke sumber data, lengkap dengan cache, mirror, dan circuit breaker.
//!
//! Satu provider bisa punya beberapa domain mirror. Client mencoba mirror
//! sesuai urutan, melewati mirror yang sedang "istirahat" karena gagal
//! berulang, lalu memakai cache lama kalau semua mirror gagal. Dengan begitu
//! satu domain yang mati tidak langsung mematikan endpoint.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use moka::future::Cache;
use reqwest::{
    header::{HeaderMap, ACCEPT, ACCEPT_LANGUAGE, ORIGIN, REFERER},
    Client, StatusCode,
};
use serde_json::Value;
use url::Url;

use crate::{
    config::Config,
    error::{AppError, AppResult},
};

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
/// Berapa kali kegagalan beruntun sebelum sebuah mirror dilewati sementara.
const FAILURE_THRESHOLD: u32 = 3;
/// Lama sebuah mirror dilewati setelah gagal berulang.
const COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct SourceClient {
    http: Client,
    mirrors: Arc<Vec<Mirror>>,
    cache: Cache<String, Arc<CacheEntry>>,
    cache_ttl: Duration,
}

struct CacheEntry {
    html: Arc<String>,
    stored_at: Instant,
}

struct Mirror {
    base: Url,
    state: Mutex<MirrorState>,
}

#[derive(Default)]
struct MirrorState {
    failures: u32,
    open_until: Option<Instant>,
}

impl Mirror {
    fn new(base: Url) -> Self {
        Self {
            base,
            state: Mutex::new(MirrorState::default()),
        }
    }

    fn is_open(&self, now: Instant) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        match state.open_until {
            Some(until) if now < until => true,
            Some(_) => {
                // Cooldown selesai: buka lagi sebagai percobaan (half-open).
                state.open_until = None;
                state.failures = 0;
                false
            }
            None => false,
        }
    }

    fn record_success(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.failures = 0;
        state.open_until = None;
    }

    fn record_failure(&self, now: Instant) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.failures = state.failures.saturating_add(1);
        if state.failures >= FAILURE_THRESHOLD {
            state.open_until = Some(now + COOLDOWN);
        }
    }
}

impl SourceClient {
    pub fn new(config: &Config, base_url: Url, fallbacks: Vec<Url>) -> AppResult<Self> {
        config.validate()?;

        let http = Client::builder()
            .user_agent(&config.user_agent)
            .timeout(config.http_timeout)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(10))
            .gzip(true)
            .brotli(true)
            .build()
            .map_err(|error| AppError::Internal(format!("gagal membuat HTTP client: {error}")))?;

        let mut seen = HashSet::new();
        let mut mirrors = Vec::new();
        for url in std::iter::once(base_url).chain(fallbacks) {
            if seen.insert(mirror_key(&url)) {
                mirrors.push(Mirror::new(url));
            }
        }

        let cache = Cache::builder()
            .max_capacity(config.cache_capacity)
            .time_to_live(config.cache_stale_ttl)
            .build();

        Ok(Self {
            http,
            mirrors: Arc::new(mirrors),
            cache,
            cache_ttl: config.cache_ttl,
        })
    }

    /// Base URL utama provider.
    pub fn base_url(&self) -> &Url {
        &self.mirrors[0].base
    }

    /// Semua base URL, termasuk mirror cadangan. Dipakai untuk validasi token.
    pub fn base_urls(&self) -> Vec<Url> {
        self.mirrors
            .iter()
            .map(|mirror| mirror.base.clone())
            .collect()
    }

    /// Mirror cadangan saja, tanpa base URL utama.
    pub fn mirror_urls(&self) -> Vec<String> {
        self.mirrors
            .iter()
            .skip(1)
            .map(|mirror| mirror.base.as_str().trim_end_matches('/').to_string())
            .collect()
    }

    /// Mengambil HTML dari path relatif terhadap base URL.
    ///
    /// Cache disimpan lebih lama dari TTL normal supaya bisa dipakai sebagai
    /// data cadangan saat semua mirror gagal. Entri yang masih segar langsung
    /// dikembalikan tanpa menyentuh jaringan.
    pub async fn get_html(&self, path: &str, referer: Option<&str>) -> AppResult<String> {
        let cache_key = format!("{path}\u{1}{}", referer.unwrap_or_default());

        let mut stale = None;
        if let Some(entry) = self.cache.get(&cache_key).await {
            if entry.stored_at.elapsed() <= self.cache_ttl {
                tracing::debug!(path, "cache hit");
                return Ok((*entry.html).clone());
            }
            stale = Some(entry);
        }

        let now = Instant::now();
        let mut last_error = None;

        for mirror in self.mirrors.iter().filter(|mirror| !mirror.is_open(now)) {
            match self.fetch_html(mirror, path, referer).await {
                Ok(html) => {
                    mirror.record_success();
                    self.cache
                        .insert(
                            cache_key,
                            Arc::new(CacheEntry {
                                html: Arc::new(html.clone()),
                                stored_at: Instant::now(),
                            }),
                        )
                        .await;
                    return Ok(html);
                }
                Err(error) => {
                    if !is_retryable(&error) {
                        return Err(error);
                    }

                    tracing::warn!(
                        mirror = %mirror.base,
                        error = %error,
                        "mirror gagal, mencoba berikutnya"
                    );
                    mirror.record_failure(now);
                    last_error = Some(error);
                }
            }
        }

        if let Some(entry) = stale {
            tracing::warn!(path, "memakai cache lama karena semua mirror gagal");
            return Ok((*entry.html).clone());
        }

        Err(last_error.unwrap_or_else(|| {
            AppError::Unavailable(
                "Semua mirror sumber sedang istirahat setelah gagal berulang".to_string(),
            )
        }))
    }

    /// POST form ke path tertentu dan kembalikan JSON.
    pub async fn post_form(
        &self,
        path: &str,
        referer: &str,
        form: &[(&str, &str)],
    ) -> AppResult<Value> {
        let now = Instant::now();
        let mut last_error = None;

        for mirror in self.mirrors.iter().filter(|mirror| !mirror.is_open(now)) {
            let url = mirror
                .base
                .join(path)
                .map_err(|error| AppError::Internal(format!("URL sumber tidak valid: {error}")))?;
            let origin = mirror.base.origin().ascii_serialization();

            let response = match self
                .http
                .post(url.clone())
                .header(REFERER, referer)
                .header(ORIGIN, origin)
                .header(ACCEPT, "application/json, text/javascript, */*; q=0.01")
                .header(ACCEPT_LANGUAGE, "id-ID,id;q=0.9,en-US;q=0.8,en;q=0.7")
                .form(form)
                .send()
                .await
            {
                Ok(response) => response,
                Err(error) => {
                    mirror.record_failure(now);
                    last_error = Some(AppError::from(error));
                    continue;
                }
            };

            let status = response.status();
            if !status.is_success() {
                let error = source_error(&url, status, response.headers());
                if is_retryable(&error) {
                    mirror.record_failure(now);
                    last_error = Some(error);
                    continue;
                }
                return Err(error);
            }

            mirror.record_success();

            let bytes = response.bytes().await?;
            if bytes.len() > MAX_BODY_BYTES {
                return Err(AppError::Upstream(format!(
                    "respons dari {url} terlalu besar ({} byte)",
                    bytes.len()
                )));
            }

            return serde_json::from_slice(&bytes).map_err(AppError::from);
        }

        Err(last_error.unwrap_or_else(|| {
            AppError::Unavailable(
                "Semua mirror sumber sedang istirahat setelah gagal berulang".to_string(),
            )
        }))
    }

    async fn fetch_html(
        &self,
        mirror: &Mirror,
        path: &str,
        referer: Option<&str>,
    ) -> AppResult<String> {
        let url = mirror
            .base
            .join(path)
            .map_err(|error| AppError::Internal(format!("URL sumber tidak valid: {error}")))?;

        let mut request = self
            .http
            .get(url.clone())
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header(ACCEPT_LANGUAGE, "id-ID,id;q=0.9,en-US;q=0.8,en;q=0.7");

        if let Some(referer) = referer {
            request = request.header(REFERER, referer);
        }

        tracing::debug!(url = %url, "mengambil halaman sumber");
        let response = request.send().await?;
        let status = response.status();

        if !status.is_success() {
            if status == StatusCode::NOT_FOUND {
                return Err(AppError::NotFound(format!(
                    "Halaman sumber tidak ditemukan: {url}"
                )));
            }
            return Err(source_error(&url, status, response.headers()));
        }

        let bytes = response.bytes().await?;
        if bytes.len() > MAX_BODY_BYTES {
            return Err(AppError::Upstream(format!(
                "respons dari {url} terlalu besar ({} byte)",
                bytes.len()
            )));
        }

        let html = String::from_utf8_lossy(&bytes).into_owned();
        if html.trim().is_empty() {
            return Err(AppError::Upstream(format!(
                "sumber mengembalikan halaman kosong untuk {url}"
            )));
        }

        Ok(html)
    }
}

fn mirror_key(url: &Url) -> String {
    url.as_str().trim_end_matches('/').to_ascii_lowercase()
}

fn is_retryable(error: &AppError) -> bool {
    matches!(
        error,
        AppError::Blocked(_) | AppError::Upstream(_) | AppError::Unavailable(_)
    )
}

/// Bedakan blokir Cloudflare dari error upstream biasa.
///
/// Cloudflare menandai response-nya dengan `cf-ray` (dan kadang `cf-mitigated`).
/// Kalau status 403/503 dan header itu ada, hampir pasti request ditolak karena
/// IP server, bukan karena halaman sumber memang tidak ada.
fn source_error(url: &Url, status: StatusCode, headers: &HeaderMap) -> AppError {
    let ditolak_cloudflare = headers.contains_key("cf-mitigated")
        || (matches!(
            status,
            StatusCode::FORBIDDEN | StatusCode::SERVICE_UNAVAILABLE
        ) && headers.contains_key("cf-ray"));

    if ditolak_cloudflare {
        AppError::Blocked(format!(
            "Cloudflare menolak {url} dengan HTTP {status} dari IP server"
        ))
    } else {
        AppError::Upstream(format!("sumber mengembalikan HTTP {status} untuk {url}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers_with(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(
                reqwest::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
        }
        headers
    }

    #[test]
    fn cloudflare_403_dianggap_blokir() {
        let url = Url::parse("https://otakudesu.blog/").unwrap();
        let headers = headers_with(&[("cf-ray", "abc-SIN")]);
        let error = source_error(&url, StatusCode::FORBIDDEN, &headers);

        assert!(matches!(error, AppError::Blocked(_)));
        assert_eq!(error.code(), "SOURCE_BLOCKED");
    }

    #[test]
    fn error_biasa_tetap_upstream() {
        let url = Url::parse("https://otakudesu.blog/").unwrap();
        let error = source_error(&url, StatusCode::NOT_FOUND, &HeaderMap::new());

        assert!(matches!(error, AppError::Upstream(_)));
        assert_eq!(error.code(), "UPSTREAM_ERROR");
    }

    #[test]
    fn cf_ray_tanpa_status_blokir_bukan_blokir() {
        let url = Url::parse("https://otakudesu.blog/").unwrap();
        let headers = headers_with(&[("cf-ray", "abc-SIN")]);
        let error = source_error(&url, StatusCode::NOT_FOUND, &headers);

        assert!(matches!(error, AppError::Upstream(_)));
    }

    #[test]
    fn mirror_dilewati_setelah_tiga_kegagalan() {
        let mirror = Mirror::new(Url::parse("https://contoh.test/").unwrap());
        let now = Instant::now();

        assert!(!mirror.is_open(now));
        mirror.record_failure(now);
        mirror.record_failure(now);
        assert!(!mirror.is_open(now));
        mirror.record_failure(now);
        assert!(mirror.is_open(now));
        assert!(!mirror.is_open(now + COOLDOWN + Duration::from_secs(1)));
    }

    #[test]
    fn keberhasilan_mereset_breaker() {
        let mirror = Mirror::new(Url::parse("https://contoh.test/").unwrap());
        let now = Instant::now();

        mirror.record_failure(now);
        mirror.record_failure(now);
        mirror.record_success();
        mirror.record_failure(now);
        mirror.record_failure(now);

        assert!(!mirror.is_open(now));
    }
}
