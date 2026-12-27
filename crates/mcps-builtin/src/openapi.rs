use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use http::{HeaderName, HeaderValue, Method};
use serde_json::{Map, Value, json};
use tokio::sync::RwLock;
use url::Url;

use crate::{
    BuiltinAuth, BuiltinContext, BuiltinError, Result, json_result, text_result, tool_def,
};

const SPEC_CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_GENERATED_TOOLS: usize = 80;

#[derive(Debug, Clone)]
struct GeneratedOperation {
    name: String,
    description: String,
    method: Method,
    path: String,
    path_params: Vec<String>,
    query_params: Vec<String>,
    has_body: bool,
    input_schema: Value,
    read_only: bool,
    destructive: bool,
}

#[derive(Debug, Clone)]
struct ParsedSpec {
    base_url: String,
    operations: Vec<GeneratedOperation>,
    fetched_at: Instant,
}

static SPEC_CACHE: LazyLock<Arc<RwLock<HashMap<String, ParsedSpec>>>> =
    LazyLock::new(|| Arc::new(RwLock::new(HashMap::new())));

pub async fn dispatch(ctx: &BuiltinContext<'_>, method: &str, params: Value) -> Result<Value> {
    let spec_url = ctx.config_str("spec_url").ok_or_else(|| {
        BuiltinError::BadRequest(
            "openapi connector requires 'spec_url' in builtin_config".to_owned(),
        )
    })?;
    let base_override = ctx.config_str("base_url");
    let parsed = load_or_fetch_spec(ctx.http, spec_url, base_override).await?;

    match method {
        "tools/list" => {
            let tools: Vec<Value> = parsed
                .operations
                .iter()
                .map(|op| {
                    tool_def(
                        &op.name,
                        &op.description,
                        &op.input_schema,
                        op.read_only,
                        op.destructive,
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
            let op = parsed
                .operations
                .iter()
                .find(|o| o.name == name)
                .ok_or_else(|| BuiltinError::UnknownTool(name.to_owned()))?;
            let args = params
                .get("arguments")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            execute_operation(&parsed.base_url, op, ctx, &args).await
        }
        other => Err(BuiltinError::BadRequest(format!(
            "unsupported method: {other}"
        ))),
    }
}

async fn load_or_fetch_spec(
    http: &reqwest::Client,
    spec_url: &str,
    base_override: Option<&str>,
) -> Result<ParsedSpec> {
    let cache_key = format!("{}::{}", spec_url, base_override.unwrap_or(""));
    if let Some(hit) = SPEC_CACHE.read().await.get(&cache_key).cloned()
        && hit.fetched_at.elapsed() < SPEC_CACHE_TTL
    {
        return Ok(hit);
    }

    let doc: Value = http
        .get(spec_url)
        .header(http::header::ACCEPT, "application/json")
        .send()
        .await?
        .json()
        .await?;

    let derived_base = base_override
        .map(ToOwned::to_owned)
        .or_else(|| {
            doc.get("servers")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|s| s.get("url"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .or_else(|| {
            Url::parse(spec_url)
                .ok()
                .map(|u| format!("{}://{}", u.scheme(), u.host_str().unwrap_or("")))
        })
        .unwrap_or_default();

    let mut operations = Vec::new();
    let mut seen_names = BTreeSet::new();

    if let Some(paths) = doc.get("paths").and_then(Value::as_object) {
        for (path, path_item) in paths {
            let Some(item_obj) = path_item.as_object() else {
                continue;
            };
            for (method_str, op_val) in item_obj {
                if operations.len() >= MAX_GENERATED_TOOLS {
                    break;
                }
                let Ok(method) = Method::from_bytes(method_str.to_ascii_uppercase().as_bytes())
                else {
                    continue;
                };
                if !matches!(
                    method,
                    Method::GET | Method::POST | Method::PUT | Method::PATCH | Method::DELETE
                ) {
                    continue;
                }
                let Some(op_obj) = op_val.as_object() else {
                    continue;
                };

                let raw_name = op_obj
                    .get("operationId")
                    .and_then(Value::as_str)
                    .map(sanitize_tool_name)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        sanitize_tool_name(&format!("{}_{}", method_str.to_ascii_lowercase(), path))
                    });
                let mut name = raw_name;
                let mut suffix = 2u32;
                while !seen_names.insert(name.clone()) {
                    name = format!("{name}_{suffix}");
                    suffix += 1;
                }

                let description = op_obj
                    .get("summary")
                    .or_else(|| op_obj.get("description"))
                    .and_then(Value::as_str)
                    .unwrap_or(path.as_str())
                    .to_owned();

                let mut props = Map::new();
                let mut required = Vec::new();
                let mut path_params = Vec::new();
                let mut query_params = Vec::new();

                if let Some(param_arr) = op_obj.get("parameters").and_then(Value::as_array) {
                    for p in param_arr {
                        let Some(pname) = p.get("name").and_then(Value::as_str) else {
                            continue;
                        };
                        let loc = p.get("in").and_then(Value::as_str).unwrap_or("");
                        if loc == "path" {
                            path_params.push(pname.to_owned());
                        } else if loc == "query" {
                            query_params.push(pname.to_owned());
                        } else {
                            continue;
                        }
                        let mut p_schema = p
                            .get("schema")
                            .cloned()
                            .unwrap_or_else(|| json!({ "type": "string" }));
                        if let Some(desc) = p.get("description").and_then(Value::as_str)
                            && let Some(obj) = p_schema.as_object_mut()
                        {
                            obj.insert("description".to_owned(), Value::String(desc.to_owned()));
                        }
                        props.insert(pname.to_owned(), p_schema);
                        if p.get("required").and_then(Value::as_bool).unwrap_or(false)
                            || loc == "path"
                        {
                            required.push(Value::String(pname.to_owned()));
                        }
                    }
                }

                let has_body = op_obj.contains_key("requestBody");
                if has_body {
                    props.insert(
                        "body".to_owned(),
                        json!({
                            "type": "object",
                            "description": "JSON request payload"
                        }),
                    );
                }

                let mut schema = json!({
                    "type": "object",
                    "properties": props
                });
                if !required.is_empty()
                    && let Some(obj) = schema.as_object_mut()
                {
                    obj.insert("required".to_owned(), Value::Array(required));
                }

                operations.push(GeneratedOperation {
                    name,
                    description,
                    read_only: method == Method::GET,
                    destructive: method == Method::DELETE,
                    method,
                    path: path.clone(),
                    path_params,
                    query_params,
                    has_body,
                    input_schema: schema,
                });
            }
        }
    }

    let parsed = ParsedSpec {
        base_url: derived_base.trim_end_matches('/').to_owned(),
        operations,
        fetched_at: Instant::now(),
    };
    SPEC_CACHE.write().await.insert(cache_key, parsed.clone());
    Ok(parsed)
}

async fn execute_operation(
    base_url: &str,
    op: &GeneratedOperation,
    ctx: &BuiltinContext<'_>,
    args: &Map<String, Value>,
) -> Result<Value> {
    let mut rendered_path = op.path.clone();
    for key in &op.path_params {
        let val = args
            .get(key)
            .and_then(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                Value::Bool(b) => Some(b.to_string()),
                Value::Null | Value::Array(_) | Value::Object(_) => None,
            })
            .ok_or_else(|| BuiltinError::BadRequest(format!("missing path parameter '{key}'")))?;
        let encoded: String = url::form_urlencoded::byte_serialize(val.as_bytes()).collect();
        rendered_path = rendered_path.replace(&format!("{{{key}}}"), &encoded);
    }

    let full = format!("{base_url}{rendered_path}");
    let mut url = Url::parse(&full)?;
    {
        let mut pairs = url.query_pairs_mut();
        for key in &op.query_params {
            if let Some(v) = args.get(key) {
                let rendered = match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    Value::Bool(b) => Some(b.to_string()),
                    Value::Null | Value::Array(_) | Value::Object(_) => None,
                };
                if let Some(s) = rendered {
                    pairs.append_pair(key, &s);
                }
            }
        }
    }

    let mut req = ctx.http.request(op.method.clone(), url);
    req = req.header(http::header::ACCEPT, "application/json");

    match &ctx.auth {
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
    }

    for (k, v) in ctx.extra_headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            req = req.header(name, val);
        }
    }

    if op.has_body
        && let Some(body) = args.get("body")
    {
        req = req.json(body);
    }

    let resp = req.send().await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Ok(text_result(
            &format!("HTTP {}: {}", status.as_u16(), text),
            true,
        ));
    }
    if let Ok(parsed) = serde_json::from_str::<Value>(&text) {
        Ok(json_result(&parsed))
    } else {
        Ok(text_result(&text, false))
    }
}

fn sanitize_tool_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_us = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if !out.is_empty() && !prev_us {
            out.push('_');
            prev_us = true;
        }
        if out.len() >= 60 {
            break;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}
