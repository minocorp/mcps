pub mod approval;
pub mod downstream;
pub mod events;
pub mod skills;
pub mod upstream;

use std::time::{Duration, Instant};

use mcps_auth::upstream::RefreshCoordinator;
use mcps_core::{
    crypto::{Vault, canonical_json_hash},
    policy::{evaluate_rules, user_can_access},
    redactor::redact_value,
    types::{
        ActivityStatus, Approval, AuthType, CachedTool, ConnectionStatus, CredOwner, Role,
        RuleAction, Server, SkillFile, User,
    },
};
use mcps_store::{Store, activity::RecordActivityInput, rules::CreateApprovalInput};
use serde::Serialize;
use serde_json::{Value, json};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    approval::{ApprovalBroker, ApprovalOutcome},
    events::{EventBus, GatewayEvent},
    upstream::{UpstreamPool, http::parse_tools_list},
};

pub type Result<T> = std::result::Result<T, GatewayError>;

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("store error: {0}")]
    Store(#[from] mcps_store::StoreError),
    #[error("core error: {0}")]
    Core(#[from] mcps_core::CoreError),
    #[error("auth error: {0}")]
    Auth(#[from] mcps_auth::AuthError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("denied: {0}")]
    Denied(String),
    #[error("authentication required for server '{server_slug}'")]
    AuthRequired { server_slug: String },
    #[error("approval pending: {approval_id}")]
    PendingApproval { approval_id: Uuid },
    #[error("upstream timeout")]
    Timeout,
    #[error("upstream error: {0}")]
    Upstream(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct VisibleTool {
    pub server_id: Uuid,
    pub server_slug: String,
    pub enabled: bool,
    pub tool: CachedTool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServerView {
    pub server: Server,
    pub status: ConnectionStatus,
    pub tool_count: usize,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_error: Option<String>,
}

pub struct Gateway {
    store: Store,
    vault: Vault,
    http: reqwest::Client,
    refresh: RefreshCoordinator,
    pool: UpstreamPool,
    approvals: ApprovalBroker,
    events: EventBus,
    public_url: String,
    approval_wait: Duration,
}

impl Gateway {
    pub fn new(
        store: Store,
        vault: Vault,
        http: reqwest::Client,
        public_url: String,
        allow_stdio: bool,
    ) -> Self {
        Self {
            store,
            vault,
            http,
            refresh: RefreshCoordinator::new(),
            pool: UpstreamPool::new(allow_stdio),
            approvals: ApprovalBroker::new(),
            events: EventBus::default(),
            public_url,
            approval_wait: Duration::from_secs(45),
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn events(&self) -> &EventBus {
        &self.events
    }

    pub fn pool(&self) -> &UpstreamPool {
        &self.pool
    }

    pub fn approvals(&self) -> &ApprovalBroker {
        &self.approvals
    }

    pub fn public_url(&self) -> &str {
        &self.public_url
    }

    pub async fn shutdown(&self) {
        self.pool.shutdown().await;
    }

    pub async fn list_server_views(&self, user: &User) -> Result<Vec<ServerView>> {
        let servers = self.store.list_servers().await?;
        let mut views = Vec::new();

        for server in servers {
            if !user_can_access(user, server.access_mode, &server.allowed_groups) {
                continue;
            }
            let owner = CredOwner::for_server(&server, user.id);
            let (status, expires_at, last_error) = if !server.enabled {
                (ConnectionStatus::Disabled, None, None)
            } else if server.auth_type == AuthType::None {
                (ConnectionStatus::Connected, None, None)
            } else {
                match self.store.get_credential_meta(server.id, owner).await? {
                    Some(meta) => {
                        let st = if meta.last_error.is_some() {
                            ConnectionStatus::Error
                        } else if meta.expires_at.is_some_and(|e| {
                            e <= chrono::Utc::now() + chrono::Duration::minutes(10)
                        }) {
                            ConnectionStatus::Expiring
                        } else {
                            ConnectionStatus::Connected
                        };
                        (st, meta.expires_at, meta.last_error)
                    }
                    None => {
                        if server.auth_type == AuthType::Oauth
                            && let Some(prov) = server.oauth_provider.as_deref()
                            && let Some(pmeta) =
                                self.store.get_provider_credential_meta(prov, owner).await?
                            && mcps_auth::upstream::provider_token_covers_server(
                                &server,
                                pmeta.scopes.as_deref(),
                            )
                        {
                            let st = if pmeta.last_error.is_some() {
                                ConnectionStatus::Error
                            } else if pmeta.expires_at.is_some_and(|e| {
                                e <= chrono::Utc::now() + chrono::Duration::minutes(10)
                            }) {
                                ConnectionStatus::Expiring
                            } else {
                                ConnectionStatus::Connected
                            };
                            (st, pmeta.expires_at, pmeta.last_error)
                        } else {
                            (ConnectionStatus::NeedsLogin, None, None)
                        }
                    }
                }
            };

            let tool_count = self
                .store
                .get_catalog_for_user(server.id, user.id)
                .await?
                .map_or(0, |c| c.tools.len());

            views.push(ServerView {
                server,
                status,
                tool_count,
                expires_at,
                last_error,
            });
        }

        Ok(views)
    }

    pub async fn refresh_server_catalog(&self, user: &User, server: &Server) -> Result<usize> {
        let owner = CredOwner::for_server(server, user.id);
        let tools_res = self
            .pool
            .rpc(
                &self.store,
                &self.vault,
                &self.http,
                &self.refresh,
                server,
                owner,
                "tools/list",
                json!({}),
            )
            .await?;
        let tools = parse_tools_list(&tools_res);

        let resources = self
            .pool
            .rpc(
                &self.store,
                &self.vault,
                &self.http,
                &self.refresh,
                server,
                owner,
                "resources/list",
                json!({}),
            )
            .await
            .ok()
            .and_then(|v| v.get("resources").and_then(Value::as_array).cloned())
            .unwrap_or_default();

        let prompts = self
            .pool
            .rpc(
                &self.store,
                &self.vault,
                &self.http,
                &self.refresh,
                server,
                owner,
                "prompts/list",
                json!({}),
            )
            .await
            .ok()
            .and_then(|v| v.get("prompts").and_then(Value::as_array).cloned())
            .unwrap_or_default();

        let scope_key = owner.aad_label();
        self.store
            .upsert_catalog(server.id, &scope_key, &tools, &resources, &prompts)
            .await?;

        self.store
            .set_credential_error(server.id, owner, None)
            .await
            .ok();
        if let Some(prov) = server.oauth_provider.as_deref() {
            self.store
                .set_provider_credential_error(prov, owner, None)
                .await
                .ok();
        }

        self.events.publish(GatewayEvent::ServerUpdated {
            server_id: server.id,
            slug: server.slug.clone(),
        });

        Ok(tools.len())
    }

    pub async fn list_visible_tools(&self, user: &User) -> Result<Vec<VisibleTool>> {
        let servers = self.store.list_servers().await?;
        let mut out = Vec::new();
        for server in servers {
            if !server.enabled || !user_can_access(user, server.access_mode, &server.allowed_groups)
            {
                continue;
            }
            let disabled = self.store.list_disabled_tools(server.id).await?;
            let Some(catalog) = self.store.get_catalog_for_user(server.id, user.id).await? else {
                continue;
            };
            for tool in catalog.tools {
                let enabled = !disabled.iter().any(|d| d == &tool.name);
                out.push(VisibleTool {
                    server_id: server.id,
                    server_slug: server.slug.clone(),
                    enabled,
                    tool,
                });
            }
        }
        Ok(out)
    }

    pub async fn list_visible_resources(&self, user: &User) -> Result<Vec<Value>> {
        let servers = self.store.list_servers().await?;
        let mut out = Vec::new();
        for server in servers {
            if !server.enabled || !user_can_access(user, server.access_mode, &server.allowed_groups)
            {
                continue;
            }
            let Some(catalog) = self.store.get_catalog_for_user(server.id, user.id).await? else {
                continue;
            };
            for mut res in catalog.resources {
                if let Some(orig) = res
                    .get("uri")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    && let Some(obj) = res.as_object_mut()
                {
                    obj.insert(
                        "uri".to_owned(),
                        Value::String(format!("mcps://{}/{orig}", server.slug)),
                    );
                    out.push(res);
                }
            }
        }
        Ok(out)
    }

    pub async fn list_visible_prompts(&self, user: &User) -> Result<Vec<Value>> {
        let servers = self.store.list_servers().await?;
        let mut out = Vec::new();
        for server in servers {
            if !server.enabled || !user_can_access(user, server.access_mode, &server.allowed_groups)
            {
                continue;
            }
            let Some(catalog) = self.store.get_catalog_for_user(server.id, user.id).await? else {
                continue;
            };
            for mut prompt in catalog.prompts {
                if let Some(orig) = prompt
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    && let Some(obj) = prompt.as_object_mut()
                {
                    obj.insert(
                        "name".to_owned(),
                        Value::String(format!("{}:{orig}", server.slug)),
                    );
                    out.push(prompt);
                }
            }
        }
        Ok(out)
    }

    pub async fn read_upstream_resource(
        &self,
        user: &User,
        server_slug: &str,
        orig_uri: &str,
    ) -> Result<Value> {
        let server = self.resolve_accessible_server(user, server_slug).await?;
        let owner = CredOwner::for_server(&server, user.id);
        self.pool
            .rpc(
                &self.store,
                &self.vault,
                &self.http,
                &self.refresh,
                &server,
                owner,
                "resources/read",
                json!({ "uri": orig_uri }),
            )
            .await
    }

    pub async fn get_upstream_prompt(
        &self,
        user: &User,
        server_slug: &str,
        prompt_name: &str,
        arguments: Value,
    ) -> Result<Value> {
        let server = self.resolve_accessible_server(user, server_slug).await?;
        let owner = CredOwner::for_server(&server, user.id);
        self.pool
            .rpc(
                &self.store,
                &self.vault,
                &self.http,
                &self.refresh,
                &server,
                owner,
                "prompts/get",
                json!({ "name": prompt_name, "arguments": arguments }),
            )
            .await
    }

    pub async fn list_visible_skill_files(&self, user: &User) -> Result<Vec<SkillFile>> {
        let sources = self.store.list_skill_sources().await?;
        let allowed_ids: Vec<Uuid> = sources
            .into_iter()
            .filter(|s| s.enabled && user_can_access(user, s.access_mode, &s.allowed_groups))
            .map(|s| s.id)
            .collect();
        Ok(self.store.list_skill_files(&allowed_ids).await?)
    }

    pub async fn sync_skill_source(&self, slug: &str) -> Result<usize> {
        let source = self
            .store
            .get_skill_source_by_slug(slug)
            .await?
            .ok_or_else(|| GatewayError::NotFound(slug.to_owned()))?;
        let count = skills::sync_git_source(&self.store, &self.vault, &source).await?;
        self.events.publish(GatewayEvent::SkillsSynced {
            source_id: source.id,
            slug: source.slug,
        });
        Ok(count)
    }

    pub async fn call_tool(
        &self,
        user: &User,
        agent_name: &str,
        server_slug: &str,
        tool_name: &str,
        arguments: Value,
        trace_id: Option<String>,
    ) -> Result<Value> {
        let started = Instant::now();
        let server = self.resolve_accessible_server(user, server_slug).await?;

        if !self.store.is_tool_enabled(server.id, tool_name).await? {
            let err_msg = format!("tool '{server_slug}__{tool_name}' is disabled");
            self.log_activity(
                user,
                agent_name,
                server_slug,
                tool_name,
                ActivityStatus::Denied,
                started,
                None,
                Some(&arguments),
                Some(&err_msg),
                trace_id,
            )
            .await;
            return Err(GatewayError::Denied(err_msg));
        }

        let is_destructive = self
            .store
            .get_catalog_for_user(server.id, user.id)
            .await?
            .and_then(|c| c.tools.into_iter().find(|t| t.name == tool_name))
            .is_some_and(|t| t.destructive_hint);

        let rules = self.store.list_rules().await?;
        let decision = evaluate_rules(&rules, user, server_slug, tool_name, is_destructive)?;
        let args_hash = canonical_json_hash(&arguments);

        let mut used_approval: Option<Uuid> = None;
        if decision.action != RuleAction::Allow {
            if let Some(approved_id) = self
                .store
                .find_and_consume_approved(user.id, server.id, tool_name, &args_hash)
                .await?
            {
                used_approval = Some(approved_id);
            } else {
                match decision.action {
                    RuleAction::Deny => {
                        let reason = decision
                            .note
                            .unwrap_or_else(|| "blocked by policy rule".to_owned());
                        self.log_activity(
                            user,
                            agent_name,
                            server_slug,
                            tool_name,
                            ActivityStatus::Denied,
                            started,
                            None,
                            Some(&arguments),
                            Some(&reason),
                            trace_id,
                        )
                        .await;
                        return Err(GatewayError::Denied(reason));
                    }
                    RuleAction::Ask => {
                        let approval = self
                            .store
                            .create_approval(CreateApprovalInput {
                                requester_id: user.id,
                                agent_name: agent_name.to_owned(),
                                server_id: server.id,
                                tool_name: tool_name.to_owned(),
                                args_hash: Some(args_hash.clone()),
                                args_preview: Some(redact_value(&arguments)),
                                reason: decision.note.unwrap_or_default(),
                                ttl_seconds: 600,
                            })
                            .await?;

                        let rx = self.approvals.register_waiter(approval.id).await;
                        self.events
                            .publish(GatewayEvent::ApprovalRequested(approval.clone()));
                        self.approvals
                            .dispatch_webhook(&self.store, &self.http, &self.public_url, &approval)
                            .await;

                        match self
                            .approvals
                            .wait_with_timeout(approval.id, rx, self.approval_wait)
                            .await
                        {
                            ApprovalOutcome::Approved { approval_id } => {
                                self.store
                                    .find_and_consume_approved(
                                        user.id, server.id, tool_name, &args_hash,
                                    )
                                    .await
                                    .ok();
                                used_approval = Some(approval_id);
                            }
                            ApprovalOutcome::Denied { note } => {
                                let msg = note.unwrap_or_else(|| "denied by approver".to_owned());
                                self.log_activity(
                                    user,
                                    agent_name,
                                    server_slug,
                                    tool_name,
                                    ActivityStatus::Denied,
                                    started,
                                    Some(approval.id),
                                    Some(&arguments),
                                    Some(&msg),
                                    trace_id,
                                )
                                .await;
                                return Err(GatewayError::Denied(msg));
                            }
                            ApprovalOutcome::Pending => {
                                self.log_activity(
                                    user,
                                    agent_name,
                                    server_slug,
                                    tool_name,
                                    ActivityStatus::PendingApproval,
                                    started,
                                    Some(approval.id),
                                    Some(&arguments),
                                    Some("waiting for approval"),
                                    trace_id,
                                )
                                .await;
                                return Err(GatewayError::PendingApproval {
                                    approval_id: approval.id,
                                });
                            }
                        }
                    }
                    RuleAction::Allow => {}
                }
            }
        }

        let owner = CredOwner::for_server(&server, user.id);
        let rpc_result = self
            .pool
            .rpc(
                &self.store,
                &self.vault,
                &self.http,
                &self.refresh,
                &server,
                owner,
                "tools/call",
                json!({
                    "name": tool_name,
                    "arguments": arguments,
                }),
            )
            .await;

        match rpc_result {
            Ok(val) => {
                self.log_activity(
                    user,
                    agent_name,
                    server_slug,
                    tool_name,
                    ActivityStatus::Ok,
                    started,
                    used_approval,
                    Some(&arguments),
                    None,
                    trace_id,
                )
                .await;
                Ok(val)
            }
            Err(err) => {
                let status = match &err {
                    GatewayError::AuthRequired { .. } => ActivityStatus::AuthRequired,
                    GatewayError::Timeout => ActivityStatus::Timeout,
                    GatewayError::Store(_)
                    | GatewayError::Core(_)
                    | GatewayError::Auth(_)
                    | GatewayError::Json(_)
                    | GatewayError::BadRequest(_)
                    | GatewayError::NotFound(_)
                    | GatewayError::Denied(_)
                    | GatewayError::PendingApproval { .. }
                    | GatewayError::Upstream(_) => ActivityStatus::Error,
                };
                let msg = err.to_string();
                self.log_activity(
                    user,
                    agent_name,
                    server_slug,
                    tool_name,
                    status,
                    started,
                    used_approval,
                    Some(&arguments),
                    Some(&msg),
                    trace_id,
                )
                .await;
                Err(err)
            }
        }
    }

    pub async fn decide_approval(
        &self,
        actor: &User,
        approval_id: Uuid,
        approved: bool,
        grant_minutes: Option<i64>,
        note: Option<&str>,
    ) -> Result<Approval> {
        let existing = self
            .store
            .get_approval(approval_id)
            .await?
            .ok_or_else(|| GatewayError::NotFound(approval_id.to_string()))?;

        if actor.role != Role::Admin && actor.id != existing.requester_id {
            return Err(GatewayError::Denied(
                "not authorized to decide this approval".to_owned(),
            ));
        }
        if actor.role != Role::Admin && existing.args_hash.is_none() {
            return Err(GatewayError::Denied(
                "admin required to approve timed access grants".to_owned(),
            ));
        }

        let decided = self
            .store
            .decide_approval(approval_id, actor.id, approved, grant_minutes, note)
            .await?;
        self.approvals.notify_decided(&decided).await;
        self.events
            .publish(GatewayEvent::ApprovalDecided(decided.clone()));
        Ok(decided)
    }

    async fn resolve_accessible_server(&self, user: &User, slug: &str) -> Result<Server> {
        let server = self
            .store
            .get_server_by_slug(slug)
            .await?
            .ok_or_else(|| GatewayError::NotFound(slug.to_owned()))?;
        if !server.enabled {
            return Err(GatewayError::Denied(format!("server '{slug}' is disabled")));
        }
        if !user_can_access(user, server.access_mode, &server.allowed_groups) {
            return Err(GatewayError::Denied(format!(
                "access denied to server '{slug}'"
            )));
        }
        Ok(server)
    }

    #[expect(clippy::too_many_arguments, reason = "internal audit logging helper")]
    async fn log_activity(
        &self,
        user: &User,
        agent_name: &str,
        server_slug: &str,
        tool_name: &str,
        status: ActivityStatus,
        started: Instant,
        approval_id: Option<Uuid>,
        args: Option<&Value>,
        error_message: Option<&str>,
        trace_id: Option<String>,
    ) {
        let duration_ms = i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX);
        if let Ok(record) = self
            .store
            .record_activity(RecordActivityInput {
                user_id: Some(user.id),
                user_email: Some(user.email.clone()),
                agent_name: agent_name.to_owned(),
                server_slug: server_slug.to_owned(),
                tool_name: tool_name.to_owned(),
                status,
                duration_ms,
                approval_id,
                args: args.cloned(),
                error_message: error_message.map(ToOwned::to_owned),
                trace_id,
            })
            .await
        {
            self.events.publish(GatewayEvent::ActivityLogged(record));
        }
    }
}
