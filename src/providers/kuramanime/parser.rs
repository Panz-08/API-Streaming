//! Parser HTML Kuramanime.
//!
//! Kuramanime memakai struktur yang sangat berbeda dari Otakudesu: kartu anime
//! berupa anchor berisi `.product__sidebar__view__item`, sedangkan halaman
//! detail memakai blok `.anime__details__widget`. Semua fungsi di sini murni
//! (HTML -> model) supaya bisa diuji tanpa jaringan.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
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

static ANIME_ID_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/anime/(\d+)").expect("regex valid"));
static EPISODE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/episode/(\d+)").expect("regex valid"));
static PAGE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[?&]page=(\d+)").expect("regex valid"));
static SCORE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d+(?:\.\d+)?$").expect("regex valid"));
static BR_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").expect("regex valid"));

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

fn anime_id_from_href(href: &str) -> Option<String> {
    ANIME_ID_PATTERN
        .captures(href)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string())
}

fn looks_like_score(value: &str) -> bool {
    SCORE_PATTERN.is_match(value.trim())
}

fn poster_from(card: &ElementRef<'_>) -> String {
    select_first_in(card, ".product__item__pic[data-setbg]")
        .and_then(|element| attr(&element, "data-setbg"))
        .or_else(|| {
            select_first_in(card, ".product__sidebar__view__item[data-setbg]")
                .and_then(|element| attr(&element, "data-setbg"))
        })
        .or_else(|| {
            select_first_in(card, "[data-setbg]").and_then(|element| attr(&element, "data-setbg"))
        })
        .or_else(|| select_first_in(card, "img").and_then(|image| attr(&image, "src")))
        .unwrap_or_default()
}

/// Mengambil link anime dari sebuah kartu.
///
/// Kuramanime punya dua markup kartu: versi tanpa JavaScript memakai anchor
/// yang langsung berisi `.product__sidebar__view__item`, sedangkan versi
/// browser memakai `.product__item` dengan anchor di dalamnya.
fn card_href(card: &ElementRef<'_>) -> Option<String> {
    if let Some(href) = attr(card, "href") {
        if ANIME_ID_PATTERN.is_match(&href) {
            return Some(href);
        }
    }

    select_first_in(card, "a[href*='/anime/']").and_then(|link| attr(&link, "href"))
}

fn card_title(card: &ElementRef<'_>) -> String {
    let title = first_text_in(card, "h5.sidebar-title-h5");
    if !title.is_empty() {
        return title;
    }

    let title = first_text_in(card, "h5 a");
    if !title.is_empty() {
        return title;
    }

    first_text_in(card, "h5")
}

fn cards_in<'a>(root: &ElementRef<'a>) -> Vec<ElementRef<'a>> {
    let cards = select_in(root, ".product__item");
    if !cards.is_empty() {
        return cards;
    }

    select_in(root, ".filter__gallery a[href*='/anime/']")
}

/// Mengambil kartu milik satu section di halaman depan.
///
/// Section dibatasi pada `.trending__product` supaya kartu sidebar tidak
/// tercampur. Tanpa batas itu, kedua section bisa memakai galeri yang sama.
fn cards_under_heading<'a>(document: &'a Html, heading_text: &str) -> Vec<ElementRef<'a>> {
    for heading in select(document, "h4") {
        if !text(&heading).eq_ignore_ascii_case(heading_text) {
            continue;
        }

        for ancestor in heading.ancestors() {
            let Some(element) = ElementRef::wrap(ancestor) else {
                continue;
            };
            let classes = element.value().attr("class").unwrap_or_default();
            if !classes
                .split_whitespace()
                .any(|class| class == "trending__product")
            {
                continue;
            }

            let cards = cards_in(&element);
            if !cards.is_empty() {
                return cards;
            }
        }
    }

    Vec::new()
}

fn list_cards(document: &Html) -> Vec<ElementRef<'_>> {
    let cards = select(document, ".product__item");
    if !cards.is_empty() {
        return cards;
    }

    let mut cards = select(document, "#animeList .filter__gallery a[href*='/anime/']");
    if cards.is_empty() {
        cards = select(document, ".filter__gallery a[href*='/anime/']");
    }
    cards
}

// ---------------------------------------------------------------------------
// Kartu anime
// ---------------------------------------------------------------------------

