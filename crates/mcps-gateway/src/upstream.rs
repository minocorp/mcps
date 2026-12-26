pub mod http;
pub mod stdio;

use std::collections::HashMap;

use mcps_auth::upstream::RefreshCoordinator;
use mcps_core::{
    crypto::Vault,
    types::{AuthType, CredOwner, CredentialPayload, Server, TransportKind},
};
use mcps_store::Store;
use serde_json::Value;
use uuid::Uuid;

use crate::{GatewayError, Result};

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
        self.stdio_pool.shutdown_all().await;
    }
}
