//! Parser HTML AnimeKu.
//!
//! AnimeKu memakai kartu `.aku-sel` untuk daftar dan halaman detail berisi
//! blok `.aku-kepala` + `.aku-fakta`. Halaman tonton memakai iframe langsung,
//! jadi URL streaming bisa diambil tanpa alur token.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use scraper::{ElementRef, Html, Selector};

use crate::{
    error::{AppError, AppResult},
    models::{
        AnimeDetail, AnimeRef, CompletedAnime, EpisodeDetail, EpisodeInfo, EpisodeRef, GenreAnime,
        GenreRef, Home, OngoingAnime, Pagination, SearchAnime,
    },
    util::{clean_text, trim_title_suffix},
};

static PAGE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/page/(\d+)").expect("regex valid"));
static EPISODE_NUMBER_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Ep(?:isode|s)?\s*(\d+)").expect("regex valid"));
static DIGITS_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").expect("regex valid"));
static SCORE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+(?:\.\d+)?)").expect("regex valid"));

fn selector(css: &str) -> Selector {
    Selector::parse(css).unwrap_or_else(|error| panic!("selector tidak valid: {css}: {error}"))
}

fn select<'a>(root: &'a Html, css: &str) -> Vec<ElementRef<'a>> {
    root.select(&selector(css)).collect()
}

fn select_in<'a>(root: &ElementRef<'a>, css: &str) -> Vec<ElementRef<'a>> {
    root.select(&selector(css)).collect()
}

fn select_first<'a>(root: &'a Html, css: &str) -> Option<ElementRef<'a>> {
    root.select(&selector(css)).next()
}

fn select_first_in<'a>(root: &ElementRef<'a>, css: &str) -> Option<ElementRef<'a>> {
    root.select(&selector(css)).next()
}

fn text(element: &ElementRef<'_>) -> String {
    clean_text(&element.text().collect::<String>())
}

fn attr(element: &ElementRef<'_>, name: &str) -> Option<String> {
    element.value().attr(name).map(str::to_string)
}

fn first_text(root: &Html, css: &str) -> String {
    select_first(root, css)
        .map(|element| text(&element))
        .unwrap_or_default()
}

fn first_text_in(root: &ElementRef<'_>, css: &str) -> String {
    select_first_in(root, css)
        .map(|element| text(&element))
        .unwrap_or_default()
}

fn slug_from_href(href: &str) -> Option<String> {
    let path = href.split(['?', '#']).next()?;
    let slug = path.trim_end_matches('/').rsplit('/').next()?;
    (!slug.is_empty()).then(|| slug.to_string())
}

fn clean_anime_title(raw: &str) -> String {
    let mut title = trim_title_suffix(raw);

    for prefix in ["Nonton "] {
        if title.to_lowercase().starts_with(&prefix.to_lowercase()) {
            title = title[prefix.len()..].trim().to_string();
        }
    }

    for suffix in [" Sub Indo HD", " Sub Indo", " Subtitle Indonesia"] {
        if title.to_lowercase().ends_with(&suffix.to_lowercase()) {
            let keep = title.len() - suffix.len();
            title.truncate(keep);
            title = title.trim().to_string();
        }
    }

    title
}

fn score_from(value: &str) -> String {
    SCORE_PATTERN
        .captures(value)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string())
        .unwrap_or_default()
}

fn digits_from(value: &str) -> String {
    DIGITS_PATTERN
        .find(value)
        .map(|value| value.as_str().to_string())
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
struct Card {
    id: String,
    title: String,
    poster: String,
    episodes: String,
    score: String,
}

fn parse_card(card: &ElementRef<'_>) -> Option<Card> {
    let link =
        select_first_in(card, "a.aku-bing[href]").or_else(|| select_first_in(card, "a[href]"))?;
    let href = attr(&link, "href")?;
    let id = slug_from_href(&href)?;

    let image = select_first_in(card, "img");
    let title = {
        let heading = first_text_in(card, "h3 a");
        if heading.is_empty() {
            image
                .as_ref()
                .and_then(|image| attr(image, "alt"))
                .unwrap_or_default()
        } else {
            heading
        }
    };

    if title.is_empty() {
        return None;
    }

    Some(Card {
        id,
        title: clean_anime_title(&title),
        poster: image
            .as_ref()
            .and_then(|image| attr(image, "src"))
            .unwrap_or_default(),
        episodes: first_text_in(card, ".aku-eps"),
        score: first_text_in(card, ".aku-nilai"),
    })
}

fn parse_cards(document: &Html) -> Vec<Card> {
    select(document, ".aku-sel")
        .iter()
        .filter_map(parse_card)
        .collect()
}

// ---------------------------------------------------------------------------
// Daftar
// ---------------------------------------------------------------------------

pub fn parse_ongoing_list(html: &str) -> Vec<OngoingAnime> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();

    parse_cards(&document)
        .into_iter()
        .filter(|card| seen.insert(card.id.clone()))
        .map(|card| OngoingAnime {
            id: card.id,
            title: card.title,
            poster: card.poster,
            episode: card.episodes,
            release_day: String::new(),
            released_at: String::new(),
        })
        .collect()
}

