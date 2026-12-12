//! Parser HTML Otakudesu.
//!
//! Semua selector dan transformasi data ditulis khusus untuk proyek ini.
//! Fungsi parser sengaja murni (input HTML -> model) agar mudah diuji.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use scraper::{ElementRef, Html, Selector};

use crate::{
    error::{AppError, AppResult},
    models::{
        AnimeDetail, AnimeRef, BatchDetail, BatchRef, CompletedAnime, DirectoryAnime,
        DirectoryGroup, DownloadGroup, DownloadLink, EpisodeDetail, EpisodeInfo, EpisodeRef,
        GenreAnime, GenreRef, Home, OngoingAnime, Pagination, ScheduleDay, SearchAnime,
        ServerGroup, StreamingServer,
    },
    providers::otakudesu::token::{build_server_token, extract_actions},
    util::{clean_text, id_from_href, trim_title_suffix},
};

static PAGE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:page/|paged=)(\d+)").expect("regex valid"));

/// Mem-parse HTML menjadi dokumen scraper.
pub fn parse_document(html: &str) -> Html {
    Html::parse_document(html)
}

// ---------------------------------------------------------------------------
// Helper DOM
// ---------------------------------------------------------------------------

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

fn first_id(root: &Html, css: &str) -> Option<String> {
    select_first(root, css)
        .and_then(|element| attr(&element, "href"))
        .and_then(|href| id_from_href(&href))
}

