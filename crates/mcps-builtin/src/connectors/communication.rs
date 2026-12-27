use serde_json::json;

use crate::rest::{AuthPlacement, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "discord",
    "telegram",
    "whatsapp_cloud",
    "sendgrid",
    "twilio",
    "brevo",
    "mattermost",
    "zulip",
    "matrix",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "discord" => Some(discord()),
        "telegram" => Some(telegram()),
        "whatsapp_cloud" => Some(whatsapp_cloud()),
        "sendgrid" => Some(sendgrid()),
        "twilio" => Some(twilio()),
        "brevo" => Some(brevo()),
        "mattermost" => Some(mattermost()),
        "zulip" => Some(zulip()),
        "matrix" => Some(matrix()),
        _ => None,
    }
}

fn discord() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "discord",
        default_base_url: "https://discord.com/api/v10",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_guilds",
                "List Discord servers (guilds) accessible to the token.",
                "/users/@me/guilds",
            ),
            RestTool::get(
                "list_channels",
                "List channels in a Discord guild.",
                "/guilds/{guild_id}/channels",
            )
            .schema(obj_schema(
                json!({ "guild_id": { "type": "string" } }),
                &["guild_id"],
            )),
            RestTool::get(
                "get_messages",
                "Fetch recent messages from a Discord channel.",
                "/channels/{channel_id}/messages",
            )
            .query(&["limit", "before", "after"])
            .schema(obj_schema(
                json!({
                    "channel_id": { "type": "string" },
                    "limit": { "type": "integer" },
                    "before": { "type": "string" },
                    "after": { "type": "string" }
                }),
                &["channel_id"],
            )),
            RestTool::post(
                "send_message",
                "Send a message to a Discord channel.",
                "/channels/{channel_id}/messages",
            )
            .schema(obj_schema(
                json!({
                    "channel_id": { "type": "string" },
                    "content": { "type": "string" }
                }),
                &["channel_id", "content"],
            )),
            RestTool::delete(
                "delete_message",
                "Delete a message from a Discord channel.",
                "/channels/{channel_id}/messages/{message_id}",
            )
            .schema(obj_schema(
                json!({
                    "channel_id": { "type": "string" },
                    "message_id": { "type": "string" }
                }),
                &["channel_id", "message_id"],
            )),
        ],
    }
}

fn telegram() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "telegram",
        default_base_url: "https://api.telegram.org",
        config_url_key: None,
        auth_placement: AuthPlacement::TelegramBotPath,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_me",
                "Inspect the authenticated Telegram bot profile.",
                "/getMe",
            ),
            RestTool::get(
                "get_updates",
                "Poll recent incoming updates for the Telegram bot.",
                "/getUpdates",
            )
            .query(&["offset", "limit"])
            .schema(obj_schema(
                json!({
                    "offset": { "type": "integer" },
                    "limit": { "type": "integer" }
                }),
                &[],
            )),
            RestTool::post(
                "send_message",
                "Send a text message to a Telegram chat.",
                "/sendMessage",
            )
            .schema(obj_schema(
                json!({
                    "chat_id": { "type": "string" },
                    "text": { "type": "string" },
                    "parse_mode": { "type": "string", "description": "Optional MarkdownV2 or HTML" }
                }),
                &["chat_id", "text"],
            )),
            RestTool::post(
                "get_chat",
                "Get metadata for a Telegram chat or channel.",
                "/getChat",
            )
            .read_only()
            .schema(obj_schema(
                json!({ "chat_id": { "type": "string" } }),
                &["chat_id"],
            )),
            RestTool::post(
                "delete_message",
                "Delete a message from a Telegram chat.",
                "/deleteMessage",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "chat_id": { "type": "string" },
                    "message_id": { "type": "integer" }
                }),
                &["chat_id", "message_id"],
            )),
        ],
    }
}

fn whatsapp_cloud() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "whatsapp_cloud",
        default_base_url: "https://graph.facebook.com/v21.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::post(
                "send_message",
                "Send a WhatsApp Cloud API message from a registered phone number ID.",
                "/{phone_number_id}/messages",
            )
            .schema(obj_schema(
                json!({
                    "phone_number_id": { "type": "string" },
                    "messaging_product": { "type": "string", "default": "whatsapp" },
                    "to": { "type": "string" },
                    "type": { "type": "string", "default": "text" },
                    "text": { "type": "object", "description": "{ body: '...' }" }
                }),
                &["phone_number_id", "messaging_product", "to", "type"],
            )),
        ],
    }
}

fn sendgrid() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "sendgrid",
        default_base_url: "https://api.sendgrid.com/v3",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::post(
                "send_email",
                "Send a transactional email via SendGrid.",
                "/mail/send",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "personalizations": { "type": "array", "items": { "type": "object" } },
                    "from": { "type": "object" },
                    "subject": { "type": "string" },
                    "content": { "type": "array", "items": { "type": "object" } }
                }),
                &["personalizations", "from", "subject", "content"],
            )),
            RestTool::get(
                "get_global_stats",
                "Retrieve SendGrid email delivery statistics.",
                "/stats",
            )
            .query(&["start_date", "end_date", "aggregated_by"])
            .schema(obj_schema(
                json!({
                    "start_date": { "type": "string", "description": "YYYY-MM-DD" },
                    "end_date": { "type": "string" },
                    "aggregated_by": { "type": "string" }
                }),
                &["start_date"],
            )),
            RestTool::get(
                "list_templates",
                "List SendGrid dynamic email templates.",
                "/templates",
            )
            .query(&["generations", "page_size"])
            .schema(obj_schema(
                json!({
                    "generations": { "type": "string", "default": "dynamic" },
                    "page_size": { "type": "integer" }
                }),
                &[],
            )),
        ],
    }
}

