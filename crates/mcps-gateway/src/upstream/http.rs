use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Duration,
};

use ::http::{HeaderName, HeaderValue};
use mcps_auth::upstream::RefreshCoordinator;
use mcps_core::{
    crypto::{Vault, sha256_hex},
    types::{AuthType, CachedTool, CredOwner, CredentialPayload, Server},
};
use mcps_store::Store;
use rmcp::{
    RoleClient,
    model::ProtocolVersion,
    service::{ClientLifecycleMode, ClientServiceExt, RunningService},
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::{
    GatewayError, Result,
    upstream::{McpsClientHandler, dispatch_peer_rpc, map_init_error, should_fallback_to_discover},
};

struct HttpClientEntry {
    service: RunningService<RoleClient, McpsClientHandler>,
    fingerprint: String,
}

type SessionSlot = Arc<Mutex<Option<HttpClientEntry>>>;
type SessionMap = HashMap<(Uuid, CredOwner), SessionSlot>;

#[derive(Clone, Default)]
pub struct HttpSessionPool {
    sessions: Arc<RwLock<SessionMap>>,
}

impl HttpSessionPool {
    pub fn new() -> Self {
        Self::default()
    }

    async fn session_slot(&self, key: (Uuid, CredOwner)) -> SessionSlot {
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
        let slot = self.sessions.read().await.get(&(server_id, owner)).cloned();
        if let Some(slot) = slot {
            let entry = slot.lock().await.take();
            if let Some(existing) = entry {
                existing.service.cancel().await.ok();
            }
        }
    }

    pub async fn invalidate_server(&self, server_id: Uuid) {
        let removed: Vec<SessionSlot> = {
            let mut guard = self.sessions.write().await;
            let keys: Vec<(Uuid, CredOwner)> = guard
                .keys()
                .copied()
                .filter(|(sid, _)| *sid == server_id)
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        for slot in removed {
            let entry = slot.lock().await.take();
            if let Some(existing) = entry {
                existing.service.cancel().await.ok();
            }
        }
    }

    pub async fn shutdown_all(&self) {
        let slots: Vec<SessionSlot> = self
            .sessions
            .write()
            .await
            .drain()
            .map(|(_, v)| v)
            .collect();
        for slot in slots {
            let entry = slot.lock().await.take();
            if let Some(existing) = entry {
                existing.service.cancel().await.ok();
            }
        }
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

        loop {
            let auth =
                resolve_auth(store, vault, http, refresh, server, owner, retried_auth).await?;
            let fingerprint = auth.fingerprint(url);

            let slot = self.session_slot((server.id, owner)).await;
            let mut guard = slot.lock().await;

            let needs_connect = guard
                .as_ref()
                .is_none_or(|entry| entry.fingerprint != fingerprint || entry.service.is_closed());
            if needs_connect {
                if let Some(old) = guard.take() {
                    old.service.cancel().await.ok();
                }
                let connected = connect_http_client(http, url, &server.slug, &auth, timeout).await;
                match connected {
                    Ok(service) => {
                        *guard = Some(HttpClientEntry {
                            service,
                            fingerprint,
                        });
                    }
                    Err(GatewayError::AuthRequired { .. })
                        if server.auth_type == AuthType::Oauth && !retried_auth =>
                    {
                        retried_auth = true;
                        continue;
                    }
                    Err(err) => return Err(err),
                }
            }

            let peer = guard
                .as_ref()
                .map(|entry| entry.service.peer().clone())
                .ok_or_else(|| {
                    GatewayError::Upstream(format!("{}: missing http session", server.slug))
                })?;

            match dispatch_peer_rpc(&peer, &server.slug, method, params.clone(), timeout).await {
                Ok(val) => return Ok(val),
                Err(GatewayError::AuthRequired { .. })
                    if server.auth_type == AuthType::Oauth && !retried_auth =>
                {
                    if let Some(old) = guard.take() {
                        old.service.cancel().await.ok();
                    }
                    retried_auth = true;
                }
                Err(err) => {
                    if guard.as_ref().is_some_and(|e| e.service.is_closed())
                        && let Some(old) = guard.take()
                    {
                        old.service.cancel().await.ok();
                    }
                    return Err(err);
                }
            }
        }
    }
}

struct ResolvedAuth {
    bearer_token: Option<String>,
    custom_headers: BTreeMap<String, String>,
}

impl ResolvedAuth {
    fn fingerprint(&self, url: &str) -> String {
        let mut buf = String::from(url);
        buf.push('|');
        if let Some(tok) = &self.bearer_token {
            buf.push_str(tok);
        }
        buf.push('|');
        for (k, v) in &self.custom_headers {
            buf.push_str(k);
            buf.push('=');
            buf.push_str(v);
            buf.push(';');
        }
        sha256_hex(buf.as_bytes())
    }
}

async fn connect_http_client(
    http: &reqwest::Client,
    url: &str,
    server_slug: &str,
    auth: &ResolvedAuth,
    timeout: Duration,
) -> Result<RunningService<RoleClient, McpsClientHandler>> {
    let mut custom_headers = HashMap::new();
    for (k, v) in &auth.custom_headers {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "accept" | "mcp-session-id" | "mcp-protocol-version" | "last-event-id"
        ) {
            continue;
        }
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(lower.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            custom_headers.insert(name, value);
        }
    }

    let build_transport = || {
        let mut config = StreamableHttpClientTransportConfig::with_uri(url)
            .custom_headers(custom_headers.clone())
            .reinit_on_expired_session(true);
        if let Some(token) = &auth.bearer_token {
            config = config.auth_header(token.clone());
        }
        StreamableHttpClientTransport::with_client(http.clone(), config)
    };

    let init_res = tokio::time::timeout(
        timeout,
        McpsClientHandler::for_initialize()
            .serve_with_lifecycle(build_transport(), ClientLifecycleMode::Initialize),
    )
    .await
    .map_err(|_| GatewayError::Timeout)?;

    match init_res {
        Ok(service) => Ok(service),
        Err(ref err) if should_fallback_to_discover(err) => tokio::time::timeout(
            timeout,
            McpsClientHandler::for_discover().serve_with_lifecycle(
                build_transport(),
                ClientLifecycleMode::Discover {
                    preferred_versions: vec![ProtocolVersion::LATEST],
                },
            ),
        )
        .await
        .map_err(|_| GatewayError::Timeout)?
        .map_err(|e| map_init_error(server_slug, &e)),
        Err(err) => Err(map_init_error(server_slug, &err)),
    }
}

async fn resolve_auth(
    store: &Store,
    vault: &Vault,
    http: &reqwest::Client,
    refresh: &RefreshCoordinator,
    server: &Server,
    owner: CredOwner,
    force_refresh: bool,
) -> Result<ResolvedAuth> {
    let mut resolved = match server.auth_type {
        AuthType::None => ResolvedAuth {
            bearer_token: None,
            custom_headers: BTreeMap::new(),
        },
        AuthType::Header => {
            let Some(cred) = store.get_credential(vault, server.id, owner).await? else {
                return Err(GatewayError::AuthRequired {
                    server_slug: server.slug.clone(),
                });
            };
            match cred {
                CredentialPayload::Header { headers } => ResolvedAuth {
                    bearer_token: None,
                    custom_headers: headers,
                },
                CredentialPayload::OAuth21 { .. } => {
                    return Err(GatewayError::AuthRequired {
                        server_slug: server.slug.clone(),
                    });
                }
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
            if token_type.eq_ignore_ascii_case("bearer") || token_type.is_empty() {
                ResolvedAuth {
                    bearer_token: Some(access_token),
                    custom_headers: BTreeMap::new(),
                }
            } else {
                let mut custom_headers = BTreeMap::new();
                custom_headers.insert(
                    "authorization".to_owned(),
                    format!("{token_type} {access_token}"),
                );
                ResolvedAuth {
                    bearer_token: None,
                    custom_headers,
                }
            }
        }
    };

    for (k, v) in &server.extra_headers {
        if !k.trim().is_empty() && !v.trim().is_empty() {
            resolved
                .custom_headers
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
    }

    Ok(resolved)
}

pub fn parse_tools_list(result: &Value) -> Vec<CachedTool> {
    let Some(arr) = result.get("tools").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_owned();
            let description = item
                .get("description")
                .and_then(Value::as_str)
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
