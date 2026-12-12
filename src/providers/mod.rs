//! Kontrak provider anime.
//!
//! Saat ini hanya Otakudesu yang diimplementasikan, tetapi trait ini membuat
//! penambahan sumber lain tidak mengubah routing maupun bentuk response.

use async_trait::async_trait;

use crate::{
    error::AppResult,
    models::{
        AnimeDetail, BatchDetail, CompletedAnime, DirectoryGroup, EpisodeDetail, GenreAnime,
        GenreRef, Home, OngoingAnime, Paged, ScheduleDay, SearchAnime, ServerUrl,
    },
};

pub mod otakudesu;

#[async_trait]
pub trait AnimeProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn base_url(&self) -> &str;

    async fn home(&self) -> AppResult<Home>;
    async fn schedule(&self) -> AppResult<Vec<ScheduleDay>>;
    async fn genres(&self) -> AppResult<Vec<GenreRef>>;
    async fn anime_directory(&self) -> AppResult<Vec<DirectoryGroup>>;
    async fn ongoing(&self, page: u32) -> AppResult<Paged<OngoingAnime>>;
    async fn completed(&self, page: u32) -> AppResult<Paged<CompletedAnime>>;
    async fn search(&self, query: &str) -> AppResult<Vec<SearchAnime>>;
    async fn anime_by_genre(&self, genre_id: &str, page: u32) -> AppResult<Paged<GenreAnime>>;
    async fn anime(&self, anime_id: &str) -> AppResult<AnimeDetail>;
    async fn episode(&self, episode_id: &str) -> AppResult<EpisodeDetail>;
    async fn batch(&self, batch_id: &str) -> AppResult<BatchDetail>;
    async fn server_url(&self, token: &str) -> AppResult<ServerUrl>;
}