fn twilio() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "twilio",
        default_base_url: "https://api.twilio.com/2010-04-01",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_messages",
                "List recent Twilio SMS/MMS messages.",
                "/Accounts/{account_sid}/Messages.json",
            )
            .query(&["PageSize", "To", "From"])
            .schema(obj_schema(
                json!({
                    "account_sid": { "type": "string" },
                    "PageSize": { "type": "integer" },
                    "To": { "type": "string" },
                    "From": { "type": "string" }
                }),
                &["account_sid"],
            )),
            RestTool::get(
                "list_calls",
                "List recent Twilio voice calls.",
                "/Accounts/{account_sid}/Calls.json",
            )
            .query(&["PageSize", "Status"])
            .schema(obj_schema(
                json!({
                    "account_sid": { "type": "string" },
                    "PageSize": { "type": "integer" },
                    "Status": { "type": "string" }
                }),
                &["account_sid"],
            )),
        ],
    }
}

fn brevo() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "brevo",
        default_base_url: "https://api.brevo.com/v3",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_account",
                "Inspect Brevo account info and plan credits.",
                "/account",
            ),
            RestTool::get("list_contacts", "List contacts in Brevo.", "/contacts")
                .query(&["limit", "offset"])
                .schema(obj_schema(
                    json!({
                        "limit": { "type": "integer" },
                        "offset": { "type": "integer" }
                    }),
                    &[],
                )),
            RestTool::post(
                "send_transactional_email",
                "Send a transactional email via Brevo.",
                "/smtp/email",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "sender": { "type": "object" },
                    "to": { "type": "array", "items": { "type": "object" } },
                    "subject": { "type": "string" },
                    "htmlContent": { "type": "string" },
                    "textContent": { "type": "string" }
                }),
                &["sender", "to", "subject"],
            )),
        ],
    }
}

fn mattermost() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "mattermost",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_teams",
                "List Mattermost teams for the current user.",
                "/api/v4/users/me/teams",
            ),
            RestTool::get(
                "list_channels",
                "List channels in a Mattermost team.",
                "/api/v4/users/me/teams/{team_id}/channels",
            )
            .schema(obj_schema(
                json!({ "team_id": { "type": "string" } }),
                &["team_id"],
            )),
            RestTool::get(
                "get_channel_posts",
                "Fetch recent posts from a Mattermost channel.",
                "/api/v4/channels/{channel_id}/posts",
            )
            .query(&["per_page"])
            .schema(obj_schema(
                json!({
                    "channel_id": { "type": "string" },
                    "per_page": { "type": "integer" }
                }),
                &["channel_id"],
            )),
            RestTool::post(
                "create_post",
                "Post a message to a Mattermost channel.",
                "/api/v4/posts",
            )
            .schema(obj_schema(
                json!({
                    "channel_id": { "type": "string" },
                    "message": { "type": "string" }
                }),
                &["channel_id", "message"],
            )),
        ],
    }
}

fn zulip() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "zulip",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_streams",
                "List Zulip streams (channels).",
                "/api/v1/streams",
            ),
            RestTool::get("get_messages", "Fetch Zulip messages.", "/api/v1/messages")
                .query(&["anchor", "num_before", "num_after"])
                .schema(obj_schema(
                    json!({
                        "anchor": { "type": "string", "default": "newest" },
                        "num_before": { "type": "integer", "default": 20 },
                        "num_after": { "type": "integer", "default": 0 }
                    }),
                    &[],
                )),
        ],
    }
}

fn matrix() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "matrix",
        default_base_url: "https://matrix-client.matrix.org",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_joined_rooms",
                "List Matrix rooms the user has joined.",
                "/_matrix/client/v3/joined_rooms",
            ),
            RestTool::get(
                "get_room_messages",
                "Read recent messages from a Matrix room.",
                "/_matrix/client/v3/rooms/{room_id}/messages",
            )
            .query(&["dir", "limit"])
            .schema(obj_schema(
                json!({
                    "room_id": { "type": "string" },
                    "dir": { "type": "string", "default": "b" },
                    "limit": { "type": "integer", "default": 25 }
                }),
                &["room_id"],
            )),
            RestTool::post(
                "send_room_message",
                "Send a text message to a Matrix room.",
                "/_matrix/client/v3/rooms/{room_id}/send/m.room.message",
            )
            .schema(obj_schema(
                json!({
                    "room_id": { "type": "string" },
                    "msgtype": { "type": "string", "default": "m.text" },
                    "body": { "type": "string" }
                }),
                &["room_id", "msgtype", "body"],
            )),
        ],
    }
}