pub fn parse_completed_list(html: &str) -> Vec<CompletedAnime> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();

    parse_cards(&document)
        .into_iter()
        .filter(|card| seen.insert(card.id.clone()))
        .map(|card| CompletedAnime {
            id: card.id,
            title: card.title,
            poster: card.poster,
            total_episodes: digits_from(&card.episodes),
            score: score_from(&card.score),
            completed_at: String::new(),
        })
        .collect()
}

pub fn parse_search(html: &str) -> Vec<SearchAnime> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();

    parse_cards(&document)
        .into_iter()
        .filter(|card| seen.insert(card.id.clone()))
        .map(|card| SearchAnime {
            id: card.id,
            title: card.title,
            poster: card.poster,
            status: String::new(),
            score: score_from(&card.score),
            genres: Vec::new(),
        })
        .collect()
}

pub fn parse_genre_detail(html: &str) -> AppResult<Vec<GenreAnime>> {
    let document = Html::parse_document(html);
    let cards = parse_cards(&document);

    if cards.is_empty() && parse_pagination(html).is_none() {
        return Err(AppError::NotFound(
            "Genre tidak ditemukan atau tidak memiliki anime".to_string(),
        ));
    }

    Ok(cards
        .into_iter()
        .map(|card| GenreAnime {
            id: card.id,
            title: card.title,
            poster: card.poster,
            studios: String::new(),
            score: score_from(&card.score),
            episodes: card.episodes,
            season: String::new(),
            synopsis: Vec::new(),
            genres: Vec::new(),
        })
        .collect())
}

pub fn parse_pagination(html: &str) -> Option<Pagination> {
    let document = Html::parse_document(html);
    let current_page = select_first(&document, ".page-numbers.current")
        .map(|element| text(&element))
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);

    let mut total_pages = current_page;
    for link in select(&document, ".page-numbers[href]") {
        let Some(href) = attr(&link, "href") else {
            continue;
        };
        if let Some(page) = PAGE_PATTERN
            .captures(&href)
            .and_then(|captures| captures.get(1))
            .and_then(|value| value.as_str().parse::<u32>().ok())
        {
            total_pages = total_pages.max(page);
        }
    }

    let next_page = (current_page < total_pages).then_some(current_page + 1);
    let prev_page = (current_page > 1).then_some(current_page - 1);

    Some(Pagination {
        current_page,
        prev_page,
        next_page,
        has_prev_page: prev_page.is_some(),
        has_next_page: next_page.is_some(),
        total_pages,
    })
}

// ---------------------------------------------------------------------------
// Detail anime
// ---------------------------------------------------------------------------

fn fact_rows(document: &Html) -> HashMap<String, String> {
    let mut rows = HashMap::new();

    for item in select(document, ".aku-fakta-b") {
        let label = first_text_in(&item, ".aku-fakta-k");
        if label.is_empty() {
            continue;
        }
        let value = first_text_in(&item, ".aku-fakta-v");
        rows.insert(label, value);
    }

    rows
}

fn fact_value(rows: &HashMap<String, String>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = rows.get(*key) {
            return value.clone();
        }
    }
    String::new()
}

fn genres_from(root: &ElementRef<'_>) -> Vec<GenreRef> {
    let mut seen = HashSet::new();
    let mut genres = Vec::new();

    for link in select_in(root, "a[href*='/genre/']") {
        let Some(href) = attr(&link, "href") else {
            continue;
        };
        let Some(id) = slug_from_href(&href) else {
            continue;
        };
        let title = text(&link);
        if title.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        genres.push(GenreRef { id, title });
    }

    genres
}

