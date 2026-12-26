use std::{collections::BTreeMap, sync::Arc, time::Duration};

use mcps_auth::upstream::RefreshCoordinator;
use mcps_core::{
    crypto::Vault,
    types::{AuthType, CachedTool, CredOwner, CredentialPayload, Server},
};
use mcps_store::Store;
use serde_json::{Value, json};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::{GatewayError, Result};

const PROTOCOL_VERSION: &str = "2025-03-26";

type SessionSlot = Arc<Mutex<Option<String>>>;
type SessionMap = std::collections::HashMap<(Uuid, CredOwner), SessionSlot>;

#[derive(Clone, Default)]
pub struct HttpSessionPool {
    sessions: Arc<RwLock<SessionMap>>,
}

impl HttpSessionPool {
    pub fn new() -> Self {
        Self::default()
    }

    async fn session_slot(&self, key: (Uuid, CredOwner)) -> Arc<Mutex<Option<String>>> {
        if let Some(existing) = self.sessions.read().await.get(&key) {
            return Arc::clone(existing);
        }
        let mut guard = self.sessions.write().await;
        Arc::clone(
            guard
                .entry(key)
                .or_insert_with(|| Arc::new(Mutex::new(None))),
        )
    }

    pub async fn invalidate(&self, server_id: Uuid, owner: CredOwner) {
        if let Some(slot) = self.sessions.read().await.get(&(server_id, owner)) {
            *slot.lock().await = None;
        }
    }

    pub async fn invalidate_server(&self, server_id: Uuid) {
        let mut guard = self.sessions.write().await;
        guard.retain(|(sid, _), _| *sid != server_id);
    }

    #[expect(clippy::too_many_arguments, reason = "internal upstream rpc dispatch")]
    pub async fn rpc(
        &self,
        store: &Store,
        vault: &Vault,
        http: &reqwest::Client,
        refresh: &RefreshCoordinator,
        server: &Server,
        owner: CredOwner,
        method: &str,
        params: Value,
    ) -> Result<Value> {
        let url = server.url.as_deref().ok_or_else(|| {
            GatewayError::BadRequest(format!("server '{}' missing url", server.slug))
        })?;
        let timeout =
            Duration::from_millis(u64::try_from(server.timeout_ms.max(1000)).unwrap_or(30_000));
        let mut retried_auth = false;
        let mut retried_session = false;

        loop {
            let auth_headers =
                resolve_auth_headers(store, vault, http, refresh, server, owner, retried_auth)
                    .await?;

            let session_id = self
                .ensure_session(http, url, &auth_headers, server.id, owner, timeout)
                .await?;

            let req_id = Uuid::now_v7().to_string();
            let body = json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "method": method,
                "params": params,
            });

            let resp = send_jsonrpc(
                http,
                url,
                &auth_headers,
                session_id.as_deref(),
                &body,
                timeout,
            )
            .await?;

            if resp.status == http::StatusCode::UNAUTHORIZED
                && server.auth_type == AuthType::Oauth
                && !retried_auth
            {
                retried_auth = true;
                self.invalidate(server.id, owner).await;
                continue;
            }
            if resp.status == http::StatusCode::NOT_FOUND && !retried_session {
                retried_session = true;
                self.invalidate(server.id, owner).await;
                continue;
            }
            if resp.status == http::StatusCode::UNAUTHORIZED {
                return Err(GatewayError::AuthRequired {
                    server_slug: server.slug.clone(),
                });
            }
            if !resp.status.is_success() {
                return Err(GatewayError::Upstream(format!(
                    "upstream '{}' returned {}: {}",
                    server.slug, resp.status, resp.raw_text
                )));
            }

            if let Some(new_sid) = resp.session_id {
                let slot = self.session_slot((server.id, owner)).await;
                *slot.lock().await = Some(new_sid);
            }

            return extract_rpc_result(&server.slug, &resp.payload);
        }
    }

    async fn ensure_session(
        &self,
        http: &reqwest::Client,
        url: &str,
        auth_headers: &BTreeMap<String, String>,
        server_id: Uuid,
        owner: CredOwner,
        timeout: Duration,
    ) -> Result<Option<String>> {
        let slot = self.session_slot((server_id, owner)).await;
        let mut guard = slot.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(Some(existing.clone()));
        }

        let init_body = json!({
            "jsonrpc": "2.0",
            "id": Uuid::now_v7().to_string(),
            "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {
                    "name": "mcps",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        });

        let init_resp = send_jsonrpc(http, url, auth_headers, None, &init_body, timeout).await?;
        if init_resp.status == http::StatusCode::UNAUTHORIZED {
            return Err(GatewayError::AuthRequired {
                server_slug: server_id.to_string(),
            });
        }
        if !init_resp.status.is_success() {
            return Err(GatewayError::Upstream(format!(
                "initialize failed ({}): {}",
                init_resp.status, init_resp.raw_text
            )));
        }

        let sid = init_resp.session_id.clone();
        let notif = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        send_jsonrpc(http, url, auth_headers, sid.as_deref(), &notif, timeout)
            .await
            .ok();
        (*guard).clone_from(&sid);
        Ok(sid)
    }
}

