//! Provider Otakudesu.

pub mod parser;
pub mod token;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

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

use self::{
    parser::{
        parse_anime_detail, parse_anime_directory, parse_batch_detail, parse_completed_list,
        parse_document, parse_episode_detail, parse_genre_detail, parse_genres, parse_home,
        parse_ongoing_list, parse_pagination, parse_schedule, parse_search,
    },
    token::{decode_server_token, server_url_from_response, validate_server_token},
};

pub struct Otakudesu {
    client: Arc<SourceClient>,
    base_url: String,
}

impl Otakudesu {
    pub fn new(config: &Config) -> AppResult<Self> {
        let base_url = config.otakudesu_base_url.clone();
        let fallbacks = config.otakudesu_fallback_urls.clone();
        let client = Arc::new(SourceClient::new(config, base_url, fallbacks)?);
        let base_url = client.base_url().as_str().trim_end_matches('/').to_string();

        Ok(Self { client, base_url })
    }

    fn page_path(base: &str, page: u32) -> String {
        if page <= 1 {
            format!("{base}/")
        } else {
            format!("{base}/page/{page}/")
        }
    }

    fn absolute(&self, path: &str) -> AppResult<String> {
        self.client
            .base_url()
            .join(path)
            .map(|url| url.to_string())
            .map_err(|error| AppError::Internal(format!("URL sumber tidak valid: {error}")))
    }
}

#[async_trait]
impl AnimeProvider for Otakudesu {
    fn id(&self) -> &'static str {
        "otakudesu"
    }

    fn name(&self) -> &'static str {
        "Otakudesu"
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
        let html = self.client.get_html("/jadwal-rilis/", None).await?;
        Ok(parse_schedule(&html))
    }

    async fn genres(&self) -> AppResult<Vec<GenreRef>> {
        let html = self.client.get_html("/genre-list/", None).await?;
        Ok(parse_genres(&html))
    }

    async fn anime_directory(&self) -> AppResult<Vec<DirectoryGroup>> {
        let html = self.client.get_html("/anime-list/", None).await?;
        Ok(parse_anime_directory(&html))
    }

    async fn ongoing(&self, page: u32) -> AppResult<Paged<OngoingAnime>> {
        let page = validate_page(page)?;
        let path = Self::page_path("/ongoing-anime", page);
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_ongoing_list(&html),
            parse_pagination(&parse_document(&html)),
        ))
    }

    async fn completed(&self, page: u32) -> AppResult<Paged<CompletedAnime>> {
        let page = validate_page(page)?;
        let path = Self::page_path("/complete-anime", page);
        let html = self.client.get_html(&path, None).await?;

        Ok(Paged::new(
            parse_completed_list(&html),
            parse_pagination(&parse_document(&html)),
        ))
    }

    async fn search(&self, query: &str) -> AppResult<Vec<SearchAnime>> {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("s", query)
            .append_pair("post_type", "anime")
            .finish();
        let path = format!("/?{query}");
        let html = self.client.get_html(&path, None).await?;
        Ok(parse_search(&html))
    }

    async fn anime_by_genre(&self, genre_id: &str, page: u32) -> AppResult<Paged<GenreAnime>> {
        validate_id(genre_id)?;
        let page = validate_page(page)?;
        let path = Self::page_path(&format!("/genres/{genre_id}"), page);
        let html = self.client.get_html(&path, None).await?;
        let document = parse_document(&html);

        Ok(Paged::new(
            parse_genre_detail(&html)?,
            parse_pagination(&document),
        ))
    }

    async fn anime(&self, anime_id: &str) -> AppResult<AnimeDetail> {
        validate_id(anime_id)?;
        let path = format!("/anime/{anime_id}/");
        let html = self.client.get_html(&path, None).await?;
        parse_anime_detail(&html, anime_id)
    }

    async fn episode(&self, episode_id: &str) -> AppResult<EpisodeDetail> {
        validate_id(episode_id)?;
        let path = format!("/episode/{episode_id}/");
        let referer = self.absolute(&path)?;
        let html = self.client.get_html(&path, None).await?;
        parse_episode_detail(&html, episode_id, &referer)
    }

    async fn batch(&self, batch_id: &str) -> AppResult<BatchDetail> {
        validate_id(batch_id)?;
        let path = format!("/batch/{batch_id}/");
        let html = self.client.get_html(&path, None).await?;
        parse_batch_detail(&html, batch_id)
    }

    async fn server_url(&self, token: &str) -> AppResult<ServerUrl> {
        let token = decode_server_token(token)?;
        let base_urls = self.client.base_urls();
        validate_server_token(&token, &base_urls)?;

        let nonce_response = self
            .client
            .post_form(
                "/wp-admin/admin-ajax.php",
                &token.referer,
                &[("action", token.nonce_action.as_str())],
            )
            .await?;

        let nonce = nonce_response
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Parse("nonce server tidak ditemukan".to_string()))?;

        let response = self
            .client
            .post_form(
                "/wp-admin/admin-ajax.php",
                &token.referer,
                &[
                    ("id", token.id.as_str()),
                    ("i", token.i.as_str()),
                    ("q", token.q.as_str()),
                    ("nonce", nonce),
                    ("action", token.server_action.as_str()),
                ],
            )
            .await?;

        Ok(ServerUrl {
            url: server_url_from_response(&response)?,
        })
    }
}
