use serde_json::json;

use crate::rest::{AuthPlacement, BodyMode, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "spotify",
    "tmdb",
    "steam",
    "strava",
    "coingecko",
    "alpha_vantage",
    "sec_edgar",
    "open_meteo",
    "hackernews",
    "wikipedia",
    "reddit",
    "arxiv",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "spotify" => Some(spotify()),
        "tmdb" => Some(tmdb()),
        "steam" => Some(steam()),
        "strava" => Some(strava()),
        "coingecko" => Some(coingecko()),
        "alpha_vantage" => Some(alpha_vantage()),
        "sec_edgar" => Some(sec_edgar()),
        "open_meteo" => Some(open_meteo()),
        "hackernews" => Some(hackernews()),
        "wikipedia" => Some(wikipedia()),
        "reddit" => Some(reddit()),
        "arxiv" => Some(arxiv()),
        _ => None,
    }
}

fn spotify() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "spotify",
        default_base_url: "https://api.spotify.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "search",
                "Search Spotify tracks, albums, artists, and playlists.",
                "/search",
            )
            .query(&["q", "type", "limit"])
            .schema(obj_schema(
                json!({
                    "q": { "type": "string" },
                    "type": { "type": "string", "default": "track" },
                    "limit": { "type": "integer" }
                }),
                &["q", "type"],
            )),
            RestTool::get(
                "get_currently_playing",
                "Check the user's currently playing Spotify track.",
                "/me/player/currently-playing",
            ),
            RestTool::get(
                "list_playlists",
                "List the user's Spotify playlists.",
                "/me/playlists",
            )
            .query(&["limit"])
            .schema(obj_schema(json!({ "limit": { "type": "integer" } }), &[])),
            RestTool::put(
                "pause_playback",
                "Pause active Spotify playback.",
                "/me/player/pause",
            )
            .body(BodyMode::None),
            RestTool::post(
                "next_track",
                "Skip to the next track in Spotify.",
                "/me/player/next",
            )
            .body(BodyMode::None),
        ],
    }
}

fn tmdb() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "tmdb",
        default_base_url: "https://api.themoviedb.org/3",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("search_movies", "Search movies on TMDB.", "/search/movie")
                .query(&["query", "language", "year"])
                .schema(obj_schema(
                    json!({
                        "query": { "type": "string" },
                        "language": { "type": "string" },
                        "year": { "type": "integer" }
                    }),
                    &["query"],
                )),
            RestTool::get("search_tv", "Search TV shows on TMDB.", "/search/tv")
                .query(&["query", "language"])
                .schema(obj_schema(
                    json!({
                        "query": { "type": "string" },
                        "language": { "type": "string" }
                    }),
                    &["query"],
                )),
            RestTool::get(
                "get_movie",
                "Get full details for a TMDB movie ID.",
                "/movie/{movie_id}",
            )
            .schema(obj_schema(
                json!({ "movie_id": { "type": "integer" } }),
                &["movie_id"],
            )),
            RestTool::get(
                "trending",
                "List trending movies and TV shows this week.",
                "/trending/all/week",
            ),
        ],
    }
}

fn steam() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "steam",
        default_base_url: "https://api.steampowered.com",
        config_url_key: None,
        auth_placement: AuthPlacement::QueryParam("key"),
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_owned_games",
                "List Steam games owned by a SteamID64.",
                "/IPlayerService/GetOwnedGames/v1/",
            )
            .query(&["steamid", "include_appinfo", "include_played_free_games"])
            .schema(obj_schema(
                json!({
                    "steamid": { "type": "string" },
                    "include_appinfo": { "type": "boolean", "default": true }
                }),
                &["steamid"],
            )),
            RestTool::get(
                "get_recently_played",
                "List recently played Steam games.",
                "/IPlayerService/GetRecentlyPlayedGames/v1/",
            )
            .query(&["steamid", "count"])
            .schema(obj_schema(
                json!({
                    "steamid": { "type": "string" },
                    "count": { "type": "integer" }
                }),
                &["steamid"],
            )),
        ],
    }
}

