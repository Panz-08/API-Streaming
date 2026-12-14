//! Helper teks dan validasi yang dipakai parser maupun handler.

use crate::error::{AppError, AppResult};

/// Mengubah semua whitespace beruntun menjadi satu spasi dan memangkas ujung.
pub fn clean_text(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Mengambil segmen terakhir dari sebuah path/href.
///
/// Contoh: `https://contoh/anime/naruto-sub-indo/` -> `naruto-sub-indo`.
pub fn id_from_href(href: &str) -> Option<String> {
    let without_query = href.split(['?', '#']).next().unwrap_or(href);
    let id = without_query.trim_end_matches('/').rsplit('/').next()?;
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

/// Memangkas suffix yang tidak diinginkan dari judul.
pub fn trim_title_suffix(title: &str) -> String {
    let mut value = clean_text(title);

    for suffix in [
        " Subtitle Indonesia",
        " subtitle indonesia",
        " Sub Indo",
        " sub indo",
    ] {
        if value.to_lowercase().ends_with(&suffix.to_lowercase()) {
            let keep = value.len() - suffix.len();
            value.truncate(keep);
            value = value.trim().to_string();
        }
    }

    value
}

/// Memvalidasi ID slug yang datang dari client.
pub fn validate_id(id: &str) -> AppResult<()> {
    if id.is_empty() || id.len() > 200 {
        return Err(AppError::BadRequest(
            "ID tidak boleh kosong dan maksimal 200 karakter".to_string(),
        ));
    }

    if !id
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
    {
        return Err(AppError::BadRequest(
            "ID hanya boleh berisi huruf, angka, tanda hubung, dan garis bawah".to_string(),
        ));
    }

    Ok(())
}

/// Memvalidasi ID dari sumber yang memakai slug URL-encoded.
///
/// Beberapa sumber menyimpan karakter non-ASCII di dalam slug (misalnya
/// `aishiteruze-baby%e2%98%85%e2%98%85`). Framework HTTP bisa mengirimnya
/// dalam bentuk sudah di-decode (`★`), jadi validasi mengizinkan karakter
/// Unicode biasa selama bukan pemisah path atau karakter kontrol.
pub fn validate_source_id(id: &str) -> AppResult<()> {
    if id.is_empty() || id.len() > 200 {
        return Err(AppError::BadRequest(
            "ID tidak boleh kosong dan maksimal 200 karakter".to_string(),
        ));
    }

    if id.contains("..")
        || id.chars().any(|character| {
            character.is_control()
                || character.is_whitespace()
                || matches!(character, '/' | '\\' | '?' | '#')
        })
    {
        return Err(AppError::BadRequest(
            "ID mengandung karakter yang tidak diizinkan".to_string(),
        ));
    }

    let lowercase = id.to_ascii_lowercase();
    if lowercase.contains("%2f") || lowercase.contains("%5c") || lowercase.contains("%00") {
        return Err(AppError::BadRequest(
            "ID hanya boleh berisi huruf, angka, dan karakter slug yang aman".to_string(),
        ));
    }

    Ok(())
}

/// Memvalidasi nomor halaman.
pub fn validate_page(page: u32) -> AppResult<u32> {
    if page == 0 {
        return Err(AppError::BadRequest("Halaman dimulai dari 1".to_string()));
    }
    if page > 10_000 {
        return Err(AppError::BadRequest(
            "Nomor halaman terlalu besar".to_string(),
        ));
    }
    Ok(page)
}

/// Memvalidasi query pencarian.
pub fn normalize_query(query: &str) -> AppResult<String> {
    let query = clean_text(query);
    if query.is_empty() {
        return Err(AppError::BadRequest("Parameter q wajib diisi".to_string()));
    }
    if query.chars().count() > 100 {
        return Err(AppError::BadRequest(
            "Parameter q maksimal 100 karakter".to_string(),
        ));
    }
    if query.chars().any(|character| character.is_control()) {
        return Err(AppError::BadRequest(
            "Parameter q mengandung karakter yang tidak valid".to_string(),
        ));
    }
    Ok(query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_text_collapses_whitespace() {
        assert_eq!(clean_text("  Naruto\n\t Shippuden  "), "Naruto Shippuden");
    }

    #[test]
    fn id_is_taken_from_last_path_segment() {
        assert_eq!(
            id_from_href("https://otakudesu.blog/anime/naruto-sub-indo/"),
            Some("naruto-sub-indo".to_string())
        );
        assert_eq!(
            id_from_href("/genres/action/?x=1"),
            Some("action".to_string())
        );
    }

    #[test]
    fn title_suffix_is_removed() {
        assert_eq!(
            trim_title_suffix("Naruto Shippuden Subtitle Indonesia"),
            "Naruto Shippuden"
        );
    }

    #[test]
    fn invalid_id_is_rejected() {
        assert!(validate_id("../etc/passwd").is_err());
        assert!(validate_id("naruto-sub-indo").is_ok());
    }

    #[test]
    fn source_slug_allows_percent_encoding_but_no_path_tricks() {
        assert!(validate_source_id("lovely%e2%98%85complex-episode-24").is_ok());
        assert!(validate_source_id("aishiteruze-baby★★-xs3k7bj").is_ok());
        assert!(validate_source_id("sousou-no-frieren").is_ok());
        assert!(validate_source_id("../rahasia").is_err());
        assert!(validate_source_id("a/b").is_err());
        assert!(validate_source_id("a%2fb").is_err());
        assert!(validate_source_id("a?x=1").is_err());
        assert!(validate_source_id("a b").is_err());
        assert!(validate_source_id("").is_err());
    }

    #[test]
    fn empty_query_is_rejected() {
        assert!(normalize_query("   ").is_err());
        assert_eq!(normalize_query("  naruto  ").unwrap(), "naruto");
    }
}