fn genres_from(root: &ElementRef<'_>, css: &str) -> Vec<GenreRef> {
    let mut seen = HashSet::new();
    let mut genres = Vec::new();

    for link in select_in(root, css) {
        let Some(id) = attr(&link, "href").and_then(|href| id_from_href(&href)) else {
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

fn anime_ref_from_link(link: &ElementRef<'_>) -> Option<AnimeRef> {
    let id = attr(link, "href").and_then(|href| id_from_href(&href))?;
    let title = trim_title_suffix(&text(link));
    if title.is_empty() {
        return None;
    }
    Some(AnimeRef { id, title })
}

fn episode_ref_from_link(link: &ElementRef<'_>) -> Option<EpisodeRef> {
    let id = attr(link, "href").and_then(|href| id_from_href(&href))?;
    let title = trim_title_suffix(&text(link));
    if title.is_empty() {
        return None;
    }
    Some(EpisodeRef { id, title })
}

fn looks_like_score(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
        && value.chars().any(|character| character.is_ascii_digit())
}

fn poster_from(element: &ElementRef<'_>, css: &str) -> String {
    select_first_in(element, css)
        .and_then(|image| attr(&image, "src"))
        .unwrap_or_default()
}

fn parse_info_rows(document: &Html) -> HashMap<String, String> {
    let mut rows = HashMap::new();

    for paragraph in select(document, ".infozingle p") {
        let Some(label_element) = select_first_in(&paragraph, "b") else {
            continue;
        };
        let label = text(&label_element);
        if label.is_empty() {
            continue;
        }

        let full = text(&paragraph);
        let value = full
            .split_once(':')
            .map(|(_, value)| value.trim().to_string())
            .unwrap_or_default();

        rows.insert(label, value);
    }

    rows
}

/// Membaca blok `<b>Label</b> : nilai <br/>` pada halaman batch.
fn parse_bold_labels(container: &ElementRef<'_>) -> HashMap<String, String> {
    let children: Vec<_> = container.children().collect();
    let mut rows = HashMap::new();
    let mut index = 0;

    while index < children.len() {
        let node = &children[index];
        let is_label = node
            .value()
            .as_element()
            .map(|element| element.name() == "b")
            .unwrap_or(false);

        if !is_label {
            index += 1;
            continue;
        }

        let Some(label_element) = ElementRef::wrap(*node) else {
            index += 1;
            continue;
        };
        let label = text(&label_element);
        index += 1;

        let mut parts = Vec::new();
        while index < children.len() {
            let child = &children[index];

            if let Some(element) = child.value().as_element() {
                match element.name() {
                    "b" => break,
                    "br" => {
                        index += 1;
                        break;
                    }
                    _ => {
                        if let Some(element_ref) = ElementRef::wrap(*child) {
                            let value = text(&element_ref);
                            if !value.is_empty() {
                                parts.push(value);
                            }
                        }
                        index += 1;
                        continue;
                    }
                }
            }

            if let Some(text_node) = child.value().as_text() {
                let value = clean_text(text_node);
                if !value.is_empty() {
                    parts.push(value);
                }
            }
            index += 1;
        }

        let value = clean_text(&parts.join(" "));
        let value = value.trim_start_matches(':').trim().to_string();
        if !label.is_empty() {
            rows.insert(label, value);
        }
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

fn page_from_href(href: &str) -> Option<u32> {
    PAGE_PATTERN
        .captures(href)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<u32>().ok())
}

// ---------------------------------------------------------------------------
// Pagination
// ---------------------------------------------------------------------------

pub fn parse_pagination(document: &Html) -> Option<Pagination> {
    let container = select_first(document, ".pagination .pagenavix")?;

    let current_page = select_first_in(&container, ".page-numbers.current")
        .map(|element| text(&element))
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);

    let mut page_numbers = vec![current_page];
    for element in select_in(&container, ".page-numbers") {
        if let Some(href) = attr(&element, "href") {
            if let Some(page) = page_from_href(&href) {
                page_numbers.push(page);
            }
        } else if let Ok(page) = text(&element).parse::<u32>() {
            page_numbers.push(page);
        }
    }

    let total_pages = page_numbers.iter().copied().max().unwrap_or(current_page);

    let next_page = select_first_in(&container, ".page-numbers.next")
        .and_then(|element| attr(&element, "href"))
        .and_then(|href| page_from_href(&href))
        .or_else(|| (current_page < total_pages).then_some(current_page + 1));

    let prev_page = select_first_in(&container, ".page-numbers.prev")
        .and_then(|element| attr(&element, "href"))
        .and_then(|href| page_from_href(&href))
        .or_else(|| (current_page > 1).then_some(current_page - 1));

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
// Home, ongoing, completed
// ---------------------------------------------------------------------------

pub fn parse_home(html: &str) -> Home {
    let document = Html::parse_document(html);

    let mut ongoing = Vec::new();
    let mut completed = Vec::new();

    for (section_index, section) in select(&document, ".rseries").into_iter().enumerate() {
        let cards = select_in(&section, ".venz .detpost");

        for card in cards {
            let marker = first_text_in(&card, ".epztipe");
            let is_completed = section_index == 1 || looks_like_score(&marker);

            if is_completed {
                if let Some(anime) = parse_completed_card(&card) {
                    completed.push(anime);
                }
            } else if let Some(anime) = parse_ongoing_card(&card) {
                ongoing.push(anime);
            }
        }
    }

    Home { ongoing, completed }
}

fn parse_ongoing_card(card: &ElementRef<'_>) -> Option<OngoingAnime> {
    let link = select_first_in(card, "a[href*='/anime/']")?;
    let id = attr(&link, "href").and_then(|href| id_from_href(&href))?;
    let title = first_text_in(card, ".jdlflm");
    if title.is_empty() {
        return None;
    }

    Some(OngoingAnime {
        id,
        title: trim_title_suffix(&title),
        poster: poster_from(card, ".thumbz img"),
        episode: first_text_in(card, ".epz"),
        release_day: first_text_in(card, ".epztipe"),
        released_at: first_text_in(card, ".newnime"),
    })
}

fn parse_completed_card(card: &ElementRef<'_>) -> Option<CompletedAnime> {
    let link = select_first_in(card, "a[href*='/anime/']")?;
    let id = attr(&link, "href").and_then(|href| id_from_href(&href))?;
    let title = first_text_in(card, ".jdlflm");
    if title.is_empty() {
        return None;
    }

    Some(CompletedAnime {
        id,
        title: trim_title_suffix(&title),
        poster: poster_from(card, ".thumbz img"),
        total_episodes: first_text_in(card, ".epz")
            .trim_end_matches(" Episode")
            .trim()
            .to_string(),
        score: first_text_in(card, ".epztipe"),
        completed_at: first_text_in(card, ".newnime"),
    })
}

pub fn parse_ongoing_list(html: &str) -> Vec<OngoingAnime> {
    let document = Html::parse_document(html);
    select(&document, ".venz .detpost")
        .iter()
        .filter_map(parse_ongoing_card)
        .collect()
}

pub fn parse_completed_list(html: &str) -> Vec<CompletedAnime> {
    let document = Html::parse_document(html);
    select(&document, ".venz .detpost")
        .iter()
        .filter_map(parse_completed_card)
        .collect()
}

// ---------------------------------------------------------------------------
// Jadwal, genre, direktori
// ---------------------------------------------------------------------------

pub fn parse_schedule(html: &str) -> Vec<ScheduleDay> {
    let document = Html::parse_document(html);
    let mut days = Vec::new();

    for block in select(&document, ".kglist321") {
        let day = first_text_in(&block, "h2");
        if day.is_empty() {
            continue;
        }

        let mut anime = Vec::new();
        let mut seen = HashSet::new();
        for link in select_in(&block, "ul li a") {
            if let Some(entry) = anime_ref_from_link(&link) {
                if seen.insert(entry.id.clone()) {
                    anime.push(entry);
                }
            }
        }

        if !anime.is_empty() {
            days.push(ScheduleDay { day, anime });
        }
    }

    days
}

pub fn parse_genres(html: &str) -> Vec<GenreRef> {
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();
    let mut genres = Vec::new();

    for link in select(&document, ".genres li a") {
        let Some(id) = attr(&link, "href").and_then(|href| id_from_href(&href)) else {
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

pub fn parse_anime_directory(html: &str) -> Vec<DirectoryGroup> {
    let document = Html::parse_document(html);
    let mut groups = Vec::new();

    for block in select(&document, ".daftarkartun .bariskelom") {
        let letter = first_text_in(&block, ".barispenz");
        if letter.is_empty() {
            continue;
        }

        let mut anime = Vec::new();
        let mut seen = HashSet::new();

        for link in select_in(&block, ".jdlbar a[href*='/anime/']") {
            let Some(id) = attr(&link, "href").and_then(|href| id_from_href(&href)) else {
                continue;
            };

            let marker = select_in(&link, "span")
                .iter()
                .map(text)
                .find(|value| !value.is_empty());

            let mut title = text(&link);
            for status in ["On-Going", "Ongoing", "Completed"] {
                if title.to_lowercase().ends_with(&status.to_lowercase()) {
                    title.truncate(title.len() - status.len());
                    title = title.trim().to_string();
                    break;
                }
            }
            title = trim_title_suffix(&title);

            if title.is_empty() || !seen.insert(id.clone()) {
                continue;
            }

            let status = marker.map(|value| {
                if value.to_lowercase().contains("going") {
                    "Ongoing".to_string()
                } else if value.to_lowercase().contains("complete") {
                    "Completed".to_string()
                } else {
                    value
                }
            });

            anime.push(DirectoryAnime { id, title, status });
        }

        if !anime.is_empty() {
            groups.push(DirectoryGroup { letter, anime });
        }
    }

    groups
}

// ---------------------------------------------------------------------------
// Pencarian dan filter genre
// ---------------------------------------------------------------------------

pub fn parse_search(html: &str) -> Vec<SearchAnime> {
    let document = Html::parse_document(html);
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    for item in select(&document, ".chivsrc > li") {
        let Some(link) = select_first_in(&item, "h2 a[href*='/anime/']") else {
            continue;
        };
        let Some(id) = attr(&link, "href").and_then(|href| id_from_href(&href)) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }

        let title = trim_title_suffix(&text(&link));
        if title.is_empty() {
            continue;
        }

        let poster = poster_from(&item, "img");
        let mut status = String::new();
        let mut score = String::new();

        for set in select_in(&item, ".set") {
            let value = text(&set);
            let Some((label, content)) = value.split_once(':') else {
                continue;
            };
            match label.trim().to_lowercase().as_str() {
                "status" => status = content.trim().to_string(),
                "rating" | "score" => score = content.trim().to_string(),
                _ => {}
            }
        }

        results.push(SearchAnime {
            id,
            title,
            poster,
            status,
            score,
            genres: genres_from(&item, "a[href*='/genres/']"),
        });
    }

    results
}

pub fn parse_genre_detail(html: &str) -> AppResult<Vec<GenreAnime>> {
    let document = Html::parse_document(html);
    let cards = select(&document, ".col-anime");

    if cards.is_empty() && parse_pagination(&document).is_none() {
        return Err(AppError::NotFound(
            "Genre tidak ditemukan atau tidak memiliki anime".to_string(),
        ));
    }

    Ok(cards
        .iter()
        .filter_map(|card| {
            let link = select_first_in(card, ".col-anime-title a[href*='/anime/']")?;
            let id = attr(&link, "href").and_then(|href| id_from_href(&href))?;
            let title = trim_title_suffix(&text(&link));
            if title.is_empty() {
                return None;
            }

            let synopsis = select_in(card, ".col-synopsis p")
                .iter()
                .map(text)
                .filter(|paragraph| !paragraph.is_empty())
                .collect::<Vec<_>>();

            Some(GenreAnime {
                id,
                title,
                poster: poster_from(card, ".col-anime-cover img"),
                studios: first_text_in(card, ".col-anime-studio"),
                score: first_text_in(card, ".col-anime-rating"),
                episodes: first_text_in(card, ".col-anime-eps"),
                season: first_text_in(card, ".col-anime-date"),
                synopsis,
                genres: genres_from(card, ".col-anime-genre a[href*='/genres/']"),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Detail anime
// ---------------------------------------------------------------------------

pub fn parse_anime_detail(html: &str, anime_id: &str) -> AppResult<AnimeDetail> {
    let document = Html::parse_document(html);
    let raw_title = first_text(&document, ".jdlrx h1");
    let info = parse_info_rows(&document);

    if raw_title.is_empty() && info.is_empty() {
        return Err(AppError::NotFound(format!(
            "Anime '{anime_id}' tidak ditemukan"
        )));
    }

    let title = {
        let from_info = info_value(&info, &["Judul"]);
        if from_info.is_empty() {
            trim_title_suffix(&raw_title)
        } else {
            trim_title_suffix(&from_info)
        }
    };

    let synopsis = select(&document, ".sinopc p")
        .iter()
        .map(text)
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>();

    let mut batch = None;
    for list in select(&document, ".episodelist") {
        let Some(link) = select_first_in(&list, "a[href*='/batch/']") else {
            continue;
        };
        let Some(id) = attr(&link, "href").and_then(|href| id_from_href(&href)) else {
            continue;
        };
        batch = Some(BatchRef {
            id,
            title: trim_title_suffix(&text(&link))
                .replace(" [BATCH]", "")
                .replace("[BATCH]", "")
                .trim()
                .to_string(),
        });
        break;
    }

    let mut episode_list = Vec::new();
    let mut seen_episodes = HashSet::new();
    for link in select(&document, ".episodelist a[href*='/episode/']") {
        if let Some(episode) = episode_ref_from_link(&link) {
            if seen_episodes.insert(episode.id.clone()) {
                episode_list.push(episode);
            }
        }
    }

    let mut recommendations = Vec::new();
    let mut seen_anime = HashSet::new();
    for link in select(
        &document,
        ".isi-recommend-anime-series .judul-anime a[href*='/anime/']",
    ) {
        if let Some(entry) = anime_ref_from_link(&link) {
            if entry.id != anime_id && seen_anime.insert(entry.id.clone()) {
                recommendations.push(entry);
            }
        }
    }

    Ok(AnimeDetail {
        id: anime_id.to_string(),
        title,
        japanese: info_value(&info, &["Japanese"]),
        score: info_value(&info, &["Skor", "Score", "Rating"]),
        producers: info_value(&info, &["Produser", "Producer", "Producers"]),
        anime_type: info_value(&info, &["Tipe", "Type"]),
        status: info_value(&info, &["Status"]),
        total_episodes: info_value(&info, &["Total Episode", "Episodes"]),
        duration: info_value(&info, &["Durasi", "Duration"]),
        aired: info_value(&info, &["Tanggal Rilis", "Aired"]),
        studios: info_value(&info, &["Studio", "Studios"]),
        poster: poster_from(&document.root_element(), ".fotoanime > img"),
        synopsis,
        genres: genres_from(&document.root_element(), ".infozingle a[href*='/genres/']"),
        batch,
        episode_list,
        recommendations,
    })
}

// ---------------------------------------------------------------------------
// Detail episode
// ---------------------------------------------------------------------------

pub fn parse_episode_detail(
    html: &str,
    episode_id: &str,
    referer: &str,
) -> AppResult<EpisodeDetail> {
    let document = Html::parse_document(html);
    let title = first_text(&document, ".posttl");
    if title.is_empty() {
        return Err(AppError::NotFound(format!(
            "Episode '{episode_id}' tidak ditemukan"
        )));
    }

    let info = parse_info_rows(&document);
    let actions = extract_actions(html);

    let anime_id = select_first(&document, ".alert-info a[href*='/anime/']")
        .and_then(|link| attr(&link, "href"))
        .and_then(|href| id_from_href(&href))
        .or_else(|| first_id(&document, "a[href*='/anime/']"))
        .unwrap_or_default();

    let released_at = select(&document, ".kategoz span")
        .iter()
        .map(text)
        .find_map(|value| {
            value
                .strip_prefix("Release on ")
                .or_else(|| value.strip_prefix("Release on"))
                .map(|value| value.trim().to_string())
        })
        .unwrap_or_default();

    let default_stream_url = select_first(&document, ".player-embed iframe[src]")
        .and_then(|iframe| attr(&iframe, "src"))
        .unwrap_or_default();

    let mut previous_episode = None;
    let mut next_episode = None;

    for link in select(&document, ".prevnext .flir a[href*='/episode/']") {
        let label = format!(
            "{} {}",
            attr(&link, "title").unwrap_or_default().to_lowercase(),
            text(&link).to_lowercase()
        );
        let candidate = attr(&link, "href").and_then(|href| id_from_href(&href));
        let Some(candidate) = candidate else {
            continue;
        };

        if label.contains("sebelum") || label.contains("previous") {
            previous_episode = Some(EpisodeRef {
                title: format!("Episode {}", episode_number(&candidate).unwrap_or_default())
                    .trim()
                    .to_string(),
                id: candidate,
            });
        } else if label.contains("selanjut") || label.contains("next") {
            next_episode = Some(EpisodeRef {
                title: format!("Episode {}", episode_number(&candidate).unwrap_or_default())
                    .trim()
                    .to_string(),
                id: candidate,
            });
        }
    }

    if previous_episode.is_none() || next_episode.is_none() {
        let options: Vec<(String, String)> = select(&document, "#selectcog option[value]")
            .iter()
            .filter_map(|option| {
                let value = attr(option, "value")?;
                if value == "0" || !value.starts_with("http") {
                    return None;
                }
                let id = id_from_href(&value)?;
                Some((id, text(option)))
            })
            .collect();

        if let Some(position) = options.iter().position(|(id, _)| id == episode_id) {
            if previous_episode.is_none() {
                if let Some((id, title)) = options.get(position + 1) {
                    previous_episode = Some(EpisodeRef {
                        id: id.clone(),
                        title: title.clone(),
                    });
                }
            }
            if next_episode.is_none() && position > 0 {
                if let Some((id, title)) = options.get(position - 1) {
                    next_episode = Some(EpisodeRef {
                        id: id.clone(),
                        title: title.clone(),
                    });
                }
            }
        }
    }

    let mut servers = Vec::new();
    for group in select(&document, ".mirrorstream > ul") {
        let quality = group
            .value()
            .classes()
            .find(|class| class.starts_with('m') && class.ends_with('p'))
            .map(|class| class.trim_start_matches('m').to_string())
            .unwrap_or_else(|| {
                first_text_in(&group, "span.dashicons")
                    .trim_start_matches("Mirror ")
                    .to_string()
            });

        let mut server_list = Vec::new();
        for link in select_in(&group, "a[data-content]") {
            let name = text(&link);
            let data_content = attr(&link, "data-content").unwrap_or_default();
            let token = if actions.len() >= 2 {
                build_server_token(&data_content, referer, &actions[0], &actions[1])
            } else {
                None
            };

            server_list.push(StreamingServer { name, token });
        }

        if !server_list.is_empty() {
            servers.push(ServerGroup {
                quality,
                servers: server_list,
            });
        }
    }

    let mut episode_list = Vec::new();
    let mut seen_episodes = HashSet::new();
    for link in select(&document, ".keyingpost li a[href*='/episode/']") {
        if let Some(episode) = episode_ref_from_link(&link) {
            if seen_episodes.insert(episode.id.clone()) {
                episode_list.push(episode);
            }
        }
    }

    Ok(EpisodeDetail {
        id: episode_id.to_string(),
        title: trim_title_suffix(&title),
        anime_id,
        released_at,
        default_stream_url,
        previous_episode,
        next_episode,
        servers,
        downloads: parse_downloads(&document, ".download ul li"),
        info: EpisodeInfo {
            credit: info_value(&info, &["Credit"]),
            encoder: info_value(&info, &["Encoder"]),
            duration: info_value(&info, &["Duration", "Durasi"]),
            anime_type: info_value(&info, &["Tipe", "Type"]),
            genres: genres_from(&document.root_element(), ".infozingle a[href*='/genres/']"),
            episode_list,
        },
    })
}

fn episode_number(id: &str) -> Option<String> {
    let marker = "episode-";
    let start = id.find(marker)? + marker.len();
    let number: String = id[start..]
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    (!number.is_empty()).then_some(number)
}

// ---------------------------------------------------------------------------
// Detail batch
// ---------------------------------------------------------------------------

pub fn parse_batch_detail(html: &str, batch_id: &str) -> AppResult<BatchDetail> {
    let document = Html::parse_document(html);
    let info_container = select_first(&document, ".animeinfo .kiri .infos");
    let info = info_container
        .as_ref()
        .map(parse_bold_labels)
        .unwrap_or_default();

    let raw_title = first_text(&document, ".jdlrx h1");
    let title = {
        let from_info = info_value(&info, &["Judul"]);
        if from_info.is_empty() {
            trim_title_suffix(&raw_title)
        } else {
            trim_title_suffix(&from_info)
        }
    };

    if title.is_empty() && info.is_empty() {
        return Err(AppError::NotFound(format!(
            "Batch '{batch_id}' tidak ditemukan"
        )));
    }

    let anime_id = select_first(&document, ".totalepisode a[href*='/anime/']")
        .and_then(|link| attr(&link, "href"))
        .and_then(|href| id_from_href(&href))
        .or_else(|| first_id(&document, ".animeinfo a[href*='/anime/']"))
        .unwrap_or_default();

    let genres = info_container
        .as_ref()
        .map(|container| genres_from(container, "a[href*='/genres/']"))
        .unwrap_or_default();

    Ok(BatchDetail {
        id: batch_id.to_string(),
        title,
        anime_id,
        poster: poster_from(&document.root_element(), ".imganime img"),
        japanese: info_value(&info, &["Japanese"]),
        anime_type: info_value(&info, &["Type", "Tipe"]),
        score: info_value(&info, &["Rating", "Skor", "Score"]),
        total_episodes: info_value(&info, &["Episodes", "Total Episode"]),
        duration: info_value(&info, &["Duration", "Durasi"]),
        studios: info_value(&info, &["Studios", "Studio"]),
        producers: info_value(&info, &["Producers", "Produser"]),
        aired: info_value(&info, &["Aired", "Tanggal Rilis"]),
        credit: info_value(&info, &["Credit"]),
        downloads: parse_downloads(&document, ".batchlink ul li"),
        genres,
    })
}

fn parse_downloads(document: &Html, css: &str) -> Vec<DownloadGroup> {
    let mut groups = Vec::new();

    for item in select(document, css) {
        let quality = first_text_in(&item, "strong");
        if quality.is_empty() {
            continue;
        }

        let links = select_in(&item, "a[href]")
            .iter()
            .filter_map(|link| {
                let url = attr(link, "href")?;
                if url.starts_with('#') {
                    return None;
                }
                Some(DownloadLink {
                    host: text(link),
                    url,
                })
            })
            .collect::<Vec<_>>();

        if links.is_empty() {
            continue;
        }

        groups.push(DownloadGroup {
            quality,
            size: first_text_in(&item, "i"),
            links,
        });
    }

    groups
}
