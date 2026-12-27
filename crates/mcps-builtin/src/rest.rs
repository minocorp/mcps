use std::collections::BTreeSet;

use base64::{Engine, engine::general_purpose::STANDARD};
use http::{HeaderName, HeaderValue, Method};
use serde_json::{Map, Value, json};
use url::Url;

use crate::{
    BuiltinAuth, BuiltinContext, BuiltinError, Result, json_result, text_result, tool_def,
};

const MAX_RESPONSE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthPlacement {
    Header,
    QueryParam(&'static str),
    BasicUserColonEmpty,
    TelegramBotPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyMode {
    None,
    RemainingFields,
    RawField(&'static str),
}

#[derive(Debug, Clone)]
pub struct RestTool {
    pub name: &'static str,
    pub description: &'static str,
    pub method: Method,
    pub path: &'static str,
    pub query_params: &'static [&'static str],
    pub body_mode: BodyMode,
    pub input_schema: Value,
    pub read_only: bool,
    pub destructive: bool,
}

#[derive(Debug, Clone)]
pub struct RestConnectorSpec {
    pub kind: &'static str,
    pub default_base_url: &'static str,
    pub config_url_key: Option<&'static str>,
    pub auth_placement: AuthPlacement,
    pub default_headers: &'static [(&'static str, &'static str)],
    pub tools: Vec<RestTool>,
}

impl RestTool {
    pub fn get(name: &'static str, description: &'static str, path: &'static str) -> Self {
        Self {
            name,
            description,
            method: Method::GET,
            path,
            query_params: &[],
            body_mode: BodyMode::None,
            input_schema: empty_schema(),
            read_only: true,
            destructive: false,
        }
    }

    pub fn post(name: &'static str, description: &'static str, path: &'static str) -> Self {
        Self {
            name,
            description,
            method: Method::POST,
            path,
            query_params: &[],
            body_mode: BodyMode::RemainingFields,
            input_schema: empty_schema(),
            read_only: false,
            destructive: false,
        }
    }

    pub fn put(name: &'static str, description: &'static str, path: &'static str) -> Self {
        Self {
            name,
            description,
            method: Method::PUT,
            path,
            query_params: &[],
            body_mode: BodyMode::RemainingFields,
            input_schema: empty_schema(),
            read_only: false,
            destructive: false,
        }
    }

    pub fn patch(name: &'static str, description: &'static str, path: &'static str) -> Self {
        Self {
            name,
            description,
            method: Method::PATCH,
            path,
            query_params: &[],
            body_mode: BodyMode::RemainingFields,
            input_schema: empty_schema(),
            read_only: false,
            destructive: false,
        }
    }

    pub fn delete(name: &'static str, description: &'static str, path: &'static str) -> Self {
        Self {
            name,
            description,
            method: Method::DELETE,
            path,
            query_params: &[],
            body_mode: BodyMode::None,
            input_schema: empty_schema(),
            read_only: false,
            destructive: true,
        }
    }

    #[must_use]
    pub fn query(mut self, params: &'static [&'static str]) -> Self {
        self.query_params = params;
        self
    }

    #[must_use]
    pub fn schema(mut self, schema: Value) -> Self {
        self.input_schema = schema;
        self
    }

    #[must_use]
    pub fn body(mut self, mode: BodyMode) -> Self {
        self.body_mode = mode;
        self
    }

    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self.read_only = false;
        self
    }

    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self.destructive = false;
        self
    }
}

pub fn empty_schema() -> Value {
    json!({
        "type": "object",
        "properties": {}
    })
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "ergonomic inline json!() builder across connectors"
)]
pub fn obj_schema(props: Value, required: &[&str]) -> Value {
    if required.is_empty() {
        json!({
            "type": "object",
            "properties": props
        })
    } else {
        json!({
            "type": "object",
            "properties": props,
            "required": required
        })
    }
}

pub async fn dispatch(
    spec: &RestConnectorSpec,
    ctx: &BuiltinContext<'_>,
    method: &str,
    params: Value,
) -> Result<Value> {
    match method {
        "tools/list" => {
            let tools: Vec<Value> = spec
                .tools
                .iter()
                .map(|t| {
                    tool_def(
                        t.name,
                        t.description,
                        &t.input_schema,
                        t.read_only,
                        t.destructive,
                    )
                })
                .collect();
            Ok(json!({ "tools": tools }))
        }
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| BuiltinError::BadRequest("missing tool name".to_owned()))?;
            let tool = spec
                .tools
                .iter()
                .find(|t| t.name == name)
                .ok_or_else(|| BuiltinError::UnknownTool(name.to_owned()))?;
            let args = params
                .get("arguments")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            execute_rest_tool(spec, tool, ctx, &args).await
        }
        other => Err(BuiltinError::BadRequest(format!(
            "unsupported method: {other}"
        ))),
    }
}

