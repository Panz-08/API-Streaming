//! Proteksi akses untuk deployment publik.
//!
//! Di mesin lokal API tetap terbuka supaya gampang dipakai. Saat berjalan di
//! Vercel (env `VERCEL=1`) API menolak semua request data kalau `KAZE_API_KEY`
//! belum diisi, dan selalu meminta kunci yang cocok kalau sudah diisi.
//!
//! Pembatasan request disimpan di memori proses. Di serverless artinya batas
//! berlaku per instance, bukan global. Itu cukup untuk menahan penyalahgunaan
//! ringan, bukan pengganti rate limit di sisi platform.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{header, HeaderMap, HeaderValue},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{config::Config, error::AppError};

#[derive(Clone)]
pub struct Security {
    api_key: Option<Arc<str>>,
    require_key: bool,
    trust_proxy: bool,
    rate: Option<RateLimit>,
    buckets: Arc<Mutex<HashMap<IpAddr, Bucket>>>,
}

#[derive(Debug, Clone, Copy)]
struct RateLimit {
    max: u32,
    window: Duration,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    count: u32,
    started: Instant,
}

impl Security {
    pub fn from_config(config: &Config) -> Self {
        Self {
            api_key: config.api_key.as_deref().map(Arc::from),
            require_key: config.is_vercel,
            trust_proxy: config.trust_proxy,
            rate: (config.rate_limit_per_min > 0).then(|| RateLimit {
                max: config.rate_limit_per_min,
                window: Duration::from_secs(60),
            }),
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn allow(&self, ip: IpAddr) -> bool {
        self.allow_at(ip, Instant::now())
    }

    fn allow_at(&self, ip: IpAddr, now: Instant) -> bool {
        let Some(rate) = self.rate else {
            return true;
        };

        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // Jaga agar map tidak tumbuh tanpa batas kalau banyak IP datang.
        if buckets.len() > 10_000 {
            buckets.retain(|_, bucket| now.duration_since(bucket.started) < rate.window);
        }

        let bucket = buckets.entry(ip).or_insert(Bucket {
            count: 0,
            started: now,
        });

        if now.duration_since(bucket.started) >= rate.window {
            *bucket = Bucket {
                count: 0,
                started: now,
            };
        }

        if bucket.count >= rate.max {
            return false;
        }

        bucket.count += 1;
        true
    }
}

/// Path yang boleh diakses tanpa API key. Semuanya tidak menyentuh sumber data.
fn is_open(path: &str) -> bool {
    matches!(path, "/" | "/health" | "/api/v1")
}

/// Middleware yang dijalankan sebelum handler data.
pub async fn guard(State(security): State<Security>, request: Request, next: Next) -> Response {
    let path = request.uri().path();

    // Halaman info, health check, dan daftar endpoint tetap terbuka supaya
    // monitoring dan dokumentasi tidak ikut terkunci.
    if is_open(path) {
        return next.run(request).await;
    }

    if security.require_key && security.api_key.is_none() {
        return AppError::Unavailable(
            "KAZE_API_KEY belum diatur, request data diblokir".to_string(),
        )
        .into_response();
    }

    if let Some(expected) = security.api_key.as_deref() {
        if !key_matches(expected, request.headers()) {
            return AppError::Unauthorized("API key tidak cocok".to_string()).into_response();
        }
    }

    let ip = client_ip(&request, security.trust_proxy);
    if !security.allow(ip) {
        let mut response =
            AppError::TooManyRequests(format!("batas per menit untuk {ip} tercapai"))
                .into_response();
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
        return response;
    }

    next.run(request).await
}

fn key_matches(expected: &str, headers: &HeaderMap) -> bool {
    let provided = provided_key(headers);
    provided.is_some_and(|provided| constant_time_eq(expected.as_bytes(), provided.as_bytes()))
}

fn provided_key(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-api-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "))
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }

    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right) {
        difference |= a ^ b;
    }
    difference == 0
}

fn client_ip(request: &Request, trust_proxy: bool) -> IpAddr {
    if trust_proxy {
        if let Some(forwarded) = request
            .headers()
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
        {
            if let Some(first) = forwarded.split(',').next() {
                if let Ok(ip) = first.trim().parse::<IpAddr>() {
                    return ip;
                }
            }
        }

        if let Some(ip) = request
            .headers()
            .get("x-real-ip")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<IpAddr>().ok())
        {
            return ip;
        }
    }

    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|connect| connect.0.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(
                header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn halaman_info_tetap_terbuka() {
        assert!(is_open("/"));
        assert!(is_open("/health"));
        assert!(is_open("/api/v1"));
        assert!(!is_open("/api/v1/otakudesu/home"));
    }

    #[test]
    fn api_key_from_header_is_accepted() {
        let headers = headers(&[("x-api-key", "kunci-yang-cukup-panjang")]);
        assert!(key_matches("kunci-yang-cukup-panjang", &headers));
        assert!(!key_matches("kunci-yang-cukup-panjang", &headers_empty()));
    }

    fn headers_empty() -> HeaderMap {
        HeaderMap::new()
    }

    #[test]
    fn bearer_token_is_accepted() {
        let headers = headers(&[("authorization", "Bearer rahasia-panjang-sekali")]);
        assert!(key_matches("rahasia-panjang-sekali", &headers));
        assert!(!key_matches("rahasia-lain", &headers));
    }

    #[test]
    fn wrong_key_is_rejected() {
        let headers = headers(&[("x-api-key", "salah")]);
        assert!(!key_matches("benar", &headers));
    }

    #[test]
    fn forwarded_ip_is_used_when_trusted() {
        let request = axum::http::Request::builder()
            .header("x-forwarded-for", "203.0.113.5, 10.0.0.1")
            .body(Body::empty())
            .unwrap();

        assert_eq!(
            client_ip(&request, true),
            "203.0.113.5".parse::<IpAddr>().unwrap()
        );
        assert_eq!(client_ip(&request, false), IpAddr::V4(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn rate_limit_bucket_resets_after_window() {
        let security = Security {
            api_key: None,
            require_key: false,
            trust_proxy: false,
            rate: Some(RateLimit {
                max: 1,
                window: Duration::from_secs(60),
            }),
            buckets: Arc::new(Mutex::new(HashMap::new())),
        };

        let ip: IpAddr = "198.51.100.7".parse().unwrap();
        let start = Instant::now();

        assert!(security.allow_at(ip, start));
        assert!(!security.allow_at(ip, start + Duration::from_secs(1)));
        assert!(security.allow_at(ip, start + Duration::from_secs(61)));
    }
}