fn parse_ongoing_card(card: &ElementRef<'_>) -> Option<OngoingAnime> {
    let href = card_href(card)?;
    let id = anime_id_from_href(&href)?;
    let title = card_title(card);
    if title.is_empty() {
        return None;
    }

    Some(OngoingAnime {
        id,
        title: trim_title_suffix(&title),
        poster: poster_from(card),
        episode: first_text_in(card, ".ep"),
        release_day: String::new(),
        released_at: String::new(),
    })
}

fn parse_completed_card(card: &ElementRef<'_>) -> Option<CompletedAnime> {
    let href = card_href(card)?;
    let id = anime_id_from_href(&href)?;
    let title = card_title(card);
    if title.is_empty() {
        return None;
    }

    let marker = first_text_in(card, ".ep");
    let (total_episodes, score) = if looks_like_score(&marker) {
        (String::new(), marker)
    } else {
        let total = marker
            .split('/')
            .nth(1)
            .map(str::trim)
            .filter(|value| !value.is_empty() && *value != "?")
            .unwrap_or_default()
            .to_string();
        (total, String::new())
    };

    Some(CompletedAnime {
        id,
        title: trim_title_suffix(&title),
        poster: poster_from(card),
        total_episodes,
        score,
        completed_at: String::new(),
    })
}

// ---------------------------------------------------------------------------
// Home, ongoing, completed, search
// ---------------------------------------------------------------------------

pub fn parse_home(html: &str) -> Home {
    let document = Html::parse_document(html);

    let ongoing = cards_under_heading(&document, "Sedang Tayang")
        .iter()
        .filter_map(parse_ongoing_card)
        .collect();

    let completed = cards_under_heading(&document, "Selesai Tayang")
        .iter()
        .filter_map(parse_completed_card)
        .collect();

    Home { ongoing, completed }
}

pub fn parse_ongoing_list(html: &str) -> Vec<OngoingAnime> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();

    list_cards(&document)
        .iter()
        .filter_map(parse_ongoing_card)
        .filter(|anime| seen.insert(anime.id.clone()))
        .collect()
}

pub fn parse_completed_list(html: &str) -> Vec<CompletedAnime> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();

    list_cards(&document)
        .iter()
        .filter_map(parse_completed_card)
        .filter(|anime| seen.insert(anime.id.clone()))
        .collect()
}

pub fn parse_search(html: &str) -> Vec<SearchAnime> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();

    list_cards(&document)
        .iter()
        .filter_map(|card| {
            let href = card_href(card)?;
            let id = anime_id_from_href(&href)?;
            if !seen.insert(id.clone()) {
                return None;
            }

            let title = card_title(card);
            if title.is_empty() {
                return None;
            }

            let marker = first_text_in(card, ".ep");
            let score = if looks_like_score(&marker) {
                marker
            } else {
                String::new()
            };

            Some(SearchAnime {
                id,
                title: trim_title_suffix(&title),
                poster: poster_from(card),
                status: String::new(),
                score,
                genres: Vec::new(),
            })
        })
        .collect()
}

