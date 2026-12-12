//! HTTP client ke sumber data, lengkap dengan cache HTML.

use std::{sync::Arc, time::Duration};

use moka::future::Cache;
use reqwest::{
    header::{ACCEPT, ACCEPT_LANGUAGE, ORIGIN, REFERER},
    Client,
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
            return Err(AppError::Upstream(format!(
                "sumber mengembalikan HTTP {status} untuk {url}"
            )));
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
            return Err(AppError::Upstream(format!(
                "sumber mengembalikan HTTP {status} untuk {url}"
            )));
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
