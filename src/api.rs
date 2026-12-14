//! Routing HTTP, response envelope, dan handler API.

use std::{collections::HashMap, sync::Arc, time::Instant};

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware,
    response::Json,
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower::limit::ConcurrencyLimitLayer;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowOrigin, CorsLayer},
    set_header::SetResponseHeaderLayer,
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use tracing::info;

use crate::{
    config::Config,
    error::{AppError, AppResult},
    models::{
        AnimeDetail, BatchDetail, CompletedAnime, DirectoryGroup, EpisodeDetail, GenreAnime,
        GenreRef, Home, OngoingAnime, Pagination, ScheduleDay, SearchAnime, ServerUrl,
    },
    providers::AnimeProvider,
    security::{self, Security},
    util::{normalize_query, validate_page},
    VERSION,
};

#[derive(Clone)]
pub struct AppState {
    registry: Arc<Registry>,
    started_at: Instant,
}

impl AppState {
    pub fn new(providers: Vec<Arc<dyn AnimeProvider>>) -> Self {
        Self {
            registry: Arc::new(Registry::new(providers)),
            started_at: Instant::now(),
        }
    }
}

struct Registry {
    providers: HashMap<&'static str, Arc<dyn AnimeProvider>>,
}

impl Registry {
    fn new(providers: Vec<Arc<dyn AnimeProvider>>) -> Self {
        let providers = providers
            .into_iter()
            .map(|provider| (provider.id(), provider))
            .collect();
        Self { providers }
    }

    fn get(&self, id: &str) -> Option<Arc<dyn AnimeProvider>> {
        self.providers.get(id).cloned()
    }

    fn list(&self) -> Vec<ProviderInfo> {
        let mut providers = self
            .providers
            .values()
            .map(|provider| ProviderInfo {
                id: provider.id(),
                name: provider.name(),
                base_url: provider.base_url().to_string(),
                mirrors: provider.mirror_urls(),
            })
            .collect::<Vec<_>>();
        providers.sort_by(|left, right| left.id.cmp(right.id));
        providers
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiResponse<T> {
    success: bool,
    message: String,
    data: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<Meta>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pagination: Option<Pagination>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderInfo {
    id: &'static str,
    name: &'static str,
    base_url: String,
    mirrors: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RouteInfo {
    method: &'static str,
    path: &'static str,
    description: &'static str,
}

#[derive(Debug, Deserialize)]
struct PageQuery {
    page: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

pub fn build_router(state: AppState, config: &Config) -> Router {
    let router = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/api/v1", get(api_index))
        .route("/api/v1/providers", get(providers_index))
        .route("/api/v1/{provider}/home", get(home))
        .route("/api/v1/{provider}/schedule", get(schedule))
        .route("/api/v1/{provider}/genres", get(genres))
        .route("/api/v1/{provider}/anime", get(anime_directory))
        .route("/api/v1/{provider}/ongoing", get(ongoing))
        .route("/api/v1/{provider}/completed", get(completed))
        .route("/api/v1/{provider}/search", get(search))
        .route("/api/v1/{provider}/genres/{genre_id}", get(genre_detail))
        .route("/api/v1/{provider}/anime/{anime_id}", get(anime_detail))
        .route(
            "/api/v1/{provider}/episode/{episode_id}",
            get(episode_detail),
        )
        .route("/api/v1/{provider}/batch/{batch_id}", get(batch_detail))
        .route(
            "/api/v1/{provider}/server/{token}",
            get(server_url).post(server_url),
        )
        .fallback(not_found)
        .with_state(state)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            config.http_timeout,
        ))
        .layer(ConcurrencyLimitLayer::new(128))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn_with_state(
            Security::from_config(config),
            security::guard,
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ));

    let router = match cors_layer(config) {
        Some(cors) => router.layer(cors),
        None => router,
    };

    router.layer(TraceLayer::new_for_http())
}

fn cors_layer(config: &Config) -> Option<CorsLayer> {
    match config.cors_allow_origin.as_deref() {
        Some("*") => Some(CorsLayer::permissive()),
        Some(value) => {
            let origins = value
                .split(',')
                .filter_map(|origin| origin.trim().parse::<HeaderValue>().ok())
                .collect::<Vec<_>>();

            if origins.is_empty() {
                return Some(CorsLayer::permissive());
            }

            Some(
                CorsLayer::new()
                    .allow_origin(AllowOrigin::list(origins))
                    .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
                    .allow_headers([
                        header::CONTENT_TYPE,
                        header::AUTHORIZATION,
                        header::ACCEPT,
                        header::HeaderName::from_static("x-api-key"),
                    ]),
            )
        }
        // Di Vercel, tanpa konfigurasi eksplisit API tidak membuka CORS.
        // Artinya hanya same-origin yang bisa memanggil dari browser.
        None if config.is_vercel => None,
        None => Some(CorsLayer::permissive()),
    }
}

fn provider(state: &AppState, id: &str) -> AppResult<Arc<dyn AnimeProvider>> {
    state
        .registry
        .get(id)
        .ok_or_else(|| AppError::NotFound(format!("Provider '{id}' tidak dikenal")))
}

fn respond<T: Serialize>(
    provider_id: &str,
    data: T,
    pagination: Option<Pagination>,
) -> Json<ApiResponse<T>> {
    Json(ApiResponse {
        success: true,
        message: "OK".to_string(),
        data,
        meta: Some(Meta {
            provider: provider_id.to_string(),
            pagination,
        }),
    })
}

// ---------------------------------------------------------------------------
// Meta endpoint
// ---------------------------------------------------------------------------

async fn root() -> Json<Value> {
    Json(json!({
        "name": "Kaze Anime API",
        "version": VERSION,
        "api": "/api/v1",
        "health": "/health"
    }))
}

async fn health(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": VERSION,
        "uptimeSeconds": state.started_at.elapsed().as_secs()
    }))
}

