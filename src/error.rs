//! Tipe error aplikasi dan response error yang konsisten.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("data tidak ditemukan: {0}")]
    NotFound(String),

    #[error("permintaan tidak valid: {0}")]
    BadRequest(String),

    #[error("tidak diizinkan: {0}")]
    Unauthorized(String),

    #[error("terlalu banyak permintaan: {0}")]
    TooManyRequests(String),

    #[error("layanan belum siap: {0}")]
    Unavailable(String),

    /// Sumber menolak akses dari IP server (biasanya proteksi Cloudflare).
    /// Dibedakan dari `Upstream` supaya pesan ke client bisa lebih jelas.
    #[error("sumber memblokir akses: {0}")]
    Blocked(String),

    /// Provider ini memang belum punya parser untuk endpoint tersebut.
    #[error("endpoint belum didukung provider: {0}")]
    Unsupported(String),

    #[error("gagal mengambil data dari sumber: {0}")]
    Upstream(String),

    #[error("gagal membaca halaman sumber: {0}")]
    Parse(String),

    #[error("kesalahan internal: {0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "NOT_FOUND",
            Self::BadRequest(_) => "BAD_REQUEST",
            Self::Unauthorized(_) => "UNAUTHORIZED",
            Self::TooManyRequests(_) => "RATE_LIMITED",
            Self::Unavailable(_) => "UNAVAILABLE",
            Self::Blocked(_) => "SOURCE_BLOCKED",
            Self::Unsupported(_) => "PROVIDER_UNSUPPORTED",
            Self::Upstream(_) => "UPSTREAM_ERROR",
            Self::Parse(_) => "PARSE_ERROR",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Blocked(_) => StatusCode::BAD_GATEWAY,
            Self::Unsupported(_) => StatusCode::NOT_IMPLEMENTED,
            Self::Upstream(_) => StatusCode::BAD_GATEWAY,
            Self::Parse(_) => StatusCode::BAD_GATEWAY,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Pesan yang aman ditampilkan ke client. Detail teknis tetap masuk log.
    pub fn public_message(&self) -> String {
        match self {
            Self::NotFound(message) | Self::BadRequest(message) => message.clone(),
            Self::Unauthorized(_) => "API key tidak valid atau tidak dikirim.".to_string(),
            Self::TooManyRequests(_) => {
                "Terlalu banyak permintaan. Coba lagi sebentar lagi.".to_string()
            }
            Self::Unavailable(_) => {
                "Sumber data sedang tidak tersedia. Coba lagi beberapa saat lagi.".to_string()
            }
            Self::Blocked(_) => {
                "Sumber data menolak akses dari server ini, kemungkinan karena proteksi \
                 Cloudflare pada IP datacenter. Jalankan API dari jaringan lain atau ganti \
                 sumber data."
                    .to_string()
            }
            Self::Unsupported(message) => {
                format!("Provider ini belum mendukung endpoint tersebut ({message}).")
            }
            Self::Upstream(_) => {
                "Sumber data sedang tidak dapat diakses. Silakan coba lagi.".to_string()
            }
            Self::Parse(_) => {
                "Struktur halaman sumber tidak dikenali. Kemungkinan sumber berubah.".to_string()
            }
            Self::Internal(_) => "Terjadi kesalahan internal.".to_string(),
        }
    }
}

impl From<reqwest::Error> for AppError {
    fn from(error: reqwest::Error) -> Self {
        Self::Upstream(error.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::Parse(error.to_string())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    success: bool,
    message: String,
    error: ErrorDetail,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorDetail {
    code: &'static str,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        let code = self.code();

        if matches!(self, Self::Unsupported(_)) {
            // 501 memang 5xx, tapi ini kondisi yang sudah diperkirakan, bukan
            // kegagalan server. Jangan penuhi log dengan error palsu.
            tracing::warn!(error = %self, "endpoint tidak didukung provider");
        } else if status.is_server_error() {
            tracing::error!(error = %self, "request gagal");
        } else {
            tracing::warn!(error = %self, "request ditolak");
        }

        let body = ErrorBody {
            success: false,
            message: self.public_message(),
            error: ErrorDetail { code },
        };

        (status, Json(body)).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_error_tampil_sebagai_bad_gateway() {
        let error = AppError::Blocked("Cloudflare menolak halaman".to_string());

        assert_eq!(error.status(), StatusCode::BAD_GATEWAY);
        assert_eq!(error.code(), "SOURCE_BLOCKED");
        assert!(error.public_message().contains("menolak akses"));
    }

    #[test]
    fn unsupported_provider_tampil_sebagai_not_implemented() {
        let error = AppError::Unsupported("fitur ini belum ada".to_string());

        assert_eq!(error.status(), StatusCode::NOT_IMPLEMENTED);
        assert_eq!(error.code(), "PROVIDER_UNSUPPORTED");
        assert!(error.public_message().contains("belum mendukung"));
    }
}