pub fn parse_pagination(html: &str) -> Option<Pagination> {
    let document = Html::parse_document(html);

    let (current_page, links) =
        if let Some(nav) = select_first(&document, "nav[aria-label='Pagination Navigation']") {
            let current_page = select_first_in(&nav, "[aria-current='page']")
                .map(|element| text(&element))
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1);
            let links = select_in(&nav, "a[href*='page=']")
                .iter()
                .filter_map(|link| attr(link, "href"))
                .collect::<Vec<_>>();
            (current_page, links)
        } else {
            let current_page = select_first(&document, ".current-page")
                .map(|element| text(&element))
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1);
            let links = select(&document, ".page__link[href]")
                .iter()
                .filter_map(|link| attr(link, "href"))
                .collect::<Vec<_>>();
            if links.is_empty() {
                return None;
            }
            (current_page, links)
        };

    let mut total_pages = current_page;
    for href in links {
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
// Genre
// ---------------------------------------------------------------------------

pub fn parse_genres(html: &str) -> Vec<GenreRef> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();
    let mut genres = Vec::new();

    for link in select(
        &document,
        ".kuramanime__genres li a[href*='/properties/genre/']",
    ) {
        let Some(href) = attr(&link, "href") else {
            continue;
        };
        let Some(id) = href
            .split('/')
            .rfind(|segment| !segment.is_empty())
            .and_then(|segment| segment.split('?').next())
            .map(str::to_string)
        else {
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

pub fn parse_genre_detail(html: &str) -> AppResult<Vec<GenreAnime>> {
    let document = Html::parse_document(html);
    let cards = list_cards(&document);

    if cards.is_empty() && parse_pagination(html).is_none() {
        return Err(AppError::NotFound(
            "Genre tidak ditemukan atau tidak memiliki anime".to_string(),
        ));
    }

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for card in cards {
        let Some(href) = card_href(&card) else {
            continue;
        };
        let Some(id) = anime_id_from_href(&href) else {
            continue;
        };
        let title = card_title(&card);
        if title.is_empty() || !seen.insert(id.clone()) {
            continue;
        }

        let marker = first_text_in(&card, ".ep");
        let score = if looks_like_score(&marker) {
            marker.clone()
        } else {
            String::new()
        };
        let episodes = if marker.to_lowercase().starts_with("ep ") {
            marker
        } else {
            String::new()
        };

        items.push(GenreAnime {
            id,
            title: trim_title_suffix(&title),
            poster: poster_from(&card),
            studios: String::new(),
            score,
            episodes,
            season: String::new(),
            synopsis: Vec::new(),
            genres: Vec::new(),
        });
    }

    Ok(items)
}

// ---------------------------------------------------------------------------
// Detail anime
// ---------------------------------------------------------------------------

fn info_rows(document: &Html) -> HashMap<String, String> {
    let mut rows = HashMap::new();

    for item in select(document, ".anime__details__widget li") {
        let label = select_first_in(&item, ".col-3 span")
            .map(|element| text(&element))
            .map(|value| value.trim_end_matches(':').trim().to_string())
            .unwrap_or_default();
        if label.is_empty() {
            continue;
        }

        let value = select_first_in(&item, ".col-9")
            .map(|element| text(&element))
            .unwrap_or_default();
        rows.insert(label, value);
    }

    rows
}

fn info_value(rows: &HashMap<String, String>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = rows.get(*key) {
            return value.clone();
        }
    }
    String::new()
}

fn synopsis_from(element: &ElementRef<'_>) -> Vec<String> {
    let html = element.inner_html();
    let normalized = BR_PATTERN.replace_all(&html, "\n");

    normalized
        .split('\n')
        .map(|part| {
            let fragment = Html::parse_fragment(part);
            clean_text(&fragment.root_element().text().collect::<String>())
        })
        .filter(|paragraph| !paragraph.is_empty())
        .collect()
}

fn poster_from_detail(document: &Html) -> String {
    select_first(document, ".anime__details__pic__mobile[data-setbg]")
        .or_else(|| select_first(document, ".anime__details__pic[data-setbg]"))
        .or_else(|| select_first(document, "[data-setbg]"))
        .and_then(|element| attr(&element, "data-setbg"))
        .unwrap_or_default()
}

pub fn parse_anime_detail(html: &str, anime_id: &str) -> AppResult<AnimeDetail> {
    let document = Html::parse_document(html);
    let title = first_text(&document, ".anime__details__title h3");
    let info = info_rows(&document);

    if title.is_empty() && info.is_empty() {
        return Err(AppError::NotFound(format!(
            "Anime '{anime_id}' tidak ditemukan"
        )));
    }

    let mut episode_numbers = BTreeSet::new();
    for captures in EPISODE_PATTERN.captures_iter(html) {
        if let Some(number) = captures
            .get(1)
            .and_then(|value| value.as_str().parse::<u32>().ok())
        {
            episode_numbers.insert(number);
        }
    }

    let episode_list = episode_numbers
        .iter()
        .map(|number| EpisodeRef {
            id: format!("{anime_id}-{number}"),
            title: format!("Episode {number}"),
        })
        .collect();

    let mut recommendations = Vec::new();
    let mut seen = HashSet::new();
    for link in select(
        &document,
        ".anime__details__review__related_anime a[href*='/anime/']",
    ) {
        let Some(href) = attr(&link, "href") else {
            continue;
        };
        let Some(id) = anime_id_from_href(&href) else {
            continue;
        };
        let title = trim_title_suffix(text(&link).trim_start_matches('-').trim());
        if title.is_empty() || id == anime_id || !seen.insert(id.clone()) {
            continue;
        }
        recommendations.push(AnimeRef { id, title });
    }

    let genres = select(
        &document,
        ".anime__details__widget a[href*='/properties/genre/']",
    )
    .iter()
    .filter_map(|link| {
        let href = attr(link, "href")?;
        let id = href
            .split('/')
            .rfind(|segment| !segment.is_empty())?
            .split('?')
            .next()?
            .to_string();
        let title = text(link);
        (!title.is_empty()).then_some(GenreRef { id, title })
    })
    .collect();

    let score = info_value(&info, &["Skor", "Score", "Rating"])
        .split('/')
        .next()
        .unwrap_or_default()
        .trim()
        .to_string();

    Ok(AnimeDetail {
        id: anime_id.to_string(),
        title: trim_title_suffix(&title),
        japanese: first_text(&document, ".anime__details__title > span"),
        score,
        producers: info_value(&info, &["Produser", "Producer", "Producers"]),
        anime_type: info_value(&info, &["Tipe", "Type"]),
        status: info_value(&info, &["Status"]),
        total_episodes: info_value(&info, &["Episode", "Total Episode", "Episodes"]),
        duration: info_value(&info, &["Durasi", "Duration"]),
        aired: info_value(&info, &["Tayang", "Tanggal Rilis", "Aired"]),
        studios: info_value(&info, &["Studio", "Studios"]),
        poster: poster_from_detail(&document),
        synopsis: select_first(&document, "#synopsisField")
            .map(|element| synopsis_from(&element))
            .unwrap_or_default(),
        genres,
        batch: None,
        episode_list,
        recommendations,
    })
}

// ---------------------------------------------------------------------------
// Detail episode
// ---------------------------------------------------------------------------
pub fn parse_episode_id(episode_id: &str) -> AppResult<(String, u32)> {
    let (anime_id, number) = episode_id.rsplit_once('-').ok_or_else(|| {
        AppError::BadRequest("ID episode harus berbentuk {anime_id}-{nomor}".to_string())
    })?;

    if anime_id.is_empty() || !anime_id.chars().all(|character| character.is_ascii_digit()) {
        return Err(AppError::BadRequest(
            "ID anime pada episode tidak valid".to_string(),
        ));
    }

    let number = number
        .parse::<u32>()
        .map_err(|_| AppError::BadRequest("Nomor episode tidak valid".to_string()))?;

    Ok((anime_id.to_string(), number))
}

pub fn parse_episode_detail(html: &str, episode_id: &str) -> AppResult<EpisodeDetail> {
    let (anime_id, number) = parse_episode_id(episode_id)?;
    let document = Html::parse_document(html);

    let title = first_text(&document, "title")
        .trim_end_matches(" - Kuramanime")
        .trim()
        .to_string();
    if title.is_empty() {
        return Err(AppError::NotFound(format!(
            "Episode '{episode_id}' tidak ditemukan"
        )));
    }

    let mut numbers = BTreeSet::new();
    for captures in EPISODE_PATTERN.captures_iter(html) {
        if let Some(value) = captures
            .get(1)
            .and_then(|value| value.as_str().parse::<u32>().ok())
        {
            numbers.insert(value);
        }
    }
    numbers.insert(number);

    let episode_list = numbers
        .iter()
        .map(|value| EpisodeRef {
            id: format!("{anime_id}-{value}"),
            title: format!("Episode {value}"),
        })
        .collect();

    let previous_episode = numbers.range(..number).next_back().map(|value| EpisodeRef {
        id: format!("{anime_id}-{value}"),
        title: format!("Episode {value}"),
    });
    let next_episode = numbers
        .range((number + 1)..)
        .next()
        .map(|value| EpisodeRef {
            id: format!("{anime_id}-{value}"),
            title: format!("Episode {value}"),
        });

    let default_stream_url = select_first(&document, "iframe[src]")
        .and_then(|iframe| attr(&iframe, "src"))
        .unwrap_or_default();

    Ok(EpisodeDetail {
        id: episode_id.to_string(),
        title,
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
            genres: Vec::new(),
            episode_list,
        },
    })
}
