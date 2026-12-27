use serde_json::json;

use crate::rest::{AuthPlacement, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "microsoft_outlook",
    "microsoft_calendar",
    "microsoft_onedrive",
    "microsoft_teams",
    "microsoft_todo",
    "microsoft_contacts",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "microsoft_outlook" => Some(outlook()),
        "microsoft_calendar" => Some(calendar()),
        "microsoft_onedrive" => Some(onedrive()),
        "microsoft_teams" => Some(teams()),
        "microsoft_todo" => Some(todo()),
        "microsoft_contacts" => Some(contacts()),
        _ => None,
    }
}

fn outlook() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "microsoft_outlook",
        default_base_url: "https://graph.microsoft.com/v1.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_messages", "List recent Outlook emails.", "/me/messages")
                .query(&["$top", "$search", "$filter", "$select"])
                .schema(obj_schema(
                    json!({
                        "$top": { "type": "integer", "description": "Number of messages (default 20)" },
                        "$search": { "type": "string", "description": "KQL search query" },
                        "$filter": { "type": "string", "description": "OData filter" }
                    }),
                    &[],
                )),
            RestTool::get(
                "get_message",
                "Read a specific Outlook email by message ID.",
                "/me/messages/{message_id}",
            )
            .schema(obj_schema(
                json!({ "message_id": { "type": "string" } }),
                &["message_id"],
            )),
            RestTool::get("list_folders", "List Outlook mail folders.", "/me/mailFolders"),
            RestTool::post(
                "create_draft",
                "Create an Outlook draft message.",
                "/me/messages",
            )
            .schema(obj_schema(
                json!({
                    "subject": { "type": "string" },
                    "body": { "type": "object", "description": "{ contentType: 'Text'|'HTML', content: '...' }" },
                    "toRecipients": { "type": "array", "items": { "type": "object" } }
                }),
                &["subject", "body"],
            )),
            RestTool::post(
                "send_mail",
                "Send an email via Microsoft Outlook.",
                "/me/sendMail",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "message": { "type": "object", "description": "Graph Message object with subject, body, toRecipients" },
                    "saveToSentItems": { "type": "boolean" }
                }),
                &["message"],
            )),
            RestTool::delete(
                "delete_message",
                "Delete an Outlook email message.",
                "/me/messages/{message_id}",
            )
            .schema(obj_schema(
                json!({ "message_id": { "type": "string" } }),
                &["message_id"],
            )),
        ],
    }
}

fn calendar() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "microsoft_calendar",
        default_base_url: "https://graph.microsoft.com/v1.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_calendars",
                "List user's Outlook calendars.",
                "/me/calendars",
            ),
            RestTool::get(
                "list_events",
                "List upcoming events in the primary Outlook calendar.",
                "/me/events",
            )
            .query(&["$top", "$filter", "$orderby"])
            .schema(obj_schema(
                json!({
                    "$top": { "type": "integer" },
                    "$filter": { "type": "string" },
                    "$orderby": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "get_calendar_view",
                "List calendar events occurring within a start and end date-time range.",
                "/me/calendarView",
            )
            .query(&["startDateTime", "endDateTime", "$top"])
            .schema(obj_schema(
                json!({
                    "startDateTime": { "type": "string", "description": "ISO 8601 start" },
                    "endDateTime": { "type": "string", "description": "ISO 8601 end" },
                    "$top": { "type": "integer" }
                }),
                &["startDateTime", "endDateTime"],
            )),
            RestTool::post(
                "create_event",
                "Create a new Outlook calendar event.",
                "/me/events",
            )
            .schema(obj_schema(
                json!({
                    "subject": { "type": "string" },
                    "start": { "type": "object", "description": "{ dateTime, timeZone }" },
                    "end": { "type": "object", "description": "{ dateTime, timeZone }" },
                    "attendees": { "type": "array", "items": { "type": "object" } },
                    "body": { "type": "object" }
                }),
                &["subject", "start", "end"],
            )),
            RestTool::delete(
                "delete_event",
                "Delete an Outlook calendar event.",
                "/me/events/{event_id}",
            )
            .schema(obj_schema(
                json!({ "event_id": { "type": "string" } }),
                &["event_id"],
            )),
        ],
    }
}

fn onedrive() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "microsoft_onedrive",
        default_base_url: "https://graph.microsoft.com/v1.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_root_files",
                "List files and folders in the root of OneDrive.",
                "/me/drive/root/children",
            )
            .query(&["$top"])
            .schema(obj_schema(json!({ "$top": { "type": "integer" } }), &[])),
            RestTool::get(
                "list_folder",
                "List children of a OneDrive folder by item ID.",
                "/me/drive/items/{item_id}/children",
            )
            .schema(obj_schema(
                json!({ "item_id": { "type": "string" } }),
                &["item_id"],
            )),
            RestTool::get(
                "search_files",
                "Search OneDrive files by filename or content.",
                "/me/drive/root/search(q='{query}')",
            )
            .schema(obj_schema(
                json!({ "query": { "type": "string" } }),
                &["query"],
            )),
            RestTool::get(
                "get_item",
                "Get metadata for a OneDrive file or folder.",
                "/me/drive/items/{item_id}",
            )
            .schema(obj_schema(
                json!({ "item_id": { "type": "string" } }),
                &["item_id"],
            )),
            RestTool::get(
                "list_recent_files",
                "List recently accessed OneDrive files.",
                "/me/drive/recent",
            ),
        ],
    }
}

