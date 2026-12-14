//! Provider AnimeKu.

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
    util::{validate_page, validate_source_id},
};

use self::parser::{
    parse_anime_detail, parse_completed_list, parse_episode_detail, parse_genre_detail,
    parse_home_lists, parse_ongoing_list, parse_pagination, parse_search,
};

const ONGOING_PATH: &str = "/jalan-uf5ms8g/";
const COMPLETED_PATH: &str = "/selesai-bjyzaqn/";

pub struct Animeku {
    client: Arc<SourceClient>,
    base_url: String,
}

impl Animeku {
    pub fn new(config: &Config) -> AppResult<Self> {
        let client = Arc::new(SourceClient::new(
            config,
            config.animeku_base_url.clone(),
            config.animeku_fallback_urls.clone(),
        )?);
        let base_url = client.base_url().as_str().trim_end_matches('/').to_string();

        Ok(Self { client, base_url })
    }

    fn page_path(base: &str, page: u32) -> String {
        if page <= 1 {
            base.to_string()
        } else {
            format!("{base}page/{page}/")
        }
    }
}

#[async_trait]
impl AnimeProvider for Animeku {
    fn id(&self) -> &'static str {
        "animeku"
    }

    fn name(&self) -> &'static str {
        "AnimeKu"
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn mirror_urls(&self) -> Vec<String> {
        self.client.mirror_urls()
    }

    async fn home(&self) -> AppResult<Home> {
        let (ongoing, completed) = tokio::join!(
            self.client.get_html(ONGOING_PATH, None),
            self.client.get_html(COMPLETED_PATH, None)
        );

        let ongoing = ongoing?;
        let completed = completed?;

        Ok(parse_home_lists(&ongoing, &completed))
    }

    async fn schedule(&self) -> AppResult<Vec<ScheduleDay>> {
        Err(AppError::Unsupported(
            "AnimeKu tidak menyediakan halaman jadwal rilis".to_string(),
        ))
    }

    async fn genres(&self) -> AppResult<Vec<GenreRef>> {
        Err(AppError::Unsupported(
            "AnimeKu tidak punya halaman daftar genre; genre bisa dibaca dari detail anime"
                .to_string(),
        ))
    }

    async fn anime_directory(&self) -> AppResult<Vec<DirectoryGroup>> {
        Err(AppError::Unsupported(
            "direktori AnimeKu terbagi per huruf dan puluhan halaman".to_string(),
        ))
    }

    async fn ongoing(&self, page: u32) -> AppResult<Paged<OngoingAnime>> {
        let page = validate_page(page)?;
        let path = Self::page_path(ONGOING_PATH, page);
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_ongoing_list(&html),
            parse_pagination(&html),
        ))
    }

    async fn completed(&self, page: u32) -> AppResult<Paged<CompletedAnime>> {
        let page = validate_page(page)?;
        let path = Self::page_path(COMPLETED_PATH, page);
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_completed_list(&html),
            parse_pagination(&html),
        ))
    }

    async fn search(&self, query: &str) -> AppResult<Vec<SearchAnime>> {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("s", query)
            .finish();
        let html = self.client.get_html(&format!("/?{query}"), None).await?;

        Ok(parse_search(&html))
    }

    async fn anime_by_genre(&self, genre_id: &str, page: u32) -> AppResult<Paged<GenreAnime>> {
        validate_source_id(genre_id)?;
        let page = validate_page(page)?;
        let path = if page <= 1 {
            format!("/genre/{genre_id}/")
        } else {
            format!("/genre/{genre_id}/page/{page}/")
        };
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_genre_detail(&html)?,
            parse_pagination(&html),
        ))
    }

    async fn anime(&self, anime_id: &str) -> AppResult<AnimeDetail> {
        validate_source_id(anime_id)?;
        let html = self.client.get_html(&format!("/{anime_id}/"), None).await?;

        parse_anime_detail(&html, anime_id)
    }

    async fn episode(&self, episode_id: &str) -> AppResult<EpisodeDetail> {
        validate_source_id(episode_id)?;
        let html = self
            .client
            .get_html(&format!("/play/{episode_id}/"), None)
            .await?;

        parse_episode_detail(&html, episode_id)
    }

    async fn batch(&self, _batch_id: &str) -> AppResult<BatchDetail> {
        Err(AppError::Unsupported(
            "AnimeKu tidak memakai halaman batch terpisah".to_string(),
        ))
    }

    async fn server_url(&self, _token: &str) -> AppResult<ServerUrl> {
        Err(AppError::Unsupported(
            "AnimeKu memakai iframe langsung tanpa token server".to_string(),
        ))
    }
}
