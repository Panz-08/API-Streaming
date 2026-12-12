//! Model data yang dipakai oleh seluruh provider dan response API.

use serde::{Deserialize, Serialize};

/// Referensi ringkas ke sebuah anime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimeRef {
    pub id: String,
    pub title: String,
}

/// Referensi ringkas ke sebuah genre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreRef {
    pub id: String,
    pub title: String,
}

/// Referensi ringkas ke sebuah episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeRef {
    pub id: String,
    pub title: String,
}

/// Referensi ringkas ke sebuah batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchRef {
    pub id: String,
    pub title: String,
}

/// Anime yang sedang tayang.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OngoingAnime {
    pub id: String,
    pub title: String,
    pub poster: String,
    pub episode: String,
    pub release_day: String,
    pub released_at: String,
}

/// Anime yang sudah selesai.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedAnime {
    pub id: String,
    pub title: String,
    pub poster: String,
    pub total_episodes: String,
    pub score: String,
    pub completed_at: String,
}

/// Isi halaman utama.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Home {
    pub ongoing: Vec<OngoingAnime>,
    pub completed: Vec<CompletedAnime>,
}

/// Satu hari pada jadwal rilis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDay {
    pub day: String,
    pub anime: Vec<AnimeRef>,
}

/// Satu entri pada direktori anime A-Z.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryAnime {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// Kelompok huruf pada direktori anime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryGroup {
    pub letter: String,
    pub anime: Vec<DirectoryAnime>,
}

/// Hasil pencarian anime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchAnime {
    pub id: String,
    pub title: String,
    pub poster: String,
    pub status: String,
    pub score: String,
    pub genres: Vec<GenreRef>,
}

/// Anime pada halaman filter genre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreAnime {
    pub id: String,
    pub title: String,
    pub poster: String,
    pub studios: String,
    pub score: String,
    pub episodes: String,
    pub season: String,
    pub synopsis: Vec<String>,
    pub genres: Vec<GenreRef>,
}

/// Detail lengkap sebuah anime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimeDetail {
    pub id: String,
    pub title: String,
    pub japanese: String,
    pub score: String,
    pub producers: String,
    pub anime_type: String,
    pub status: String,
    pub total_episodes: String,
    pub duration: String,
    pub aired: String,
    pub studios: String,
    pub poster: String,
    pub synopsis: Vec<String>,
    pub genres: Vec<GenreRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<BatchRef>,
    pub episode_list: Vec<EpisodeRef>,
    pub recommendations: Vec<AnimeRef>,
}

/// Link download pada satu kualitas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadLink {
    pub host: String,
    pub url: String,
}

/// Kelompok link download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadGroup {
    pub quality: String,
    pub size: String,
    pub links: Vec<DownloadLink>,
}

/// Satu server streaming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingServer {
    pub name: String,
    /// Token buram milik API ini, dipakai untuk endpoint server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// Daftar server untuk satu kualitas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerGroup {
    pub quality: String,
    pub servers: Vec<StreamingServer>,
}

/// Informasi tambahan pada halaman episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeInfo {
    pub credit: String,
    pub encoder: String,
    pub duration: String,
    pub anime_type: String,
    pub genres: Vec<GenreRef>,
    pub episode_list: Vec<EpisodeRef>,
}

/// Detail sebuah episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeDetail {
    pub id: String,
    pub title: String,
    pub anime_id: String,
    pub released_at: String,
    pub default_stream_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_episode: Option<EpisodeRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_episode: Option<EpisodeRef>,
    pub servers: Vec<ServerGroup>,
    pub downloads: Vec<DownloadGroup>,
    pub info: EpisodeInfo,
}

/// Detail sebuah batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDetail {
    pub id: String,
    pub title: String,
    pub anime_id: String,
    pub poster: String,
    pub japanese: String,
    pub anime_type: String,
    pub score: String,
    pub total_episodes: String,
    pub duration: String,
    pub studios: String,
    pub producers: String,
    pub aired: String,
    pub credit: String,
    pub downloads: Vec<DownloadGroup>,
    pub genres: Vec<GenreRef>,
}

/// URL streaming hasil resolusi server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerUrl {
    pub url: String,
}

/// Informasi pagination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub current_page: u32,
    pub prev_page: Option<u32>,
    pub next_page: Option<u32>,
    pub has_prev_page: bool,
    pub has_next_page: bool,
    pub total_pages: u32,
}

/// Hasil list yang memiliki pagination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub pagination: Option<Pagination>,
}

impl<T> Paged<T> {
    pub fn new(items: Vec<T>, pagination: Option<Pagination>) -> Self {
        Self { items, pagination }
    }

    pub fn plain(items: Vec<T>) -> Self {
        Self {
            items,
            pagination: None,
        }
    }
}