async fn execute_rest_tool(
    spec: &RestConnectorSpec,
    tool: &RestTool,
    ctx: &BuiltinContext<'_>,
    args: &Map<String, Value>,
) -> Result<Value> {
    let base_raw = spec
        .config_url_key
        .and_then(|k| ctx.config_str(k))
        .unwrap_or(spec.default_base_url)
        .trim_end_matches('/');

    if base_raw.is_empty() {
        let key = spec.config_url_key.unwrap_or("base_url");
        return Err(BuiltinError::BadRequest(format!(
            "connector '{}' requires '{}' in builtin_config",
            spec.kind, key
        )));
    }

    let base_with_token = match spec.auth_placement {
        AuthPlacement::TelegramBotPath => {
            let token = ctx.auth_token().ok_or_else(|| {
                BuiltinError::BadRequest("missing Telegram bot token credential".to_owned())
            })?;
            format!("{base_raw}/bot{token}")
        }
        AuthPlacement::Header
        | AuthPlacement::QueryParam(_)
        | AuthPlacement::BasicUserColonEmpty => base_raw.to_owned(),
    };

    let (rendered_path, used_path_keys) = interpolate_path(tool.path, args, ctx.config)?;
    let full_url_str =
        if rendered_path.starts_with("https://") || rendered_path.starts_with("http://") {
            rendered_path
        } else if rendered_path.starts_with('/') {
            format!("{base_with_token}{rendered_path}")
        } else {
            format!("{base_with_token}/{rendered_path}")
        };

    let mut url = Url::parse(&full_url_str)?;
    {
        let mut pairs = url.query_pairs_mut();
        for key in tool.query_params {
            if let Some(val) = args.get(*key).or_else(|| ctx.config.get(*key))
                && let Some(rendered) = value_to_param_string(val)
            {
                pairs.append_pair(key, &rendered);
            }
        }
        if let AuthPlacement::QueryParam(param_name) = spec.auth_placement
            && let Some(token) = ctx.auth_token()
        {
            pairs.append_pair(param_name, token);
        }
    }

    let mut req = ctx.http.request(tool.method.clone(), url);
    req = req.header(http::header::ACCEPT, "application/json");
    req = req.header(http::header::USER_AGENT, "mcps-builtin/0.1");

    for (k, v) in spec.default_headers {
        req = req.header(*k, *v);
    }

    match spec.auth_placement {
        AuthPlacement::Header => match &ctx.auth {
            BuiltinAuth::None => {}
            BuiltinAuth::Bearer(tok) => {
                req = req.bearer_auth(tok);
            }
            BuiltinAuth::Headers(headers) => {
                for (k, v) in headers {
                    if let (Ok(name), Ok(val)) = (
                        HeaderName::from_bytes(k.as_bytes()),
                        HeaderValue::from_str(v),
                    ) {
                        req = req.header(name, val);
                    }
                }
            }
        },
        AuthPlacement::BasicUserColonEmpty => {
            if let Some(tok) = ctx.auth_token() {
                let encoded = STANDARD.encode(format!("{tok}:"));
                req = req.header(http::header::AUTHORIZATION, format!("Basic {encoded}"));
            }
        }
        AuthPlacement::QueryParam(_) | AuthPlacement::TelegramBotPath => {}
    }

    for (k, v) in ctx.extra_headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            req = req.header(name, val);
        }
    }

    match tool.body_mode {
        BodyMode::None => {}
        BodyMode::RawField(field) => {
            if let Some(payload) = args.get(field) {
                req = req.json(payload);
            }
        }
        BodyMode::RemainingFields => {
            let query_set: BTreeSet<&str> = tool.query_params.iter().copied().collect();
            let mut body_map = Map::new();
            for (k, v) in args {
                if !used_path_keys.contains(k.as_str()) && !query_set.contains(k.as_str()) {
                    body_map.insert(k.clone(), v.clone());
                }
            }
            if !body_map.is_empty() {
                req = req.json(&Value::Object(body_map));
            }
        }
    }

    let resp = req.send().await?;
    let status = resp.status();
    let bytes = resp.bytes().await?;
    let truncated = if bytes.len() > MAX_RESPONSE_BYTES {
        bytes.get(..MAX_RESPONSE_BYTES).unwrap_or(&bytes)
    } else {
        &bytes
    };
    let text = String::from_utf8_lossy(truncated).into_owned();

    if !status.is_success() {
        return Ok(text_result(
            &format!("HTTP {} from {}: {}", status.as_u16(), spec.kind, text),
            true,
        ));
    }

    if text.trim().is_empty() {
        return Ok(json_result(
            &json!({ "ok": true, "status": status.as_u16() }),
        ));
    }

    if let Ok(parsed) = serde_json::from_str::<Value>(&text) {
        Ok(json_result(&parsed))
    } else {
        Ok(text_result(&text, false))
    }
}

fn interpolate_path(
    template: &str,
    args: &Map<String, Value>,
    config: &Value,
) -> Result<(String, BTreeSet<String>)> {
    let mut out = String::with_capacity(template.len());
    let mut used = BTreeSet::new();
    let mut chars = template.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '{' {
            let mut key = String::new();
            for next_ch in chars.by_ref() {
                if next_ch == '}' {
                    break;
                }
                key.push(next_ch);
            }
            let val = args
                .get(&key)
                .or_else(|| config.get(&key))
                .and_then(value_to_param_string)
                .ok_or_else(|| {
                    BuiltinError::BadRequest(format!("missing required parameter '{key}'"))
                })?;
            used.insert(key);
            let encoded: String = url::form_urlencoded::byte_serialize(val.as_bytes()).collect();
            out.push_str(&encoded);
        } else {
            out.push(ch);
        }
    }

    Ok((out, used))
}

fn value_to_param_string(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}