struct RpcHttpResponse {
    status: http::StatusCode,
    session_id: Option<String>,
    payload: Value,
    raw_text: String,
}

async fn send_jsonrpc(
    http: &reqwest::Client,
    url: &str,
    auth_headers: &BTreeMap<String, String>,
    session_id: Option<&str>,
    body: &Value,
    timeout: Duration,
) -> Result<RpcHttpResponse> {
    let mut req = http
        .post(url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", PROTOCOL_VERSION)
        .timeout(timeout)
        .json(body);

    if let Some(sid) = session_id {
        req = req.header("mcp-session-id", sid);
    }
    for (k, v) in auth_headers {
        req = req.header(k.as_str(), v.as_str());
    }

    let resp = req.send().await.map_err(|e| {
        if e.is_timeout() {
            GatewayError::Timeout
        } else {
            GatewayError::Upstream(e.to_string())
        }
    })?;

    let status = resp.status();
    let new_sid = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    let content_type = resp
        .headers()
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let raw_text = resp.text().await.unwrap_or_default();

    let payload = if content_type.contains("text/event-stream") {
        parse_sse_last_json(&raw_text).unwrap_or(Value::Null)
    } else if raw_text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&raw_text).unwrap_or(Value::Null)
    };

    Ok(RpcHttpResponse {
        status,
        session_id: new_sid,
        payload,
        raw_text,
    })
}

fn parse_sse_last_json(sse: &str) -> Option<Value> {
    let mut last: Option<Value> = None;
    let mut data_buf = String::new();
    for line in sse.lines() {
        if let Some(rest) = line.strip_prefix("data:") {
            if !data_buf.is_empty() {
                data_buf.push('\n');
            }
            data_buf.push_str(rest.trim_start());
        } else if line.trim().is_empty() && !data_buf.is_empty() {
            if let Ok(val) = serde_json::from_str::<Value>(&data_buf)
                && (val.get("result").is_some() || val.get("error").is_some())
            {
                last = Some(val);
            }
            data_buf.clear();
        }
    }
    if !data_buf.is_empty()
        && let Ok(val) = serde_json::from_str::<Value>(&data_buf)
        && (val.get("result").is_some() || val.get("error").is_some())
    {
        last = Some(val);
    }
    last
}

pub fn extract_rpc_result(server_slug: &str, payload: &Value) -> Result<Value> {
    if let Some(err) = payload.get("error") {
        let msg = err
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("upstream json-rpc error");
        return Err(GatewayError::Upstream(format!("{server_slug}: {msg}")));
    }
    payload
        .get("result")
        .cloned()
        .ok_or_else(|| GatewayError::Upstream(format!("{server_slug}: empty json-rpc result")))
}

pub fn parse_tools_list(result: &Value) -> Vec<CachedTool> {
    let Some(arr) = result.get("tools").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_owned();
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            let input_schema = item
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
            let annotations = item.get("annotations");
            let destructive_hint = annotations
                .and_then(|a| a.get("destructiveHint"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let read_only_hint = annotations
                .and_then(|a| a.get("readOnlyHint"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some(CachedTool {
                name,
                description,
                input_schema,
                destructive_hint,
                read_only_hint,
            })
        })
        .collect()
}

async fn resolve_auth_headers(
    store: &Store,
    vault: &Vault,
    http: &reqwest::Client,
    refresh: &RefreshCoordinator,
    server: &Server,
    owner: CredOwner,
    force_refresh: bool,
) -> Result<BTreeMap<String, String>> {
    match server.auth_type {
        AuthType::None => Ok(BTreeMap::new()),
        AuthType::Header => {
            let Some(cred) = store.get_credential(vault, server.id, owner).await? else {
                return Err(GatewayError::AuthRequired {
                    server_slug: server.slug.clone(),
                });
            };
            match cred {
                CredentialPayload::Header { headers } => Ok(headers),
                CredentialPayload::OAuth21 { .. } => Err(GatewayError::AuthRequired {
                    server_slug: server.slug.clone(),
                }),
            }
        }
        AuthType::Oauth => {
            let cred = refresh
                .ensure_fresh_oauth(store, vault, http, server, owner, force_refresh)
                .await
                .map_err(|_| GatewayError::AuthRequired {
                    server_slug: server.slug.clone(),
                })?;
            let Some(CredentialPayload::OAuth21 {
                access_token,
                token_type,
                ..
            }) = cred
            else {
                return Err(GatewayError::AuthRequired {
                    server_slug: server.slug.clone(),
                });
            };
            let scheme = if token_type.eq_ignore_ascii_case("bearer") || token_type.is_empty() {
                "Bearer"
            } else {
                token_type.as_str()
            };
            let mut map = BTreeMap::new();
            map.insert(
                "authorization".to_owned(),
                format!("{scheme} {access_token}"),
            );
            Ok(map)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_last_json_from_sse() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":\"1\",\"result\":{\"tools\":[]}}\n\n";
        let parsed = parse_sse_last_json(sse).unwrap();
        assert!(parsed.get("result").is_some());
    }
}