pub fn parse_anime_detail(html: &str, anime_id: &str) -> AppResult<AnimeDetail> {
    let document = Html::parse_document(html);
    let raw_title = first_text(&document, ".aku-kepala h1");
    if raw_title.is_empty() {
        return Err(AppError::NotFound(format!(
            "Anime '{anime_id}' tidak ditemukan"
        )));
    }

    let facts = fact_rows(&document);
    let caps = select(&document, ".aku-kepala .aku-cap span")
        .iter()
        .map(text)
        .collect::<Vec<_>>();

    let mut status = fact_value(&facts, &["Status"]);
    let mut studios = fact_value(&facts, &["Studio"]);
    let mut total_episodes = fact_value(&facts, &["Episode", "Total Episode"]);
    let mut score = String::new();

    for cap in &caps {
        if cap.starts_with('★') {
            score = score_from(cap);
        } else if cap.to_lowercase().contains("episode") {
            if total_episodes.is_empty() {
                total_episodes = digits_from(cap);
            }
        } else if status.is_empty()
            && ["airing", "finished", "ongoing", "completed", "tayang"]
                .iter()
                .any(|keyword| cap.to_lowercase().contains(keyword))
        {
            status = cap.clone();
        } else if studios.is_empty() {
            studios = cap.clone();
        }
    }

    let root = document.root_element();
    let mut recommendations = Vec::new();
    let mut seen = HashSet::new();
    for card in select(&document, ".aku-petak .aku-sel") {
        let Some(card) = parse_card(&card) else {
            continue;
        };
        if card.id == anime_id || !seen.insert(card.id.clone()) {
            continue;
        }
        recommendations.push(AnimeRef {
            id: card.id,
            title: card.title,
        });
        if recommendations.len() >= 12 {
            break;
        }
    }

    let episode_list = select(&document, ".aku-eplist a[href*='/play/']")
        .iter()
        .filter_map(|link| {
            let href = attr(link, "href")?;
            let id = slug_from_href(&href)?;
            let title = text(link);
            (!title.is_empty()).then_some(EpisodeRef { id, title })
        })
        .collect();

    Ok(AnimeDetail {
        id: anime_id.to_string(),
        title: clean_anime_title(&raw_title),
        japanese: String::new(),
        score,
        producers: String::new(),
        anime_type: String::new(),
        status,
        total_episodes,
        duration: String::new(),
        aired: fact_value(&facts, &["Diperbarui"]),
        studios,
        poster: select_first(&document, ".aku-kepala-gbr img")
            .and_then(|image| attr(&image, "src"))
            .unwrap_or_default(),
        synopsis: {
            let value = first_text(&document, ".aku-cerita");
            if value.is_empty() {
                Vec::new()
            } else {
                vec![value]
            }
        },
        genres: genres_from(&root),
        batch: None,
        episode_list,
        recommendations,
    })
}

// ---------------------------------------------------------------------------
// Detail episode
// ---------------------------------------------------------------------------

pub fn parse_episode_detail(html: &str, episode_id: &str) -> AppResult<EpisodeDetail> {
    let document = Html::parse_document(html);
    let raw_title = first_text(&document, ".aku-nama-eps");
    let default_stream_url = select_first(&document, ".aku-layar iframe[src]")
        .and_then(|iframe| attr(&iframe, "src"))
        .unwrap_or_default();

    if raw_title.is_empty() && default_stream_url.is_empty() {
        return Err(AppError::NotFound(format!(
            "Episode '{episode_id}' tidak ditemukan"
        )));
    }

    let mut anime_id = String::new();
    let mut previous_episode = None;
    let mut next_episode = None;

    for link in select(&document, ".aku-cap a[href]") {
        let Some(href) = attr(&link, "href") else {
            continue;
        };
        let label = text(&link);

        if label.to_lowercase().contains("semua episode") {
            anime_id = slug_from_href(&href).unwrap_or_default();
            continue;
        }

        let Some(number) = EPISODE_NUMBER_PATTERN
            .captures(&label)
            .and_then(|captures| captures.get(1))
            .map(|value| value.as_str().to_string())
        else {
            continue;
        };

        let Some(id) = slug_from_href(&href) else {
            continue;
        };

        let reference = EpisodeRef {
            id,
            title: format!("Episode {number}"),
        };

        if label.contains('←') || label.to_lowercase().contains("sebelum") {
            previous_episode = Some(reference);
        } else if label.contains('→') || label.to_lowercase().contains("selanjut") {
            next_episode = Some(reference);
        }
    }

    let episode_number = EPISODE_NUMBER_PATTERN
        .captures(&raw_title)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string());

    let mut episode_list = Vec::new();
    if let Some(previous) = &previous_episode {
        episode_list.push(previous.clone());
    }
    episode_list.push(EpisodeRef {
        id: episode_id.to_string(),
        title: episode_number
            .as_ref()
            .map(|number| format!("Episode {number}"))
            .unwrap_or_else(|| raw_title.clone()),
    });
    if let Some(next) = &next_episode {
        episode_list.push(next.clone());
    }

    let root = document.root_element();

    Ok(EpisodeDetail {
        id: episode_id.to_string(),
        title: clean_anime_title(&raw_title),
        anime_id,
        released_at: String::new(),
        default_stream_url,
        previous_episode,
        next_episode,
        servers: Vec::new(),
        downloads: Vec::new(),
        info: EpisodeInfo {
            credit: String::new(),
            encoder: String::new(),
            duration: String::new(),
            anime_type: String::new(),
            genres: genres_from(&root),
            episode_list,
        },
    })
}

/// Halaman daftar dipakai untuk mengisi `Home` karena kartu di halaman depan
/// mengarah ke episode, bukan ke halaman anime.
pub fn parse_home_lists(ongoing_html: &str, completed_html: &str) -> Home {
    let ongoing = parse_ongoing_list(ongoing_html)
        .into_iter()
        .take(12)
        .collect();
    let completed = parse_completed_list(completed_html)
        .into_iter()
        .take(12)
        .collect();

    Home { ongoing, completed }
}
