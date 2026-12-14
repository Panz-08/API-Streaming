//! Token server streaming dan helper untuk komunikasi AJAX dengan sumber.
//!
//! Token yang dikirim ke client adalah base64url dari JSON internal. Isinya
//! hanya parameter yang memang dibutuhkan untuk meminta URL video, sehingga
//! detail teknis sumber tidak bocor ke consumer API.

use std::sync::LazyLock;

use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
    Engine as _,
};
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::{AppError, AppResult};

static ACTION_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"action:"([0-9a-fA-F]{32})""#).expect("regex valid"));

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerToken {
    pub id: String,
    pub i: String,
    pub q: String,
    pub referer: String,
    pub server_action: String,
    pub nonce_action: String,
}

#[derive(Debug, Deserialize)]
struct RawServerData {
    id: Value,
    i: Value,
    q: String,
}

/// Mengambil dua action hash dari halaman episode.
///
/// Urutan yang dipakai sumber: action pertama untuk request server, action
/// kedua untuk mengambil nonce.
pub fn extract_actions(html: &str) -> Vec<String> {
    let mut actions = Vec::new();

    for captures in ACTION_PATTERN.captures_iter(html) {
        if let Some(action) = captures.get(1) {
            let action = action.as_str().to_string();
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
    }

    actions
}

/// Mengubah data-content (base64 JSON) menjadi token API.
pub fn build_server_token(
    data_content: &str,
    referer: &str,
    server_action: &str,
    nonce_action: &str,
) -> Option<String> {
    let decoded = decode_base64(data_content).ok()?;
    let raw: RawServerData = serde_json::from_slice(&decoded).ok()?;

    let token = ServerToken {
        id: scalar_to_string(raw.id)?,
        i: scalar_to_string(raw.i)?,
        q: raw.q,
        referer: referer.to_string(),
        server_action: server_action.to_string(),
        nonce_action: nonce_action.to_string(),
    };

    encode_server_token(&token).ok()
}

pub fn encode_server_token(token: &ServerToken) -> AppResult<String> {
    let json = serde_json::to_vec(token)?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

pub fn decode_server_token(encoded: &str) -> AppResult<ServerToken> {
    let bytes = decode_base64(encoded)
        .map_err(|_| AppError::BadRequest("Token server tidak valid atau rusak".to_string()))?;

    serde_json::from_slice(&bytes)
        .map_err(|_| AppError::BadRequest("Token server tidak valid atau rusak".to_string()))
}

/// Memastikan token hanya menunjuk ke halaman episode pada salah satu mirror
/// sumber yang dikenal.
pub fn validate_server_token(token: &ServerToken, base_urls: &[Url]) -> AppResult<()> {
    let referer = Url::parse(&token.referer)
        .map_err(|_| AppError::BadRequest("Token server berisi referer tidak valid".to_string()))?;

    let dikenal = base_urls.iter().any(|base_url| {
        referer.scheme() == base_url.scheme() && referer.host_str() == base_url.host_str()
    });
    if !dikenal {
        return Err(AppError::BadRequest(
            "Token server tidak berasal dari sumber yang dikenal".to_string(),
        ));
    }

    if !referer.path().contains("/episode/") {
        return Err(AppError::BadRequest(
            "Token server bukan untuk halaman episode".to_string(),
        ));
    }

    if !is_hex_action(&token.server_action) || !is_hex_action(&token.nonce_action) {
        return Err(AppError::BadRequest(
            "Token server berisi action yang tidak valid".to_string(),
        ));
    }

    if token.id.is_empty()
        || token.id.len() > 64
        || !token.id.chars().all(|character| character.is_ascii_digit())
    {
        return Err(AppError::BadRequest(
            "Token server berisi ID video yang tidak valid".to_string(),
        ));
    }

    if token.i.is_empty()
        || token.i.len() > 8
        || !token.i.chars().all(|character| character.is_ascii_digit())
    {
        return Err(AppError::BadRequest(
            "Token server berisi indeks video yang tidak valid".to_string(),
        ));
    }

    if token.q.is_empty() || token.q.len() > 16 {
        return Err(AppError::BadRequest(
            "Token server berisi kualitas video yang tidak valid".to_string(),
        ));
    }

    Ok(())
}

/// Mengambil URL iframe dari potongan HTML yang dikembalikan sumber.
pub fn extract_iframe_src(html: &str) -> Option<String> {
    let document = Html::parse_fragment(html);
    let selector = Selector::parse("iframe[src]").ok()?;
    document
        .select(&selector)
        .next()
        .and_then(|iframe| iframe.value().attr("src"))
        .map(str::to_string)
}

/// Membaca respons JSON admin-ajax dan mengembalikan URL streaming.
pub fn server_url_from_response(response: &Value) -> AppResult<String> {
    let data = response
        .get("data")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::Parse("respons server tidak memiliki field data".to_string()))?;

    let html = decode_base64(data)
        .map_err(|_| AppError::Parse("data server bukan base64 yang valid".to_string()))?;
    let html = String::from_utf8(html)
        .map_err(|_| AppError::Parse("data server bukan teks UTF-8".to_string()))?;

    extract_iframe_src(&html)
        .ok_or_else(|| AppError::Parse("tidak ada iframe pada respons server".to_string()))
}

/// Decoder base64 yang toleran terhadap varian padding/URL-safe.
pub fn decode_base64(value: &str) -> Result<Vec<u8>, base64::DecodeError> {
    let value = value.trim();

    URL_SAFE_NO_PAD
        .decode(value)
        .or_else(|_| URL_SAFE.decode(value))
        .or_else(|_| STANDARD_NO_PAD.decode(value))
        .or_else(|_| STANDARD.decode(value))
}

fn scalar_to_string(value: Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value),
        Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

fn is_hex_action(value: &str) -> bool {
    value.len() == 32 && value.chars().all(|character| character.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_extracted_in_order_without_duplicates() {
        let html = r#"
            <script>
              action:"2a3505c93b0035d3f455df82bf976b84"
              action:"aa1208d27f29ca340c92c66d1926f13f"
              action:"2a3505c93b0035d3f455df82bf976b84"
            </script>
        "#;

        assert_eq!(
            extract_actions(html),
            vec![
                "2a3505c93b0035d3f455df82bf976b84".to_string(),
                "aa1208d27f29ca340c92c66d1926f13f".to_string()
            ]
        );
    }

    #[test]
    fn token_roundtrip() {
        let token = ServerToken {
            id: "208587".to_string(),
            i: "0".to_string(),
            q: "720p".to_string(),
            referer: "https://otakudesu.blog/episode/contoh-sub-indo/".to_string(),
            server_action: "2a3505c93b0035d3f455df82bf976b84".to_string(),
            nonce_action: "aa1208d27f29ca340c92c66d1926f13f".to_string(),
        };

        let encoded = encode_server_token(&token).unwrap();
        assert_eq!(decode_server_token(&encoded).unwrap(), token);
    }

    #[test]
    fn raw_server_data_becomes_token() {
        // {"id":208587,"i":0,"q":"720p"}
        let data = "eyJpZCI6MjA4NTg3LCJpIjowLCJxIjoiNzIwcCJ9";
        let token = build_server_token(
            data,
            "https://otakudesu.blog/episode/contoh-sub-indo/",
            "2a3505c93b0035d3f455df82bf976b84",
            "aa1208d27f29ca340c92c66d1926f13f",
        )
        .unwrap();

        let token = decode_server_token(&token).unwrap();
        assert_eq!(token.id, "208587");
        assert_eq!(token.i, "0");
        assert_eq!(token.q, "720p");
    }

    #[test]
    fn iframe_source_is_extracted() {
        let html = r#"<div><iframe src="https://contoh.test/embed/abc"></iframe></div>"#;
        assert_eq!(
            extract_iframe_src(html),
            Some("https://contoh.test/embed/abc".to_string())
        );
    }
}
