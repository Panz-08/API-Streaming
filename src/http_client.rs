//! HTTP client ke sumber data, lengkap dengan cache HTML.

use std::{sync::Arc, time::Duration};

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

#[derive(Clone)]
pub struct SourceClient {
    http: Client,
    base_url: Url,
    cache: Cache<String, Arc<String>>,
}

impl SourceClient {
    pub fn new(config: &Config, base_url: Url) -> AppResult<Self> {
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

        let cache = Cache::builder()
            .max_capacity(config.cache_capacity)
            .time_to_live(config.cache_ttl)
            .build();

        Ok(Self {
            http,
            base_url,
            cache,
        })
    }

    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// Mengambil HTML dari path relatif terhadap base URL.
    pub async fn get_html(&self, path: &str, referer: Option<&str>) -> AppResult<String> {
        let url = self.resolve(path)?;
        let cache_key = url.to_string();

        if let Some(cached) = self.cache.get(&cache_key).await {
            tracing::debug!(url = %url, "cache hit");
            return Ok((*cached).clone());
        }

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

        self.cache.insert(cache_key, Arc::new(html.clone())).await;

        Ok(html)
    }

    /// POST form ke path tertentu dan kembalikan JSON.
    pub async fn post_form(
        &self,
        path: &str,
        referer: &str,
        form: &[(&str, &str)],
    ) -> AppResult<Value> {
        let url = self.resolve(path)?;
        let origin = self.base_url.origin().ascii_serialization();

        let response = self
            .http
            .post(url.clone())
            .header(REFERER, referer)
            .header(ORIGIN, origin)
            .header(ACCEPT, "application/json, text/javascript, */*; q=0.01")
            .header(ACCEPT_LANGUAGE, "id-ID,id;q=0.9,en-US;q=0.8,en;q=0.7")
            .form(form)
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            return Err(source_error(&url, status, response.headers()));
        }

        let bytes = response.bytes().await?;
        if bytes.len() > MAX_BODY_BYTES {
            return Err(AppError::Upstream(format!(
                "respons dari {url} terlalu besar ({} byte)",
                bytes.len()
            )));
        }

        serde_json::from_slice(&bytes).map_err(AppError::from)
    }

    fn resolve(&self, path: &str) -> AppResult<Url> {
        self.base_url
            .join(path)
            .map_err(|error| AppError::Internal(format!("URL sumber tidak valid: {error}")))
    }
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
}