fn strava() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "strava",
        default_base_url: "https://www.strava.com/api/v3",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_athlete",
                "Get the authenticated Strava athlete profile.",
                "/athlete",
            ),
            RestTool::get(
                "list_activities",
                "List recent Strava workouts and activities.",
                "/athlete/activities",
            )
            .query(&["per_page", "page"])
            .schema(obj_schema(
                json!({
                    "per_page": { "type": "integer" },
                    "page": { "type": "integer" }
                }),
                &[],
            )),
            RestTool::get(
                "get_activity",
                "Get detailed metrics for a Strava activity.",
                "/activities/{activity_id}",
            )
            .schema(obj_schema(
                json!({ "activity_id": { "type": "integer" } }),
                &["activity_id"],
            )),
        ],
    }
}

fn coingecko() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "coingecko",
        default_base_url: "https://api.coingecko.com/api/v3",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("simple_price", "Get current crypto prices in fiat currencies.", "/simple/price")
                .query(&["ids", "vs_currencies", "include_24hr_change"])
                .schema(obj_schema(
                    json!({
                        "ids": { "type": "string", "description": "Comma-separated coin IDs e.g. bitcoin,ethereum" },
                        "vs_currencies": { "type": "string", "default": "usd" },
                        "include_24hr_change": { "type": "boolean" }
                    }),
                    &["ids", "vs_currencies"],
                )),
            RestTool::get("search_coins", "Search cryptocurrencies and exchanges on CoinGecko.", "/search")
                .query(&["query"])
                .schema(obj_schema(json!({ "query": { "type": "string" } }), &["query"])),
            RestTool::get("trending", "List trending coins on CoinGecko.", "/search/trending"),
        ],
    }
}

fn alpha_vantage() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "alpha_vantage",
        default_base_url: "https://www.alphavantage.co",
        config_url_key: None,
        auth_placement: AuthPlacement::QueryParam("apikey"),
        default_headers: &[],
        tools: vec![
            RestTool::get("query_market_data", "Query Alpha Vantage stock, FX, or indicator endpoints.", "/query")
                .query(&["function", "symbol", "interval", "outputsize"])
                .schema(obj_schema(
                    json!({
                        "function": { "type": "string", "description": "e.g. GLOBAL_QUOTE, TIME_SERIES_DAILY, OVERVIEW" },
                        "symbol": { "type": "string", "description": "Ticker e.g. AAPL, NVDA" },
                        "interval": { "type": "string" },
                        "outputsize": { "type": "string" }
                    }),
                    &["function", "symbol"],
                )),
        ],
    }
}

fn sec_edgar() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "sec_edgar",
        default_base_url: "https://data.sec.gov",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[("User-Agent", "mcps/0.1 (+https://github.com/minocorp/mcps)")],
        tools: vec![
            RestTool::get(
                "get_company_submissions",
                "Fetch recent SEC EDGAR filings (10-K, 10-Q, 8-K) for a 10-digit zero-padded CIK.",
                "/submissions/CIK{cik}.json",
            )
            .schema(obj_schema(
                json!({ "cik": { "type": "string", "description": "10-digit zero-padded CIK e.g. 0000320193" } }),
                &["cik"],
            )),
            RestTool::get(
                "get_company_facts",
                "Fetch XBRL financial facts for a company by 10-digit CIK.",
                "/api/xbrl/companyfacts/CIK{cik}.json",
            )
            .schema(obj_schema(
                json!({ "cik": { "type": "string" } }),
                &["cik"],
            )),
        ],
    }
}

fn open_meteo() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "open_meteo",
        default_base_url: "https://api.open-meteo.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_forecast",
                "Get current weather and multi-day forecast for latitude/longitude (free, no key).",
                "/forecast",
            )
            .query(&["latitude", "longitude", "current_weather", "daily", "timezone"])
            .schema(obj_schema(
                json!({
                    "latitude": { "type": "number" },
                    "longitude": { "type": "number" },
                    "current_weather": { "type": "boolean", "default": true },
                    "daily": { "type": "string", "description": "e.g. temperature_2m_max,temperature_2m_min,precipitation_sum" },
                    "timezone": { "type": "string", "default": "auto" }
                }),
                &["latitude", "longitude"],
            )),
            RestTool::get(
                "geocode_city",
                "Look up latitude and longitude for a city name.",
                "https://geocoding-api.open-meteo.com/v1/search",
            )
            .query(&["name", "count", "language"])
            .schema(obj_schema(
                json!({
                    "name": { "type": "string" },
                    "count": { "type": "integer", "default": 5 },
                    "language": { "type": "string" }
                }),
                &["name"],
            )),
        ],
    }
}

