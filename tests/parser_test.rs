use kaze_anime_api::{
    error::AppError,
    providers::otakudesu::{
        parser::{
            parse_anime_detail, parse_anime_directory, parse_batch_detail, parse_completed_list,
            parse_document, parse_episode_detail, parse_genre_detail, parse_genres, parse_home,
            parse_ongoing_list, parse_pagination, parse_schedule, parse_search,
        },
        token::decode_server_token,
    },
};

#[test]
fn home_contains_ongoing_and_completed() {
    let home = parse_home(include_str!("fixtures/home.html"));

    assert_eq!(home.ongoing.len(), 1);
    assert_eq!(home.ongoing[0].id, "uchi-otouto-sumimasen-sub-indo");
    assert_eq!(home.ongoing[0].episode, "Episode 23");
    assert_eq!(home.ongoing[0].release_day, "Sabtu");

    assert_eq!(home.completed.len(), 1);
    assert_eq!(home.completed[0].id, "yomi-tsugai-sub-indo");
    assert_eq!(home.completed[0].total_episodes, "24");
    assert_eq!(home.completed[0].score, "7.80");
}

#[test]
fn ongoing_list_and_pagination_are_parsed() {
    let html = include_str!("fixtures/ongoing.html");
    let items = parse_ongoing_list(html);
    let pagination = parse_pagination(&parse_document(html)).expect("pagination");

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Tokyo Revengers Season 4");
    assert_eq!(pagination.current_page, 1);
    assert_eq!(pagination.prev_page, None);
    assert_eq!(pagination.next_page, Some(2));
    assert_eq!(pagination.total_pages, 3);
    assert!(pagination.has_next_page);
    assert!(!pagination.has_prev_page);
}

#[test]
fn completed_list_is_parsed() {
    let html = include_str!("fixtures/completed.html");
    let items = parse_completed_list(html);

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Yomi no Tsugai");
    assert_eq!(items[0].total_episodes, "24");
}

#[test]
fn schedule_groups_by_day() {
    let days = parse_schedule(include_str!("fixtures/schedule.html"));

    assert_eq!(days.len(), 2);
    assert_eq!(days[0].day, "Senin");
    assert_eq!(days[0].anime.len(), 2);
    assert_eq!(days[1].day, "Selasa");
    assert_eq!(days[1].anime[0].id, "psyren-sub-indo");
}

#[test]
fn genres_are_parsed() {
    let genres = parse_genres(include_str!("fixtures/genres.html"));

    assert_eq!(genres.len(), 3);
    assert_eq!(genres[0].id, "action");
    assert_eq!(genres[2].title, "Sci-Fi");
}

#[test]
fn anime_directory_groups_and_status_are_parsed() {
    let groups = parse_anime_directory(include_str!("fixtures/anime-list.html"));

    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].letter, "#");
    assert_eq!(groups[0].anime.len(), 2);
    assert_eq!(
        groups[0].anime[0].title,
        "#Compass 2.0: Sentou Setsuri Kaiseki System"
    );
    assert_eq!(groups[0].anime[1].title, "#Zombie Sagashitemasu");
    assert_eq!(groups[0].anime[1].status.as_deref(), Some("Ongoing"));
    assert_eq!(groups[1].letter, "A");
}

#[test]
fn search_results_are_parsed() {
    let results = parse_search(include_str!("fixtures/search.html"));

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "borot-sub-indo");
    assert_eq!(results[0].title, "Boruto: Naruto Next Generations");
    assert_eq!(results[0].status, "Drop");
    assert_eq!(results[0].score, "6.15");
    assert_eq!(results[0].genres.len(), 2);
}

