use serde_json::{Value, json};

use crate::{BuiltinContext, BuiltinError, Result, json_result, text_result, tool_def};

const JMAP_SESSION_URL: &str = "https://api.fastmail.com/jmap/session";

pub async fn dispatch(ctx: &BuiltinContext<'_>, method: &str, params: Value) -> Result<Value> {
    match method {
        "tools/list" => Ok(json!({ "tools": list_tools() })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| BuiltinError::BadRequest("missing tool name".to_owned()))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            call_tool(name, &args, ctx).await
        }
        other => Err(BuiltinError::BadRequest(format!(
            "unsupported method: {other}"
        ))),
    }
}

fn list_tools() -> Vec<Value> {
    vec![
        tool_def(
            "get_session",
            "Inspect Fastmail JMAP session details and primary account ID.",
            &json!({ "type": "object", "properties": {} }),
            true,
            false,
        ),
        tool_def(
            "list_mailboxes",
            "List Fastmail mailboxes (folders) and unread counts.",
            &json!({ "type": "object", "properties": {} }),
            true,
            false,
        ),
        tool_def(
            "search_emails",
            "Search Fastmail emails by text query or mailbox ID.",
            &json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Free-text search query" },
                    "mailbox_id": { "type": "string", "description": "Optional mailbox ID filter" },
                    "limit": { "type": "integer", "description": "Max emails to return (default 20)" }
                }
            }),
            true,
            false,
        ),
        tool_def(
            "get_email",
            "Fetch full email metadata and body preview by JMAP email ID.",
            &json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "JMAP email ID" }
                },
                "required": ["id"]
            }),
            true,
            false,
        ),
    ]
}

async fn call_tool(name: &str, args: &Value, ctx: &BuiltinContext<'_>) -> Result<Value> {
    let token = ctx
        .auth_token()
        .ok_or_else(|| BuiltinError::BadRequest("missing Fastmail API token".to_owned()))?;
    let session_url = ctx.config_str("session_url").unwrap_or(JMAP_SESSION_URL);
    let session_resp = ctx.http.get(session_url).bearer_auth(token).send().await?;
    if !session_resp.status().is_success() {
        let code = session_resp.status().as_u16();
        let body = session_resp.text().await.unwrap_or_default();
        return Ok(text_result(&format!("Fastmail HTTP {code}: {body}"), true));
    }
    let session: Value = session_resp.json().await?;
    if name == "get_session" {
        return Ok(json_result(&session));
    }

    let api_url = session
        .get("apiUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| BuiltinError::Upstream("missing JMAP apiUrl".to_owned()))?;
    let account_id = session
        .get("primaryAccounts")
        .and_then(|p| p.get("urn:ietf:params:jmap:mail"))
        .and_then(Value::as_str)
        .ok_or_else(|| BuiltinError::Upstream("missing primary mail account".to_owned()))?;

    let jmap_body = match name {
        "list_mailboxes" => json!({
            "using": ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:mail"],
            "methodCalls": [
                ["Mailbox/get", { "accountId": account_id }, "m0"]
            ]
        }),
        "search_emails" => {
            let mut filter = serde_json::Map::new();
            if let Some(q) = args
                .get("query")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                filter.insert("text".to_owned(), Value::String(q.to_owned()));
            }
            if let Some(mb) = args
                .get("mailbox_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                filter.insert("inMailbox".to_owned(), Value::String(mb.to_owned()));
            }
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .min(50);
            json!({
                "using": ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:mail"],
                "methodCalls": [
                    ["Email/query", {
                        "accountId": account_id,
                        "filter": Value::Object(filter),
                        "sort": [{ "property": "receivedAt", "isAscending": false }],
                        "limit": limit
                    }, "q0"],
                    ["Email/get", {
                        "accountId": account_id,
                        "#ids": { "resultOf": "q0", "name": "Email/query", "path": "/ids" },
                        "properties": ["id", "threadId", "from", "to", "subject", "receivedAt", "preview"]
                    }, "g0"]
                ]
            })
        }
        "get_email" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| BuiltinError::BadRequest("missing email id".to_owned()))?;
            json!({
                "using": ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:mail"],
                "methodCalls": [
                    ["Email/get", {
                        "accountId": account_id,
                        "ids": [id],
                        "fetchTextBodyValues": true,
                        "properties": ["id", "threadId", "from", "to", "cc", "subject", "receivedAt", "preview", "textBody", "bodyValues"]
                    }, "g0"]
                ]
            })
        }
        other => return Err(BuiltinError::UnknownTool(other.to_owned())),
    };

    let resp = ctx
        .http
        .post(api_url)
        .bearer_auth(token)
        .json(&jmap_body)
        .send()
        .await?;
    let status = resp.status();
    let val: Value = resp.json().await?;
    if !status.is_success() {
        return Ok(text_result(
            &format!("Fastmail JMAP HTTP {}: {val}", status.as_u16()),
            true,
        ));
    }
    Ok(json_result(&val))
}
