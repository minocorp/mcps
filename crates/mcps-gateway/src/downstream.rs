use std::sync::Arc;

use mcps_auth::downstream::AuthenticatedAgent;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{Gateway, GatewayError, skills::build_sep2640_skills_list, skills::skill_uri};

const PROTOCOL_VERSION: &str = "2025-03-26";

pub async fn handle_mcp_request(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
    payload: &Value,
    trace_id: Option<String>,
) -> Option<Value> {
    let method = payload.get("method").and_then(Value::as_str)?;
    let req_id = payload.get("id")?.clone();
    let params = payload.get("params").cloned().unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {
                "tools": { "listChanged": true },
                "resources": { "listChanged": true },
                "prompts": { "listChanged": true },
                "experimental": {
                    "io.modelcontextprotocol/skills": {
                        "version": "1"
                    }
                }
            },
            "serverInfo": {
                "name": "mcps",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => handle_tools_list(gateway, agent).await,
        "tools/call" => handle_tools_call(gateway, agent, &params, trace_id).await,
        "resources/list" => handle_resources_list(gateway, agent).await,
        "resources/read" => handle_resources_read(gateway, agent, &params).await,
        "prompts/list" => handle_prompts_list(gateway, agent).await,
        "prompts/get" => handle_prompts_get(gateway, agent, &params).await,
        "skills/list" => handle_skills_list(gateway, agent).await,
        "skills/get" => handle_skills_get(gateway, agent, &params).await,
        other => Err((-32601, format!("method not found: {other}"))),
    };

    Some(match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": res,
        }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": code,
                "message": message,
            }
        }),
    })
}

async fn handle_tools_list(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
) -> Result<Value, (i32, String)> {
    let entries = gateway
        .list_visible_tools(&agent.user)
        .await
        .map_err(|e| (-32603, e.to_string()))?;

    let tools: Vec<Value> = entries
        .into_iter()
        .filter(|e| e.enabled)
        .map(|e| {
            let full_name = format!("{}__{}", e.server_slug, e.tool.name);
            let desc = e.tool.description.unwrap_or_default();
            json!({
                "name": full_name,
                "description": format!("[{}] {}", e.server_slug, desc).trim().to_owned(),
                "inputSchema": e.tool.input_schema,
                "annotations": {
                    "destructiveHint": e.tool.destructive_hint,
                    "readOnlyHint": e.tool.read_only_hint,
                }
            })
        })
        .collect();

    Ok(json!({ "tools": tools }))
}

async fn handle_tools_call(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
    params: &Value,
    trace_id: Option<String>,
) -> Result<Value, (i32, String)> {
    let full_name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "missing tool name".to_owned()))?;
    let (server_slug, tool_name) = full_name
        .split_once("__")
        .ok_or_else(|| (-32602, format!("invalid namespaced tool: {full_name}")))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match gateway
        .call_tool(
            &agent.user,
            &agent.agent_name,
            server_slug,
            tool_name,
            arguments,
            trace_id,
        )
        .await
    {
        Ok(res) => Ok(res),
        Err(GatewayError::AuthRequired { server_slug }) => {
            let url = format!(
                "{}/servers?connect={server_slug}",
                gateway.public_url().trim_end_matches('/')
            );
            Ok(json!({
                "isError": true,
                "content": [{
                    "type": "text",
                    "text": format!("Server '{server_slug}' requires sign-in. Open {url} to connect your account, then retry.")
                }]
            }))
        }
        Err(GatewayError::PendingApproval { approval_id }) => {
            let url = format!(
                "{}/team?approval={approval_id}",
                gateway.public_url().trim_end_matches('/')
            );
            Ok(json!({
                "isError": true,
                "content": [{
                    "type": "text",
                    "text": format!("Tool call requires approval (id: {approval_id}). Approve at {url} and retry.")
                }]
            }))
        }
        Err(GatewayError::Denied(msg)) => Ok(json!({
            "isError": true,
            "content": [{ "type": "text", "text": format!("Denied: {msg}") }]
        })),
        Err(err) => Ok(json!({
            "isError": true,
            "content": [{ "type": "text", "text": err.to_string() }]
        })),
    }
}