#[test]
fn genre_detail_and_pagination_are_parsed() {
    let html = include_str!("fixtures/genre-detail.html");
    let items = parse_genre_detail(html).expect("genre detail");
    let pagination = parse_pagination(&parse_document(html)).expect("pagination");

    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].title,
        "Hyouken no Majutsushi ga Sekai wo Suberu Season 2"
    );
    assert_eq!(items[0].studios, "Zero-G");
    assert_eq!(items[0].synopsis.len(), 2);
    assert_eq!(items[0].genres.len(), 2);
    assert_eq!(pagination.next_page, Some(2));
}

#[test]
fn anime_detail_is_parsed() {
    let detail = parse_anime_detail(
        include_str!("fixtures/anime-detail.html"),
        "yomi-tsugai-sub-indo",
    )
    .expect("anime detail");

    assert_eq!(detail.title, "Yomi no Tsugai");
    assert_eq!(detail.japanese, "黄泉のツガイ");
    assert_eq!(detail.total_episodes, "24");
    assert_eq!(detail.genres.len(), 2);
    assert_eq!(detail.synopsis.len(), 2);
    assert_eq!(detail.episode_list.len(), 2);
    assert_eq!(detail.episode_list[0].id, "yntgi-episode-24-sub-indo");

    let batch = detail.batch.expect("batch");
    assert_eq!(batch.id, "yntgi-batch-sub-indo");
    assert_eq!(batch.title, "Yomi no Tsugai");

    assert_eq!(detail.recommendations.len(), 1);
    assert_eq!(detail.recommendations[0].title, "Youjo Senki Season 2");
}

#[test]
fn episode_detail_and_server_tokens_are_parsed() {
    let detail = parse_episode_detail(
        include_str!("fixtures/episode.html"),
        "utgs-episode-23-sub-indo",
        "https://otakudesu.blog/episode/utgs-episode-23-sub-indo/",
    )
    .expect("episode detail");

    assert_eq!(detail.title, "Uchi no Otouto-domo ga Sumimasen Episode 23");
    assert_eq!(detail.anime_id, "uchi-otouto-sumimasen-sub-indo");
    assert_eq!(detail.released_at, "7:31 am");
    assert_eq!(
        detail.default_stream_url,
        "https://desustream.net/dstream/odcdn/?id=contoh"
    );

    assert_eq!(
        detail
            .previous_episode
            .as_ref()
            .map(|episode| episode.id.as_str()),
        Some("utgs-episode-22-sub-indo")
    );
    assert!(detail.next_episode.is_none());

    assert_eq!(detail.servers.len(), 1);
    assert_eq!(detail.servers[0].quality, "720p");
    assert_eq!(detail.servers[0].servers.len(), 2);

    let token = decode_server_token(
        detail.servers[0].servers[0]
            .token
            .as_deref()
            .expect("token server"),
    )
    .expect("token valid");
    assert_eq!(token.id, "208587");
    assert_eq!(token.i, "0");
    assert_eq!(token.q, "720p");

    assert_eq!(detail.downloads.len(), 1);
    assert_eq!(detail.downloads[0].size, "150.2 MB");
    assert_eq!(detail.info.genres.len(), 2);
    assert_eq!(detail.info.episode_list.len(), 2);
}

#[test]
fn batch_detail_is_parsed() {
    let detail = parse_batch_detail(include_str!("fixtures/batch.html"), "yntgi-batch-sub-indo")
        .expect("batch detail");

    assert_eq!(detail.title, "Yomi no Tsugai");
    assert_eq!(detail.anime_id, "yomi-tsugai-sub-indo");
    assert_eq!(detail.score, "7.80");
    assert_eq!(detail.total_episodes, "24");
    assert_eq!(detail.genres.len(), 2);
    assert_eq!(detail.downloads.len(), 2);
    assert_eq!(detail.downloads[1].quality, "MKV 720p");
}

#[test]
fn missing_detail_pages_return_not_found() {
    let error = parse_anime_detail(include_str!("fixtures/not-found.html"), "hilang")
        .expect_err("harus not found");

    assert!(matches!(error, AppError::NotFound(_)));
}
