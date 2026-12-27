pub mod connectors;
pub mod fastmail;
pub mod openapi;
pub mod rest;
pub mod web_utils;

use std::collections::BTreeMap;

use serde_json::{Value, json};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, BuiltinError>;

#[derive(Debug, Error)]
pub enum BuiltinError {
    #[error("unknown builtin connector: {0}")]
    UnknownConnector(String),
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("upstream error: {0}")]
    Upstream(String),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("url error: {0}")]
    Url(#[from] url::ParseError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub enum BuiltinAuth {
    None,
    Bearer(String),
    Headers(BTreeMap<String, String>),
}

pub struct BuiltinContext<'a> {
    pub http: &'a reqwest::Client,
    pub auth: BuiltinAuth,
    pub extra_headers: &'a BTreeMap<String, String>,
    pub config: &'a Value,
}

impl BuiltinContext<'_> {
    pub fn config_str(&self, key: &str) -> Option<&str> {
        self.config
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    pub fn auth_token(&self) -> Option<&str> {
        match &self.auth {
            BuiltinAuth::None => None,
            BuiltinAuth::Bearer(t) => Some(t.as_str()),
            BuiltinAuth::Headers(map) => map.values().next().map(|v| {
                v.strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
                    .or_else(|| v.strip_prefix("Bot "))
                    .or_else(|| v.strip_prefix("Basic "))
                    .or_else(|| v.strip_prefix("Token "))
                    .unwrap_or(v)
                    .trim()
            }),
        }
    }
}

pub fn text_result(text: &str, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

pub fn json_result(value: &Value) -> Value {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    text_result(&text, false)
}

pub fn tool_def(
    name: &str,
    description: &str,
    input_schema: &Value,
    read_only: bool,
    destructive: bool,
) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": destructive
        }
    })
}

pub async fn dispatch_builtin_rpc(
    kind: &str,
    ctx: &BuiltinContext<'_>,
    method: &str,
    params: Value,
) -> Result<Value> {
    match method {
        "resources/list" => return Ok(json!({ "resources": [] })),
        "prompts/list" => return Ok(json!({ "prompts": [] })),
        "tools/list" | "tools/call" => {}
        other => {
            return Err(BuiltinError::BadRequest(format!(
                "unsupported builtin method: {other}"
            )));
        }
    }

    match kind {
        "web_fetch" | "rss" | "dns_net" | "time_utils" => {
            web_utils::dispatch(kind, ctx, method, params).await
        }
        "fastmail" => fastmail::dispatch(ctx, method, params).await,
        "openapi" => openapi::dispatch(ctx, method, params).await,
        _ => {
            let spec = connectors::find_rest_connector(kind)
                .ok_or_else(|| BuiltinError::UnknownConnector(kind.to_owned()))?;
            rest::dispatch(&spec, ctx, method, params).await
        }
    }
}

pub fn all_builtin_kinds() -> Vec<&'static str> {
    let mut kinds = vec![
        "web_fetch",
        "rss",
        "dns_net",
        "time_utils",
        "fastmail",
        "openapi",
    ];
    kinds.extend(connectors::all_rest_connector_kinds());
    kinds
}
