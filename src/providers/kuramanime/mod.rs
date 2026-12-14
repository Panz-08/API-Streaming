//! Provider Kuramanime.

pub mod parser;

use std::sync::Arc;

use async_trait::async_trait;

use crate::{
    config::Config,
    error::{AppError, AppResult},
    http_client::SourceClient,
    models::{
        AnimeDetail, BatchDetail, CompletedAnime, DirectoryGroup, EpisodeDetail, GenreAnime,
        GenreRef, Home, OngoingAnime, Paged, ScheduleDay, SearchAnime, ServerUrl,
    },
    providers::AnimeProvider,
    util::{validate_id, validate_page},
};

use self::parser::{
    parse_anime_detail, parse_completed_list, parse_episode_detail, parse_genre_detail,
    parse_genres, parse_home, parse_ongoing_list, parse_pagination, parse_search,
};

pub struct Kuramanime {
    client: Arc<SourceClient>,
    base_url: String,
}

impl Kuramanime {
    pub fn new(config: &Config) -> AppResult<Self> {
        let client = Arc::new(SourceClient::new(
            config,
            config.kuramanime_base_url.clone(),
            config.kuramanime_fallback_urls.clone(),
        )?);
        let base_url = client.base_url().as_str().trim_end_matches('/').to_string();

        Ok(Self { client, base_url })
    }

    fn list_path(base: &str, page: u32) -> String {
        if page <= 1 {
            base.to_string()
        } else {
            format!("{base}?order_by=updated&page={page}")
        }
    }
}

#[async_trait]
impl AnimeProvider for Kuramanime {
    fn id(&self) -> &'static str {
        "kuramanime"
    }

    fn name(&self) -> &'static str {
        "Kuramanime"
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn mirror_urls(&self) -> Vec<String> {
        self.client.mirror_urls()
    }

    async fn home(&self) -> AppResult<Home> {
        let html = self.client.get_html("/", None).await?;
        Ok(parse_home(&html))
    }

    async fn schedule(&self) -> AppResult<Vec<ScheduleDay>> {
        Err(AppError::Unsupported(
            "jadwal rilis Kuramanime dimuat per hari lewat JavaScript".to_string(),
        ))
    }

    async fn genres(&self) -> AppResult<Vec<GenreRef>> {
        let html = self.client.get_html("/properties/genre", None).await?;
        Ok(parse_genres(&html))
    }

    async fn anime_directory(&self) -> AppResult<Vec<DirectoryGroup>> {
        Err(AppError::Unsupported(
            "direktori Kuramanime terbagi puluhan halaman".to_string(),
        ))
    }

    async fn ongoing(&self, page: u32) -> AppResult<Paged<OngoingAnime>> {
        let page = validate_page(page)?;
        let path = Self::list_path("/quick/ongoing", page);
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_ongoing_list(&html),
            parse_pagination(&html),
        ))
    }

    async fn completed(&self, page: u32) -> AppResult<Paged<CompletedAnime>> {
        let page = validate_page(page)?;
        let path = Self::list_path("/quick/finished", page);
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_completed_list(&html),
            parse_pagination(&html),
        ))
    }

    async fn search(&self, query: &str) -> AppResult<Vec<SearchAnime>> {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("search", query)
            .append_pair("order_by", "oldest")
            .finish();
        let html = self
            .client
            .get_html(&format!("/anime?{query}"), None)
            .await?;

        Ok(parse_search(&html))
    }

    async fn anime_by_genre(&self, genre_id: &str, page: u32) -> AppResult<Paged<GenreAnime>> {
        validate_id(genre_id)?;
        let page = validate_page(page)?;
        let path = if page <= 1 {
            format!("/properties/genre/{genre_id}")
        } else {
            format!("/properties/genre/{genre_id}?page={page}")
        };
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_genre_detail(&html)?,
            parse_pagination(&html),
        ))
    }

    async fn anime(&self, anime_id: &str) -> AppResult<AnimeDetail> {
        validate_id(anime_id)?;
        let html = self
            .client
            .get_html(&format!("/anime/{anime_id}"), None)
            .await?;

        parse_anime_detail(&html, anime_id)
    }

    async fn episode(&self, episode_id: &str) -> AppResult<EpisodeDetail> {
        validate_id(episode_id)?;
        let (anime_id, number) = parser::parse_episode_id(episode_id)?;
        let html = self
            .client
            .get_html(&format!("/anime/{anime_id}/episode/{number}"), None)
            .await?;

        parse_episode_detail(&html, episode_id)
    }

    async fn batch(&self, _batch_id: &str) -> AppResult<BatchDetail> {
        Err(AppError::Unsupported(
            "batch Kuramanime dimuat lewat JavaScript".to_string(),
        ))
    }

    async fn server_url(&self, _token: &str) -> AppResult<ServerUrl> {
        Err(AppError::Unsupported(
            "server streaming Kuramanime butuh token CSRF dari halaman episode".to_string(),
        ))
    }
}