fn teams() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "microsoft_teams",
        default_base_url: "https://graph.microsoft.com/v1.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_teams",
                "List Microsoft Teams the user has joined.",
                "/me/joinedTeams",
            ),
            RestTool::get(
                "list_channels",
                "List channels inside a Microsoft Team.",
                "/teams/{team_id}/channels",
            )
            .schema(obj_schema(
                json!({ "team_id": { "type": "string" } }),
                &["team_id"],
            )),
            RestTool::get(
                "list_channel_messages",
                "Read recent messages in a Microsoft Teams channel.",
                "/teams/{team_id}/channels/{channel_id}/messages",
            )
            .query(&["$top"])
            .schema(obj_schema(
                json!({
                    "team_id": { "type": "string" },
                    "channel_id": { "type": "string" },
                    "$top": { "type": "integer" }
                }),
                &["team_id", "channel_id"],
            )),
            RestTool::post(
                "send_channel_message",
                "Post a message to a Microsoft Teams channel.",
                "/teams/{team_id}/channels/{channel_id}/messages",
            )
            .schema(obj_schema(
                json!({
                    "team_id": { "type": "string" },
                    "channel_id": { "type": "string" },
                    "body": { "type": "object", "description": "{ content: '...' }" }
                }),
                &["team_id", "channel_id", "body"],
            )),
            RestTool::get(
                "list_chats",
                "List recent Microsoft Teams direct and group chats.",
                "/me/chats",
            ),
            RestTool::get(
                "list_chat_messages",
                "Read recent messages in a Teams chat.",
                "/me/chats/{chat_id}/messages",
            )
            .query(&["$top"])
            .schema(obj_schema(
                json!({
                    "chat_id": { "type": "string" },
                    "$top": { "type": "integer" }
                }),
                &["chat_id"],
            )),
            RestTool::post(
                "send_chat_message",
                "Send a message to a Teams chat.",
                "/me/chats/{chat_id}/messages",
            )
            .schema(obj_schema(
                json!({
                    "chat_id": { "type": "string" },
                    "body": { "type": "object", "description": "{ content: '...' }" }
                }),
                &["chat_id", "body"],
            )),
        ],
    }
}

fn todo() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "microsoft_todo",
        default_base_url: "https://graph.microsoft.com/v1.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_task_lists", "List Microsoft To Do task lists.", "/me/todo/lists"),
            RestTool::get(
                "list_tasks",
                "List tasks inside a Microsoft To Do list.",
                "/me/todo/lists/{list_id}/tasks",
            )
            .schema(obj_schema(
                json!({ "list_id": { "type": "string" } }),
                &["list_id"],
            )),
            RestTool::post(
                "create_task",
                "Create a task in a Microsoft To Do list.",
                "/me/todo/lists/{list_id}/tasks",
            )
            .schema(obj_schema(
                json!({
                    "list_id": { "type": "string" },
                    "title": { "type": "string" },
                    "importance": { "type": "string" }
                }),
                &["list_id", "title"],
            )),
            RestTool::patch(
                "update_task",
                "Update or complete a Microsoft To Do task.",
                "/me/todo/lists/{list_id}/tasks/{task_id}",
            )
            .schema(obj_schema(
                json!({
                    "list_id": { "type": "string" },
                    "task_id": { "type": "string" },
                    "title": { "type": "string" },
                    "status": { "type": "string", "description": "notStarted, inProgress, completed" }
                }),
                &["list_id", "task_id"],
            )),
        ],
    }
}

fn contacts() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "microsoft_contacts",
        default_base_url: "https://graph.microsoft.com/v1.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_contacts",
                "List Microsoft 365 contacts.",
                "/me/contacts",
            )
            .query(&["$top", "$search", "$filter"])
            .schema(obj_schema(
                json!({
                    "$top": { "type": "integer" },
                    "$search": { "type": "string" },
                    "$filter": { "type": "string" }
                }),
                &[],
            )),
            RestTool::post(
                "create_contact",
                "Create a Microsoft 365 contact.",
                "/me/contacts",
            )
            .schema(obj_schema(
                json!({
                    "givenName": { "type": "string" },
                    "surname": { "type": "string" },
                    "emailAddresses": { "type": "array", "items": { "type": "object" } }
                }),
                &["givenName"],
            )),
        ],
    }
}
