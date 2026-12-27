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
        CallToolRequestParams, ClientCapabilities, ClientConfig, ErrorCode, GetPromptRequestParams,
        Implementation, ProtocolVersion, ReadResourceRequestParams, Tool,
    },
    service::ClientInitializeError,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{GatewayError, Result};

#[derive(Debug, Clone)]
pub(crate) struct McpsClientHandler {
    protocol_version: ProtocolVersion,
}

impl McpsClientHandler {
    pub(crate) fn for_initialize() -> Self {
        Self {
            protocol_version: ProtocolVersion::LATEST_WITH_INITIALIZE,
        }
    }

    pub(crate) fn for_discover() -> Self {
        Self {
            protocol_version: ProtocolVersion::LATEST,
        }
    }
}

impl Default for McpsClientHandler {
    fn default() -> Self {
        Self::for_initialize()
    }
}

impl ClientHandler for McpsClientHandler {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("MCPs", env!("CARGO_PKG_VERSION")),
        )
        .with_protocol_version(self.protocol_version.clone())
    }
}

pub(crate) fn should_fallback_to_discover(err: &ClientInitializeError) -> bool {
    matches!(
        err,
        ClientInitializeError::JsonRpcError(data)
            if data.code == ErrorCode::METHOD_NOT_FOUND
                || data.code == ErrorCode::UNSUPPORTED_PROTOCOL_VERSION
    )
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
                match server.auth_type {
                    AuthType::None => {}
                    AuthType::Header => {
                        if let Some(CredentialPayload::Header { headers }) =
                            store.get_credential(vault, server.id, owner).await?
                        {
                            for (k, v) in headers {
                                env_map.insert(k, v);
                            }
                        }
                    }
                    AuthType::Oauth => {
                        let cred = refresh
                            .ensure_fresh_oauth(store, vault, http_client, server, owner, false)
                            .await
                            .map_err(|_| GatewayError::AuthRequired {
                                server_slug: server.slug.clone(),
                            })?;
                        let Some(CredentialPayload::OAuth21 { access_token, .. }) = cred else {
                            return Err(GatewayError::AuthRequired {
                                server_slug: server.slug.clone(),
                            });
                        };
                        let env_key = server
                            .oauth_env_var
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("OAUTH_ACCESS_TOKEN");
                        env_map.insert(env_key.to_owned(), access_token);
                    }
                }
                self.stdio_pool
                    .rpc(server, owner, &env_map, method, params)
                    .await
            }
            TransportKind::Builtin => {
                let kind = server
                    .builtin_kind
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        GatewayError::BadRequest(format!(
                            "builtin server '{}' missing builtin_kind",
                            server.slug
                        ))
                    })?;
                let auth = match server.auth_type {
                    AuthType::None => mcps_builtin::BuiltinAuth::None,
                    AuthType::Header => {
                        match store.get_credential(vault, server.id, owner).await? {
                            Some(CredentialPayload::Header { headers }) => {
                                mcps_builtin::BuiltinAuth::Headers(headers)
                            }
                            _ if method == "tools/list" && kind != "openapi" => {
                                mcps_builtin::BuiltinAuth::None
                            }
                            _ => {
                                return Err(GatewayError::AuthRequired {
                                    server_slug: server.slug.clone(),
                                });
                            }
                        }
                    }
                    AuthType::Oauth => {
                        let cred = refresh
                            .ensure_fresh_oauth(store, vault, http_client, server, owner, false)
                            .await
                            .ok()
                            .flatten();
                        match cred {
                            Some(CredentialPayload::OAuth21 { access_token, .. }) => {
                                mcps_builtin::BuiltinAuth::Bearer(access_token)
                            }
                            _ if method == "tools/list" && kind != "openapi" => {
                                mcps_builtin::BuiltinAuth::None
                            }
                            _ => {
                                return Err(GatewayError::AuthRequired {
                                    server_slug: server.slug.clone(),
                                });
                            }
                        }
                    }
                };
                let ctx = mcps_builtin::BuiltinContext {
                    http: http_client,
                    auth,
                    extra_headers: &server.extra_headers,
                    config: &server.builtin_config,
                };
                mcps_builtin::dispatch_builtin_rpc(kind, &ctx, method, params)
                    .await
                    .map_err(|e| GatewayError::Upstream(format!("{}: {e}", server.slug)))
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

#[cfg(test)]
mod tests {
    use rmcp::model::ErrorData;

    use super::*;

    #[test]
    fn initialize_handler_uses_initialize_capable_protocol_version() {
        let info = McpsClientHandler::for_initialize().get_info();
        assert!(info.protocol_version.has_initialize());
        assert_eq!(
            info.protocol_version,
            ProtocolVersion::LATEST_WITH_INITIALIZE
        );
    }

    #[test]
    fn discover_handler_uses_latest_protocol_version() {
        let info = McpsClientHandler::for_discover().get_info();
        assert_eq!(info.protocol_version, ProtocolVersion::LATEST);
    }

    #[test]
    fn fallback_triggers_only_on_method_not_found_or_unsupported_version() {
        let method_not_found = ClientInitializeError::JsonRpcError(ErrorData::new(
            ErrorCode::METHOD_NOT_FOUND,
            "Method not supported",
            None,
        ));
        assert!(should_fallback_to_discover(&method_not_found));

        let unsupported = ClientInitializeError::JsonRpcError(ErrorData::new(
            ErrorCode::UNSUPPORTED_PROTOCOL_VERSION,
            "unsupported",
            None,
        ));
        assert!(should_fallback_to_discover(&unsupported));

        let invalid_params =
            ClientInitializeError::JsonRpcError(ErrorData::invalid_params("bad", None));
        assert!(!should_fallback_to_discover(&invalid_params));
        assert!(!should_fallback_to_discover(
            &ClientInitializeError::Cancelled
        ));
    }
}
