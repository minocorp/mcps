use serde_json::json;

use crate::rest::{AuthPlacement, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "youtube",
    "google_forms",
    "google_translate",
    "google_photos",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "youtube" => Some(youtube()),
        "google_forms" => Some(google_forms()),
        "google_translate" => Some(google_translate()),
        "google_photos" => Some(google_photos()),
        _ => None,
    }
}

fn youtube() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "youtube",
        default_base_url: "https://www.googleapis.com/youtube/v3",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "search_videos",
                "Search YouTube videos, channels, and playlists.",
                "/search",
            )
            .query(&["part", "q", "type", "maxResults", "order"])
            .schema(obj_schema(
                json!({
                    "part": { "type": "string", "default": "snippet" },
                    "q": { "type": "string" },
                    "type": { "type": "string", "description": "video, channel, or playlist" },
                    "maxResults": { "type": "integer" },
                    "order": { "type": "string" }
                }),
                &["part", "q"],
            )),
            RestTool::get(
                "get_video",
                "Get metadata, statistics, and duration for a YouTube video.",
                "/videos",
            )
            .query(&["part", "id"])
            .schema(obj_schema(
                json!({
                    "part": { "type": "string", "default": "snippet,statistics,contentDetails" },
                    "id": { "type": "string", "description": "Comma-separated video IDs" }
                }),
                &["part", "id"],
            )),
            RestTool::get(
                "get_channel",
                "Get details and statistics for a YouTube channel.",
                "/channels",
            )
            .query(&["part", "id", "forHandle", "mine"])
            .schema(obj_schema(
                json!({
                    "part": { "type": "string", "default": "snippet,statistics" },
                    "id": { "type": "string" },
                    "forHandle": { "type": "string" },
                    "mine": { "type": "boolean" }
                }),
                &["part"],
            )),
            RestTool::get(
                "list_comments",
                "Read top-level comment threads on a YouTube video.",
                "/commentThreads",
            )
            .query(&["part", "videoId", "maxResults", "order"])
            .schema(obj_schema(
                json!({
                    "part": { "type": "string", "default": "snippet" },
                    "videoId": { "type": "string" },
                    "maxResults": { "type": "integer" },
                    "order": { "type": "string" }
                }),
                &["part", "videoId"],
            )),
            RestTool::get(
                "list_playlists",
                "List YouTube playlists for a channel or signed-in user.",
                "/playlists",
            )
            .query(&["part", "channelId", "mine", "maxResults"])
            .schema(obj_schema(
                json!({
                    "part": { "type": "string", "default": "snippet,contentDetails" },
                    "channelId": { "type": "string" },
                    "mine": { "type": "boolean" },
                    "maxResults": { "type": "integer" }
                }),
                &["part"],
            )),
        ],
    }
}

fn google_forms() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "google_forms",
        default_base_url: "https://forms.googleapis.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_form",
                "Fetch a Google Form structure, title, and questions.",
                "/forms/{form_id}",
            )
            .schema(obj_schema(
                json!({ "form_id": { "type": "string" } }),
                &["form_id"],
            )),
            RestTool::post("create_form", "Create a new Google Form.", "/forms").schema(obj_schema(
                json!({
                    "info": { "type": "object", "description": "{ title: '...', documentTitle: '...' }" }
                }),
                &["info"],
            )),
            RestTool::get(
                "list_responses",
                "List submitted responses for a Google Form.",
                "/forms/{form_id}/responses",
            )
            .query(&["pageSize", "filter"])
            .schema(obj_schema(
                json!({
                    "form_id": { "type": "string" },
                    "pageSize": { "type": "integer" },
                    "filter": { "type": "string" }
                }),
                &["form_id"],
            )),
            RestTool::post(
                "batch_update_form",
                "Apply batchUpdate mutations to a Google Form.",
                "/forms/{form_id}:batchUpdate",
            )
            .schema(obj_schema(
                json!({
                    "form_id": { "type": "string" },
                    "requests": { "type": "array", "items": { "type": "object" } }
                }),
                &["form_id", "requests"],
            )),
        ],
    }
}

fn google_translate() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "google_translate",
        default_base_url: "https://translation.googleapis.com/language/translate/v2",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::post("translate_text", "Translate text using Google Cloud Translation.", "")
                .read_only()
                .schema(obj_schema(
                    json!({
                        "q": { "type": "string", "description": "Text to translate" },
                        "target": { "type": "string", "description": "Target ISO 639-1 code e.g. en, ko, ja" },
                        "source": { "type": "string" }
                    }),
                    &["q", "target"],
                )),
            RestTool::post("detect_language", "Detect the language of text.", "/detect")
                .read_only()
                .schema(obj_schema(
                    json!({ "q": { "type": "string" } }),
                    &["q"],
                )),
            RestTool::get("list_languages", "List supported Google Translate languages.", "/languages")
                .query(&["target"])
                .schema(obj_schema(json!({ "target": { "type": "string" } }), &[])),
        ],
    }
}

fn google_photos() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "google_photos",
        default_base_url: "https://photoslibrary.googleapis.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_albums", "List Google Photos albums.", "/albums")
                .query(&["pageSize"])
                .schema(obj_schema(
                    json!({ "pageSize": { "type": "integer" } }),
                    &[],
                )),
            RestTool::get(
                "list_media_items",
                "List recent media items in Google Photos.",
                "/mediaItems",
            )
            .query(&["pageSize"])
            .schema(obj_schema(
                json!({ "pageSize": { "type": "integer" } }),
                &[],
            )),
            RestTool::post(
                "search_media_items",
                "Search Google Photos media items by album or filter.",
                "/mediaItems:search",
            )
            .read_only()
            .schema(obj_schema(
                json!({
                    "albumId": { "type": "string" },
                    "pageSize": { "type": "integer" },
                    "filters": { "type": "object" }
                }),
                &[],
            )),
        ],
    }
}