fn hackernews() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "hackernews",
        default_base_url: "https://hn.algolia.com/api/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "search_stories",
                "Search Hacker News stories and comments.",
                "/search",
            )
            .query(&["query", "tags", "hitsPerPage"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "tags": { "type": "string", "description": "e.g. story, comment, front_page" },
                    "hitsPerPage": { "type": "integer", "default": 20 }
                }),
                &[],
            )),
            RestTool::get(
                "search_by_date",
                "Search newest Hacker News posts sorted by recency.",
                "/search_by_date",
            )
            .query(&["query", "tags", "hitsPerPage"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "tags": { "type": "string" },
                    "hitsPerPage": { "type": "integer", "default": 20 }
                }),
                &[],
            )),
            RestTool::get(
                "get_item",
                "Fetch a Hacker News story and full nested comment tree.",
                "/items/{item_id}",
            )
            .schema(obj_schema(
                json!({ "item_id": { "type": "integer" } }),
                &["item_id"],
            )),
        ],
    }
}

fn wikipedia() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "wikipedia",
        default_base_url: "https://en.wikipedia.org/api/rest_v1",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_summary",
                "Get a clean Wikipedia summary for an article title.",
                "/page/summary/{title}",
            )
            .schema(obj_schema(
                json!({ "title": { "type": "string" } }),
                &["title"],
            )),
            RestTool::get(
                "search_articles",
                "Search Wikipedia articles by query.",
                "https://en.wikipedia.org/w/rest.php/v1/search/page",
            )
            .query(&["q", "limit"])
            .schema(obj_schema(
                json!({
                    "q": { "type": "string" },
                    "limit": { "type": "integer", "default": 10 }
                }),
                &["q"],
            )),
        ],
    }
}

fn reddit() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "reddit",
        default_base_url: "https://www.reddit.com",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[("User-Agent", "mcps-reddit/0.1")],
        tools: vec![
            RestTool::get("list_subreddit", "Fetch hot/new/top posts from a subreddit.", "/r/{subreddit}/{sort}.json")
                .query(&["limit", "t"])
                .schema(obj_schema(
                    json!({
                        "subreddit": { "type": "string" },
                        "sort": { "type": "string", "default": "hot", "description": "hot, new, top, rising" },
                        "limit": { "type": "integer", "default": 20 },
                        "t": { "type": "string", "description": "Time filter for top: hour, day, week, month, year, all" }
                    }),
                    &["subreddit", "sort"],
                )),
            RestTool::get("search_reddit", "Search Reddit posts across all or one subreddit.", "/search.json")
                .query(&["q", "sort", "limit"])
                .schema(obj_schema(
                    json!({
                        "q": { "type": "string" },
                        "sort": { "type": "string" },
                        "limit": { "type": "integer", "default": 20 }
                    }),
                    &["q"],
                )),
        ],
    }
}

fn arxiv() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "arxiv",
        default_base_url: "https://export.arxiv.org/api",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![RestTool::get(
            "search_papers",
            "Search academic papers on arXiv (returns Atom XML metadata and abstracts).",
            "/query",
        )
        .query(&["search_query", "id_list", "start", "max_results", "sortBy"])
        .schema(obj_schema(
            json!({
                "search_query": { "type": "string", "description": "e.g. all:transformer OR ti:mcp" },
                "id_list": { "type": "string" },
                "start": { "type": "integer" },
                "max_results": { "type": "integer", "default": 10 },
                "sortBy": { "type": "string" }
            }),
            &[],
        ))],
    }
}