async fn api_index(State(state): State<AppState>) -> Json<Value> {
    let mut routes = vec![
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/home",
            description: "Halaman utama: anime ongoing dan completed",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/schedule",
            description: "Jadwal rilis per hari",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/genres",
            description: "Daftar genre",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/anime",
            description: "Direktori anime A-Z",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/ongoing?page=1",
            description: "Daftar anime ongoing (paginated)",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/completed?page=1",
            description: "Daftar anime completed (paginated)",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/search?q=naruto",
            description: "Pencarian anime",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/genres/{genre_id}?page=1",
            description: "Anime berdasarkan genre (paginated)",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/anime/{anime_id}",
            description: "Detail anime",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/episode/{episode_id}",
            description: "Detail episode, server streaming, dan download",
        },
        RouteInfo {
            method: "GET",
            path: "/api/v1/{provider}/batch/{batch_id}",
            description: "Detail batch dan link download",
        },
        RouteInfo {
            method: "GET | POST",
            path: "/api/v1/{provider}/server/{token}",
            description: "Resolusi URL streaming dari token server",
        },
    ];
    routes.sort_by(|left, right| left.path.cmp(right.path));

    Json(json!({
        "name": "Kaze Anime API",
        "version": VERSION,
        "providers": state.registry.list(),
        "routes": routes,
        "catatan": "Provider yang belum mendukung sebuah endpoint membalas 501 PROVIDER_UNSUPPORTED, bukan data kosong."
    }))
}

async fn providers_index(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "providers": state.registry.list() }))
}

async fn not_found() -> AppError {
    AppError::NotFound("Endpoint tidak ditemukan".to_string())
}

// ---------------------------------------------------------------------------
// Handler provider
// ---------------------------------------------------------------------------

async fn home(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
) -> AppResult<Json<ApiResponse<Home>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.home().await?;
    Ok(respond(provider.id(), data, None))
}

async fn schedule(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
) -> AppResult<Json<ApiResponse<Vec<ScheduleDay>>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.schedule().await?;
    Ok(respond(provider.id(), data, None))
}

async fn genres(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
) -> AppResult<Json<ApiResponse<Vec<GenreRef>>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.genres().await?;
    Ok(respond(provider.id(), data, None))
}

async fn anime_directory(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
) -> AppResult<Json<ApiResponse<Vec<DirectoryGroup>>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.anime_directory().await?;
    Ok(respond(provider.id(), data, None))
}

async fn ongoing(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
    Query(query): Query<PageQuery>,
) -> AppResult<Json<ApiResponse<Vec<OngoingAnime>>>> {
    let provider = provider(&state, &provider_id)?;
    let result = provider.ongoing(query.page.unwrap_or(1)).await?;
    info!(
        provider = provider.id(),
        page = query.page.unwrap_or(1),
        "ongoing"
    );
    Ok(respond(provider.id(), result.items, result.pagination))
}

async fn completed(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
    Query(query): Query<PageQuery>,
) -> AppResult<Json<ApiResponse<Vec<CompletedAnime>>>> {
    let provider = provider(&state, &provider_id)?;
    let result = provider.completed(query.page.unwrap_or(1)).await?;
    Ok(respond(provider.id(), result.items, result.pagination))
}

async fn search(
    State(state): State<AppState>,
    Path(provider_id): Path<String>,
    Query(query): Query<SearchQuery>,
) -> AppResult<Json<ApiResponse<Vec<SearchAnime>>>> {
    let provider = provider(&state, &provider_id)?;
    let query = normalize_query(query.q.as_deref().unwrap_or_default())?;
    let data = provider.search(&query).await?;
    Ok(respond(provider.id(), data, None))
}

async fn genre_detail(
    State(state): State<AppState>,
    Path((provider_id, genre_id)): Path<(String, String)>,
    Query(query): Query<PageQuery>,
) -> AppResult<Json<ApiResponse<Vec<GenreAnime>>>> {
    let provider = provider(&state, &provider_id)?;
    let page = validate_page(query.page.unwrap_or(1))?;
    let result = provider.anime_by_genre(&genre_id, page).await?;
    Ok(respond(provider.id(), result.items, result.pagination))
}

async fn anime_detail(
    State(state): State<AppState>,
    Path((provider_id, anime_id)): Path<(String, String)>,
) -> AppResult<Json<ApiResponse<AnimeDetail>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.anime(&anime_id).await?;
    Ok(respond(provider.id(), data, None))
}

async fn episode_detail(
    State(state): State<AppState>,
    Path((provider_id, episode_id)): Path<(String, String)>,
) -> AppResult<Json<ApiResponse<EpisodeDetail>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.episode(&episode_id).await?;
    Ok(respond(provider.id(), data, None))
}

async fn batch_detail(
    State(state): State<AppState>,
    Path((provider_id, batch_id)): Path<(String, String)>,
) -> AppResult<Json<ApiResponse<BatchDetail>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.batch(&batch_id).await?;
    Ok(respond(provider.id(), data, None))
}

async fn server_url(
    State(state): State<AppState>,
    Path((provider_id, token)): Path<(String, String)>,
) -> AppResult<Json<ApiResponse<ServerUrl>>> {
    let provider = provider(&state, &provider_id)?;
    let data = provider.server_url(&token).await?;
    Ok(respond(provider.id(), data, None))
}