async fn handle_resources_list(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
) -> Result<Value, (i32, String)> {
    let mut resources: Vec<Value> = Vec::new();
    let skill_files = gateway
        .list_visible_skill_files(&agent.user)
        .await
        .map_err(|e| (-32603, e.to_string()))?;

    for f in skill_files {
        resources.push(json!({
            "uri": skill_uri(&f.source_slug, &f.skill_name, &f.rel_path),
            "name": format!("{}/{}/{}", f.source_slug, f.skill_name, f.rel_path),
            "description": f.description,
            "mimeType": if is_markdown(&f.rel_path) { "text/markdown" } else { "text/plain" },
            "size": f.byte_size,
        }));
    }

    let upstream = gateway
        .list_visible_resources(&agent.user)
        .await
        .map_err(|e| (-32603, e.to_string()))?;
    resources.extend(upstream);

    Ok(json!({ "resources": resources }))
}

async fn handle_resources_read(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
    params: &Value,
) -> Result<Value, (i32, String)> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "missing resource uri".to_owned()))?;

    if let Some(rest) = uri.strip_prefix("skill://") {
        let mut parts = rest.splitn(3, '/');
        let (Some(source_slug), Some(skill_name), Some(rel_path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err((-32602, format!("invalid skill uri: {uri}")));
        };
        let files = gateway
            .list_visible_skill_files(&agent.user)
            .await
            .map_err(|e| (-32603, e.to_string()))?;
        let found = files
            .into_iter()
            .find(|f| {
                f.source_slug == source_slug && f.skill_name == skill_name && f.rel_path == rel_path
            })
            .ok_or_else(|| (-32002, format!("skill resource not found: {uri}")))?;

        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": if is_markdown(&found.rel_path) { "text/markdown" } else { "text/plain" },
                "text": found.content,
            }]
        }));
    }

    if let Some(rest) = uri.strip_prefix("mcps://")
        && let Some((server_slug, orig_uri)) = rest.split_once('/')
    {
        return gateway
            .read_upstream_resource(&agent.user, server_slug, orig_uri)
            .await
            .map_err(|e| (-32603, e.to_string()));
    }

    Err((-32002, format!("resource not found: {uri}")))
}

async fn handle_prompts_list(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
) -> Result<Value, (i32, String)> {
    let prompts = gateway
        .list_visible_prompts(&agent.user)
        .await
        .map_err(|e| (-32603, e.to_string()))?;
    Ok(json!({ "prompts": prompts }))
}

async fn handle_prompts_get(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
    params: &Value,
) -> Result<Value, (i32, String)> {
    let full_name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "missing prompt name".to_owned()))?;
    let (server_slug, prompt_name) = full_name
        .split_once(':')
        .ok_or_else(|| (-32602, format!("invalid namespaced prompt: {full_name}")))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    gateway
        .get_upstream_prompt(&agent.user, server_slug, prompt_name, args)
        .await
        .map_err(|e| (-32603, e.to_string()))
}

async fn handle_skills_list(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
) -> Result<Value, (i32, String)> {
    let files = gateway
        .list_visible_skill_files(&agent.user)
        .await
        .map_err(|e| (-32603, e.to_string()))?;
    Ok(build_sep2640_skills_list(&files))
}

async fn handle_skills_get(
    gateway: &Arc<Gateway>,
    agent: &AuthenticatedAgent,
    params: &Value,
) -> Result<Value, (i32, String)> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "missing skill uri".to_owned()))?;
    let rest = uri
        .strip_prefix("skill://")
        .ok_or_else(|| (-32602, format!("invalid skill uri: {uri}")))?;
    let (source_slug, skill_name) = rest
        .split_once('/')
        .ok_or_else(|| (-32602, format!("invalid skill uri: {uri}")))?;
    let skill_name = skill_name.split('/').next().unwrap_or(skill_name);

    let files: Vec<_> = gateway
        .list_visible_skill_files(&agent.user)
        .await
        .map_err(|e| (-32603, e.to_string()))?
        .into_iter()
        .filter(|f| f.source_slug == source_slug && f.skill_name == skill_name)
        .collect();

    if files.is_empty() {
        return Err((-32002, format!("skill not found: {uri}")));
    }
    let list = build_sep2640_skills_list(&files);
    let skill = list
        .get("skills")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .cloned()
        .ok_or_else(|| (-32002, format!("skill not found: {uri}")))?;

    Ok(json!({ "skill": skill }))
}

pub fn new_session_id() -> String {
    Uuid::now_v7().to_string()
}

fn is_markdown(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}
