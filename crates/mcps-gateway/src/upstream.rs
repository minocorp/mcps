pub mod http;
pub mod stdio;

use std::{collections::HashMap, time::Duration};

use mcps_auth::upstream::RefreshCoordinator;
use mcps_core::{
    crypto::Vault,
    types::{AuthType, CachedTool, CredOwner, CredentialPayload, Server, TransportKind},
};
use mcps_store::Store;
use rmcp::{
    ClientHandler, Peer, RoleClient, ServiceError,
    model::{
        CallToolRequestParams, ClientCapabilities, ClientConfig, GetPromptRequestParams,
        Implementation, ReadResourceRequestParams, Tool,
    },
    service::ClientInitializeError,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{GatewayError, Result};

#[derive(Debug, Clone, Default)]
pub(crate) struct McpsClientHandler;

impl ClientHandler for McpsClientHandler {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("MCPs", env!("CARGO_PKG_VERSION")),
        )
    }
}

pub(crate) async fn dispatch_peer_rpc(
    peer: &Peer<RoleClient>,
    server_slug: &str,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value> {
    let fut = async {
        match method {
            "tools/list" => {
                let tools = peer
                    .list_all_tools()
                    .await
                    .map_err(|e| map_service_error(server_slug, &e))?;
                Ok(json!({ "tools": tools }))
            }
            "resources/list" => {
                let resources = peer
                    .list_all_resources()
                    .await
                    .map_err(|e| map_service_error(server_slug, &e))?;
                Ok(json!({ "resources": resources }))
            }
            "prompts/list" => {
                let prompts = peer
                    .list_all_prompts()
                    .await
                    .map_err(|e| map_service_error(server_slug, &e))?;
                Ok(json!({ "prompts": prompts }))
            }
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| GatewayError::BadRequest("missing tool name".to_owned()))?
                    .to_owned();
                let mut req = CallToolRequestParams::new(name);
                if let Some(obj) = params.get("arguments").and_then(Value::as_object) {
                    req = req.with_arguments(obj.clone());
                }
                let result = peer
                    .call_tool(req)
                    .await
                    .map_err(|e| map_service_error(server_slug, &e))?;
                Ok(serde_json::to_value(result)?)
            }
            "resources/read" => {
                let uri = params
                    .get("uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| GatewayError::BadRequest("missing resource uri".to_owned()))?
                    .to_owned();
                let result = peer
                    .read_resource(ReadResourceRequestParams::new(uri))
                    .await
                    .map_err(|e| map_service_error(server_slug, &e))?;
                Ok(serde_json::to_value(result)?)
            }
            "prompts/get" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| GatewayError::BadRequest("missing prompt name".to_owned()))?
                    .to_owned();
                let mut req = GetPromptRequestParams::new(name);
                if let Some(obj) = params.get("arguments").and_then(Value::as_object) {
                    req = req.with_arguments(obj.clone());
                }
                let result = peer
                    .get_prompt(req)
                    .await
                    .map_err(|e| map_service_error(server_slug, &e))?;
                Ok(serde_json::to_value(result)?)
            }
            other => Err(GatewayError::BadRequest(format!(
                "unsupported upstream method: {other}"
            ))),
        }
    };

    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| GatewayError::Timeout)?
}

pub(crate) fn map_init_error(server_slug: &str, err: &ClientInitializeError) -> GatewayError {
    if err.is_authorization_required() || err.auth_challenge().is_some() {
        return GatewayError::AuthRequired {
            server_slug: server_slug.to_owned(),
        };
    }
    GatewayError::Upstream(format!("{server_slug}: {err}"))
}

pub(crate) fn map_service_error(server_slug: &str, err: &ServiceError) -> GatewayError {
    if err.is_authorization_required() || err.auth_challenge().is_some() {
        return GatewayError::AuthRequired {
            server_slug: server_slug.to_owned(),
        };
    }
    if matches!(err, ServiceError::Timeout { .. }) {
        return GatewayError::Timeout;
    }
    GatewayError::Upstream(format!("{server_slug}: {err}"))
}

pub fn cached_tool_from_rmcp(tool: Tool) -> CachedTool {
    let destructive_hint = tool
        .annotations
        .as_ref()
        .and_then(|a| a.destructive_hint)
        .unwrap_or(false);
    let read_only_hint = tool
        .annotations
        .as_ref()
        .and_then(|a| a.read_only_hint)
        .unwrap_or(false);
    CachedTool {
        name: tool.name.into_owned(),
        description: tool.description.map(std::borrow::Cow::into_owned),
        input_schema: Value::Object((*tool.input_schema).clone()),
        destructive_hint,
        read_only_hint,
    }
}

#[derive(Clone)]
pub struct UpstreamPool {
    http_pool: http::HttpSessionPool,
    stdio_pool: stdio::StdioPool,
    allow_stdio: bool,
}

impl UpstreamPool {
    pub fn new(allow_stdio: bool) -> Self {
        let stdio_pool = stdio::StdioPool::new();
        if allow_stdio {
            stdio_pool.spawn_reaper();
        }
        Self {
            http_pool: http::HttpSessionPool::new(),
            stdio_pool,
            allow_stdio,
        }
    }

    #[expect(clippy::too_many_arguments, reason = "internal upstream pool dispatch")]
    pub async fn rpc(
        &self,
        store: &Store,
        vault: &Vault,
        http_client: &reqwest::Client,
        refresh: &RefreshCoordinator,
        server: &Server,
        owner: CredOwner,
        method: &str,
        params: Value,
    ) -> Result<Value> {
        match server.transport {
            TransportKind::Http => {
                self.http_pool
                    .rpc(
                        store,
                        vault,
                        http_client,
                        refresh,
                        server,
                        owner,
                        method,
                        params,
                    )
                    .await
            }
            TransportKind::Stdio => {
                if !self.allow_stdio {
                    return Err(GatewayError::BadRequest(
                        "stdio servers are disabled on this instance (set MCPS_ALLOW_STDIO=true)"
                            .to_owned(),
                    ));
                }
                let mut env_map = HashMap::new();
                if server.auth_type == AuthType::Header
                    && let Some(CredentialPayload::Header { headers }) =
                        store.get_credential(vault, server.id, owner).await?
                {
                    for (k, v) in headers {
                        env_map.insert(k, v);
                    }
                }
                self.stdio_pool
                    .rpc(server, owner, &env_map, method, params)
                    .await
            }
        }
    }

    pub async fn invalidate_server(&self, server_id: Uuid) {
        self.http_pool.invalidate_server(server_id).await;
        self.stdio_pool.invalidate_server(server_id).await;
    }

    pub async fn stderr_lines(&self, server_id: Uuid) -> Vec<String> {
        self.stdio_pool.stderr_lines(server_id).await
    }

    pub async fn shutdown(&self) {
        self.http_pool.shutdown_all().await;
        self.stdio_pool.shutdown_all().await;
    }
}
