use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use mcps_core::{
    policy::user_can_access,
    types::{
        AccessMode, ActivityStatus, ApproverRole, AuthScope, AuthType, CredOwner,
        CredentialPayload, OAuthServerConfig, Role, RuleAction, SkillSourceType, TransportKind,
    },
};
use mcps_gateway::events::GatewayEvent;
use mcps_store::{
    activity::ActivityFilter,
    providers::UpsertOAuthProviderInput,
    rules::{CreateApprovalInput, CreateRuleInput},
    servers::{CreateServerInput, UpdateServerInput},
    skills::CreateSkillSourceInput,
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    http::{
        ApiError, AppState,
        auth::{AdminUser, AuthUser},
    },
    telemetry::current_trace_id,
};

pub(crate) async fn get_me(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> impl IntoResponse {
    Json(json!({
        "user": user,
        "auth_mode": state.identity_provider.mode().as_str(),
        "public_url": state.gateway.public_url(),
        "mcp_url": format!("{}/mcp", state.gateway.public_url().trim_end_matches('/')),
        "allow_stdio": state.allow_stdio,
    }))
}

pub(crate) async fn list_servers(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    let mut views = state.gateway.list_server_views(&user).await?;
    for view in &mut views {
        view.server.oauth_config.client_secret = None;
    }
    Ok(Json(json!({ "servers": views })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateServerBody {
    pub slug: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub transport: Option<TransportKind>,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub cwd: Option<String>,
    pub env_keys: Option<Vec<String>>,
    pub auth_type: Option<AuthType>,
    pub auth_scope: Option<AuthScope>,
    pub oauth_config: Option<OAuthServerConfig>,
    pub oauth_provider: Option<String>,
    pub extra_headers: Option<BTreeMap<String, String>>,
    pub builtin_kind: Option<String>,
    pub builtin_config: Option<Value>,
    pub oauth_env_var: Option<String>,
    pub access_mode: Option<AccessMode>,
    pub allowed_groups: Option<Vec<String>>,
    pub timeout_ms: Option<i32>,
}

pub(crate) async fn create_server(
    State(state): State<AppState>,
    AdminUser(user): AdminUser,
    Json(body): Json<CreateServerBody>,
) -> Result<impl IntoResponse, ApiError> {
    let transport = body.transport.unwrap_or_else(|| {
        if body.builtin_kind.is_some() {
            TransportKind::Builtin
        } else if body.command.is_some() && body.url.is_none() {
            TransportKind::Stdio
        } else {
            TransportKind::Http
        }
    });
    let auth_type = body.auth_type.unwrap_or(match transport {
        TransportKind::Http => AuthType::Oauth,
        TransportKind::Stdio | TransportKind::Builtin => AuthType::None,
    });
    let auth_scope = body.auth_scope.unwrap_or(match auth_type {
        AuthType::Oauth => AuthScope::Personal,
        AuthType::Header | AuthType::None => AuthScope::Shared,
    });
    let display_name = body
        .display_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| body.slug.clone());

    let mut server = state
        .gateway
        .store()
        .create_server(
            state.gateway.vault(),
            CreateServerInput {
                slug: body.slug,
                display_name,
                description: body.description.unwrap_or_default(),
                transport,
                url: body.url,
                command: body.command,
                args: body.args.unwrap_or_default(),
                cwd: body.cwd,
                env_keys: body.env_keys.unwrap_or_default(),
                auth_type,
                auth_scope,
                oauth_config: body.oauth_config.unwrap_or_default(),
                oauth_provider: body
                    .oauth_provider
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                extra_headers: body.extra_headers.unwrap_or_default(),
                builtin_kind: body
                    .builtin_kind
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                builtin_config: body.builtin_config.unwrap_or_else(|| json!({})),
                oauth_env_var: body
                    .oauth_env_var
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                access_mode: body.access_mode.unwrap_or(AccessMode::Everyone),
                allowed_groups: body.allowed_groups.unwrap_or_default(),
                enabled: true,
                timeout_ms: body.timeout_ms.unwrap_or(30_000),
            },
        )
        .await?;

    if server.auth_type == AuthType::None || server.transport == TransportKind::Builtin {
        state
            .gateway
            .refresh_server_catalog(&user, &server)
            .await
            .ok();
    }

    state.gateway.events().publish(GatewayEvent::ServerUpdated {
        server_id: server.id,
        slug: server.slug.clone(),
    });

    server.oauth_config.client_secret = None;
    Ok((StatusCode::CREATED, Json(json!({ "server": server }))))
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpdateServerBody {
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub cwd: Option<String>,
    pub env_keys: Option<Vec<String>>,
    pub auth_type: Option<AuthType>,
    pub auth_scope: Option<AuthScope>,
    pub oauth_config: Option<OAuthServerConfig>,
    pub oauth_provider: Option<String>,
    pub extra_headers: Option<BTreeMap<String, String>>,
    pub builtin_kind: Option<String>,
    pub builtin_config: Option<Value>,
    pub oauth_env_var: Option<String>,
    pub access_mode: Option<AccessMode>,
    pub allowed_groups: Option<Vec<String>>,
    pub enabled: Option<bool>,
    pub timeout_ms: Option<i32>,
}

pub(crate) async fn update_server(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
    Json(body): Json<UpdateServerBody>,
) -> Result<impl IntoResponse, ApiError> {
    let merged_oauth = match body.oauth_config {
        Some(mut incoming) => {
            if incoming
                .client_secret
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
                && let Some(existing) = state.gateway.store().get_server_by_slug(&slug).await?
            {
                incoming.client_secret = existing.oauth_config.client_secret;
            }
            Some(incoming)
        }
        None => None,
    };

    let mut server = state
        .gateway
        .store()
        .update_server(
            state.gateway.vault(),
            &slug,
            UpdateServerInput {
                display_name: body.display_name,
                description: body.description,
                url: body.url.map(Some),
                command: body.command.map(Some),
                args: body.args,
                cwd: body.cwd.map(Some),
                env_keys: body.env_keys,
                auth_type: body.auth_type,
                auth_scope: body.auth_scope,
                oauth_config: merged_oauth,
                oauth_provider: body
                    .oauth_provider
                    .map(|s| (!s.trim().is_empty()).then(|| s.trim().to_owned())),
                extra_headers: body.extra_headers,
                builtin_kind: body
                    .builtin_kind
                    .map(|s| (!s.trim().is_empty()).then(|| s.trim().to_owned())),
                builtin_config: body.builtin_config,
                oauth_env_var: body
                    .oauth_env_var
                    .map(|s| (!s.trim().is_empty()).then(|| s.trim().to_owned())),
                access_mode: body.access_mode,
                allowed_groups: body.allowed_groups,
                enabled: body.enabled,
                timeout_ms: body.timeout_ms,
            },
        )
        .await?;

    state.gateway.pool().invalidate_server(server.id).await;
    state.gateway.events().publish(GatewayEvent::ServerUpdated {
        server_id: server.id,
        slug: server.slug.clone(),
    });

    server.oauth_config.client_secret = None;
    Ok(Json(json!({ "server": server })))
}

pub(crate) async fn delete_server(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    if let Some(existing) = state.gateway.store().get_server_by_slug(&slug).await? {
        state.gateway.pool().invalidate_server(existing.id).await;
    }
    let deleted = state.gateway.store().delete_server(&slug).await?;
    if !deleted {
        return Err(ApiError::NotFound(slug));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn refresh_server(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&slug)
        .await?
        .ok_or(ApiError::NotFound(slug))?;
    if !user_can_access(&user, server.access_mode, &server.allowed_groups) {
        return Err(ApiError::Forbidden("access denied".to_owned()));
    }
    let count = state.gateway.refresh_server_catalog(&user, &server).await?;
    Ok(Json(json!({ "tool_count": count })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct SetSecretBody {
    pub headers: BTreeMap<String, String>,
}

pub(crate) async fn set_server_secret(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(slug): Path<String>,
    Json(body): Json<SetSecretBody>,
) -> Result<impl IntoResponse, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&slug)
        .await?
        .ok_or(ApiError::NotFound(slug))?;
    if server.auth_scope == AuthScope::Shared && user.role != Role::Admin {
        return Err(ApiError::Forbidden(
            "admin required to update shared credential".to_owned(),
        ));
    }
    let owner = CredOwner::for_server(&server, user.id);
    state
        .gateway
        .store()
        .upsert_credential(
            state.gateway.vault(),
            server.id,
            owner,
            &CredentialPayload::Header {
                headers: body.headers,
            },
        )
        .await?;
    state.gateway.pool().invalidate_server(server.id).await;
    state
        .gateway
        .refresh_server_catalog(&user, &server)
        .await
        .ok();
    Ok(Json(json!({ "ok": true })))
}

pub(crate) async fn delete_server_credential(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&slug)
        .await?
        .ok_or(ApiError::NotFound(slug))?;
    if server.auth_scope == AuthScope::Shared && user.role != Role::Admin {
        return Err(ApiError::Forbidden(
            "admin required to disconnect shared credential".to_owned(),
        ));
    }
    let owner = CredOwner::for_server(&server, user.id);
    state
        .gateway
        .store()
        .delete_credential(server.id, owner)
        .await?;
    state.gateway.pool().invalidate_server(server.id).await;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn get_server_stderr(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&slug)
        .await?
        .ok_or(ApiError::NotFound(slug))?;
    let lines = state.gateway.pool().stderr_lines(server.id).await;
    Ok(Json(json!({ "lines": lines })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct ToolsQuery {
    pub q: Option<String>,
    pub server: Option<String>,
}

pub(crate) async fn list_tools(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(query): Query<ToolsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let q_lower = query.q.as_deref().map(str::to_ascii_lowercase);
    let tools: Vec<_> = state
        .gateway
        .list_visible_tools(&user)
        .await?
        .into_iter()
        .filter(|entry| {
            if let Some(srv) = &query.server
                && &entry.server_slug != srv
            {
                return false;
            }
            if let Some(needle) = &q_lower
                && !needle.is_empty()
            {
                let in_name = entry.tool.name.to_ascii_lowercase().contains(needle);
                let in_srv = entry.server_slug.to_ascii_lowercase().contains(needle);
                let in_desc = entry
                    .tool
                    .description
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(needle);
                return in_name || in_srv || in_desc;
            }
            true
        })
        .collect();
    Ok(Json(json!({ "tools": tools })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct ToggleToolBody {
    pub enabled: bool,
}

pub(crate) async fn toggle_tool(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path((slug, tool_name)): Path<(String, String)>,
    Json(body): Json<ToggleToolBody>,
) -> Result<impl IntoResponse, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&slug)
        .await?
        .ok_or(ApiError::NotFound(slug))?;
    state
        .gateway
        .store()
        .set_tool_enabled(server.id, &tool_name, body.enabled)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct PlaygroundCallBody {
    pub server: String,
    pub tool: String,
    pub arguments: Option<Value>,
}

pub(crate) async fn playground_call(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(body): Json<PlaygroundCallBody>,
) -> Result<impl IntoResponse, ApiError> {
    let result = state
        .gateway
        .call_tool(
            &user,
            "web-playground",
            &body.server,
            &body.tool,
            body.arguments.unwrap_or_else(|| json!({})),
            current_trace_id(),
        )
        .await?;
    Ok(Json(json!({ "result": result })))
}

pub(crate) async fn list_skills(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    let sources: Vec<_> = state
        .gateway
        .store()
        .list_skill_sources()
        .await?
        .into_iter()
        .filter(|s| user_can_access(&user, s.access_mode, &s.allowed_groups))
        .collect();
    let files = state.gateway.list_visible_skill_files(&user).await?;
    Ok(Json(json!({ "sources": sources, "files": files })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateSkillSourceBody {
    pub slug: String,
    pub repo_url: String,
    pub branch: Option<String>,
    pub auth_token: Option<String>,
    pub access_mode: Option<AccessMode>,
    pub allowed_groups: Option<Vec<String>>,
}

pub(crate) async fn create_skill_source(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Json(body): Json<CreateSkillSourceBody>,
) -> Result<impl IntoResponse, ApiError> {
    let source = state
        .gateway
        .store()
        .create_skill_source(
            state.gateway.vault(),
            CreateSkillSourceInput {
                slug: body.slug,
                source_type: SkillSourceType::Git,
                repo_url: Some(body.repo_url),
                branch: Some(body.branch.unwrap_or_else(|| "main".to_owned())),
                server_id: None,
                auth_token: body.auth_token,
                access_mode: body.access_mode.unwrap_or(AccessMode::Everyone),
                allowed_groups: body.allowed_groups.unwrap_or_default(),
            },
        )
        .await?;
    let synced = state.gateway.sync_skill_source(&source.slug).await.ok();
    let updated = state
        .gateway
        .store()
        .get_skill_source_by_id(source.id)
        .await?
        .unwrap_or(source);
    Ok((
        StatusCode::CREATED,
        Json(json!({ "source": updated, "file_count": synced.unwrap_or(0) })),
    ))
}

pub(crate) async fn sync_skill_source(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let count = state.gateway.sync_skill_source(&slug).await?;
    Ok(Json(json!({ "file_count": count })))
}

pub(crate) async fn delete_skill_source(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let deleted = state.gateway.store().delete_skill_source(&slug).await?;
    if !deleted {
        return Err(ApiError::NotFound(slug));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn list_rules(
    State(state): State<AppState>,
    AuthUser(_user): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    let rules = state.gateway.store().list_rules().await?;
    Ok(Json(json!({ "rules": rules })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateRuleBody {
    pub target_role: Option<String>,
    pub target_group: Option<String>,
    pub server_glob: String,
    pub tool_glob: String,
    pub destructive_only: Option<bool>,
    pub action: RuleAction,
    pub approver_role: Option<ApproverRole>,
    pub note: Option<String>,
}

pub(crate) async fn create_rule(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Json(body): Json<CreateRuleBody>,
) -> Result<impl IntoResponse, ApiError> {
    let rule = state
        .gateway
        .store()
        .create_rule(CreateRuleInput {
            target_role: body.target_role.unwrap_or_else(|| "*".to_owned()),
            target_group: body.target_group.filter(|s| !s.trim().is_empty()),
            server_glob: body.server_glob,
            tool_glob: body.tool_glob,
            destructive_only: body.destructive_only.unwrap_or(false),
            action: body.action,
            approver_role: body.approver_role.unwrap_or(ApproverRole::SelfOrAdmin),
            note: body.note.unwrap_or_default(),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "rule": rule }))))
}

pub(crate) async fn delete_rule(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let deleted = state.gateway.store().delete_rule(id).await?;
    if !deleted {
        return Err(ApiError::NotFound(id.to_string()));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn list_approvals(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    let filter = if user.role == Role::Admin {
        None
    } else {
        Some(user.id)
    };
    let approvals = state.gateway.store().list_approvals(filter).await?;
    Ok(Json(json!({ "approvals": approvals })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct RequestAccessBody {
    pub server_slug: String,
    pub tool_name: Option<String>,
    pub reason: String,
    pub duration_minutes: Option<i64>,
}

pub(crate) async fn request_access(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(body): Json<RequestAccessBody>,
) -> Result<impl IntoResponse, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&body.server_slug)
        .await?
        .ok_or(ApiError::NotFound(body.server_slug))?;
    let ttl_seconds = body.duration_minutes.unwrap_or(30).clamp(5, 480) * 60;
    let approval = state
        .gateway
        .store()
        .create_approval(CreateApprovalInput {
            requester_id: user.id,
            agent_name: "web-request".to_owned(),
            server_id: server.id,
            tool_name: body.tool_name.unwrap_or_else(|| "*".to_owned()),
            args_hash: None,
            args_preview: None,
            reason: body.reason,
            ttl_seconds,
        })
        .await?;
    state
        .gateway
        .events()
        .publish(GatewayEvent::ApprovalRequested(approval.clone()));
    state
        .gateway
        .approvals()
        .dispatch_webhook(
            state.gateway.store(),
            state.gateway.http(),
            state.gateway.public_url(),
            &approval,
        )
        .await;
    Ok((StatusCode::CREATED, Json(json!({ "approval": approval }))))
}

#[derive(Debug, Deserialize)]
pub(crate) struct DecideApprovalBody {
    pub approved: bool,
    pub grant_minutes: Option<i64>,
    pub note: Option<String>,
}

pub(crate) async fn decide_approval(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<DecideApprovalBody>,
) -> Result<impl IntoResponse, ApiError> {
    let decided = state
        .gateway
        .decide_approval(
            &user,
            id,
            body.approved,
            body.grant_minutes,
            body.note.as_deref(),
        )
        .await?;
    Ok(Json(json!({ "approval": decided })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct ActivityQuery {
    pub server: Option<String>,
    pub status: Option<String>,
    pub limit: Option<i64>,
}

pub(crate) async fn list_activity(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(query): Query<ActivityQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let user_filter = if user.role == Role::Admin {
        None
    } else {
        Some(user.id)
    };
    let status = query.status.as_deref().and_then(ActivityStatus::parse);
    let items = state
        .gateway
        .store()
        .list_activity(ActivityFilter {
            user_id: user_filter,
            server_slug: query.server,
            status,
            limit: query.limit.unwrap_or(100),
        })
        .await?;
    Ok(Json(json!({ "activity": items })))
}

pub(crate) async fn list_users(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
) -> Result<impl IntoResponse, ApiError> {
    let users = state.gateway.store().list_users().await?;
    Ok(Json(json!({ "users": users })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpdateUserBody {
    pub role: Option<Role>,
    pub groups: Option<Vec<String>>,
    pub disabled: Option<bool>,
}

pub(crate) async fn update_user(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateUserBody>,
) -> Result<impl IntoResponse, ApiError> {
    let updated = state
        .gateway
        .store()
        .update_user(id, body.role, body.groups.as_deref(), body.disabled)
        .await?;
    Ok(Json(json!({ "user": updated })))
}

pub(crate) async fn list_keys(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    let filter = if user.role == Role::Admin {
        None
    } else {
        Some(user.id)
    };
    let keys = state.gateway.store().list_api_keys(filter).await?;
    let sessions = state.gateway.store().list_agent_sessions(filter).await?;
    Ok(Json(json!({ "keys": keys, "agents": sessions })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateKeyBody {
    pub name: String,
}

pub(crate) async fn create_key(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(body): Json<CreateKeyBody>,
) -> Result<impl IntoResponse, ApiError> {
    if body.name.trim().is_empty() {
        return Err(ApiError::BadRequest("key name is required".to_owned()));
    }
    let created = state
        .gateway
        .store()
        .create_api_key(user.id, &body.name)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "key": created.summary,
            "token": created.secret_token,
        })),
    ))
}

pub(crate) async fn revoke_key(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let filter = if user.role == Role::Admin {
        None
    } else {
        Some(user.id)
    };
    let revoked = state.gateway.store().revoke_api_key(id, filter).await?;
    if !revoked {
        return Err(ApiError::NotFound(id.to_string()));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn revoke_agent_session(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let filter = if user.role == Role::Admin {
        None
    } else {
        Some(user.id)
    };
    let revoked = state
        .gateway
        .store()
        .revoke_agent_session(id, filter)
        .await?;
    if !revoked {
        return Err(ApiError::NotFound(id.to_string()));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub(crate) struct WebhookBody {
    pub url: String,
    pub secret: Option<String>,
}

pub(crate) async fn get_webhook(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
) -> Result<impl IntoResponse, ApiError> {
    let setting = state.gateway.store().get_setting("webhook").await?;
    let url = setting
        .as_ref()
        .and_then(|v| v.get("url"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let has_secret = setting
        .as_ref()
        .and_then(|v| v.get("secret"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    Ok(Json(json!({ "url": url, "has_secret": has_secret })))
}

pub(crate) async fn set_webhook(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Json(body): Json<WebhookBody>,
) -> Result<impl IntoResponse, ApiError> {
    state
        .gateway
        .store()
        .set_setting(
            "webhook",
            &json!({
                "url": body.url.trim(),
                "secret": body.secret.unwrap_or_default(),
            }),
        )
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub(crate) async fn list_oauth_providers(
    State(state): State<AppState>,
    AuthUser(_user): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    let providers = mcps_auth::providers::list_provider_views(state.gateway.store()).await?;
    Ok(Json(json!({ "providers": providers })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpsertProviderBody {
    pub display_name: Option<String>,
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: Option<String>,
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub default_extra_auth_params: Option<BTreeMap<String, String>>,
    pub omit_resource_param: Option<bool>,
    pub token_endpoint_auth_method: Option<String>,
    pub setup_url: Option<String>,
}

pub(crate) async fn upsert_oauth_provider(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
    Json(body): Json<UpsertProviderBody>,
) -> Result<impl IntoResponse, ApiError> {
    let preset = mcps_auth::providers::find_provider_preset(&slug);
    let display_name = body
        .display_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| preset.map(|p| p.display_name.to_owned()))
        .unwrap_or_else(|| slug.clone());
    let default_extra_auth_params = body
        .default_extra_auth_params
        .unwrap_or_else(|| preset.map_or_default(mcps_auth::providers::preset_extra_params));
    let omit_resource_param = body
        .omit_resource_param
        .or_else(|| preset.map(|p| p.omit_resource_param))
        .unwrap_or(false);

    state
        .gateway
        .store()
        .upsert_oauth_provider(
            state.gateway.vault(),
            UpsertOAuthProviderInput {
                slug: slug.clone(),
                display_name,
                authorization_endpoint: body.authorization_endpoint.or_else(|| {
                    preset.and_then(|p| p.authorization_endpoint.map(ToOwned::to_owned))
                }),
                token_endpoint: body
                    .token_endpoint
                    .or_else(|| preset.and_then(|p| p.token_endpoint.map(ToOwned::to_owned))),
                issuer: body
                    .issuer
                    .or_else(|| preset.and_then(|p| p.issuer.map(ToOwned::to_owned))),
                client_id: body.client_id,
                client_secret: body.client_secret,
                default_extra_auth_params,
                omit_resource_param,
                token_endpoint_auth_method: body.token_endpoint_auth_method.or_else(|| {
                    preset.and_then(|p| p.token_endpoint_auth_method.map(ToOwned::to_owned))
                }),
                setup_url: body
                    .setup_url
                    .or_else(|| preset.map(|p| p.setup_url.to_owned())),
            },
        )
        .await?;

    let providers = mcps_auth::providers::list_provider_views(state.gateway.store()).await?;
    let updated = providers.into_iter().find(|p| p.slug == slug);
    Ok(Json(json!({ "provider": updated })))
}

pub(crate) async fn delete_oauth_provider(
    State(state): State<AppState>,
    AdminUser(_user): AdminUser,
    Path(slug): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let deleted = state.gateway.store().delete_oauth_provider(&slug).await?;
    if !deleted {
        return Err(ApiError::NotFound(slug));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub(crate) struct InstallSuiteBody {
    pub slugs: Vec<String>,
    pub auth_scope: Option<AuthScope>,
    pub read_only: Option<bool>,
    pub extra_headers: Option<BTreeMap<String, String>>,
    pub access_mode: Option<AccessMode>,
    pub allowed_groups: Option<Vec<String>>,
}

pub(crate) async fn install_suite(
    State(state): State<AppState>,
    AdminUser(user): AdminUser,
    Json(body): Json<InstallSuiteBody>,
) -> Result<impl IntoResponse, ApiError> {
    if body.slugs.is_empty() {
        return Err(ApiError::BadRequest("no servers selected".to_owned()));
    }

    let read_only = body.read_only.unwrap_or(false);
    let extra_headers = body.extra_headers.unwrap_or_default();
    let access_mode = body.access_mode.unwrap_or(AccessMode::Everyone);
    let allowed_groups = body.allowed_groups.unwrap_or_default();

    let mut added = Vec::new();
    let mut oauth_slugs = Vec::new();
    let mut oauth_provider: Option<String> = None;

    for raw_slug in &body.slugs {
        let Some(item) = crate::http::directory::find_curated(raw_slug) else {
            continue;
        };
        if item.transport == TransportKind::Stdio && !state.allow_stdio {
            continue;
        }
        if item.url_template.is_some() {
            continue;
        }

        if let Some(existing) = state.gateway.store().get_server_by_slug(&item.slug).await? {
            if existing.auth_type == AuthType::Oauth {
                oauth_slugs.push(existing.slug.clone());
                if oauth_provider.is_none() {
                    oauth_provider.clone_from(&existing.oauth_provider);
                }
            }
            continue;
        }

        let scopes =
            if read_only && let Some(ro) = item.scope_presets.iter().find(|p| p.id == "readonly") {
                ro.scopes.clone()
            } else {
                item.default_scopes.clone()
            };

        let server = state
            .gateway
            .store()
            .create_server(
                state.gateway.vault(),
                CreateServerInput {
                    slug: item.slug.clone(),
                    display_name: item.name.clone(),
                    description: item.description.clone(),
                    transport: item.transport,
                    url: if item.transport == TransportKind::Http && !item.url.is_empty() {
                        Some(item.url.clone())
                    } else {
                        None
                    },
                    command: item.command.clone(),
                    args: item.args.clone(),
                    cwd: None,
                    env_keys: Vec::new(),
                    auth_type: item.auth_type,
                    auth_scope: body.auth_scope.unwrap_or(item.auth_scope),
                    oauth_config: OAuthServerConfig {
                        scopes,
                        ..OAuthServerConfig::default()
                    },
                    oauth_provider: item.oauth_provider.clone(),
                    extra_headers: extra_headers.clone(),
                    builtin_kind: item.builtin_kind.clone(),
                    builtin_config: json!({}),
                    oauth_env_var: item.oauth_env_var.clone(),
                    access_mode,
                    allowed_groups: allowed_groups.clone(),
                    enabled: true,
                    timeout_ms: 30_000,
                },
            )
            .await?;

        if server.auth_type == AuthType::None || server.transport == TransportKind::Builtin {
            state
                .gateway
                .refresh_server_catalog(&user, &server)
                .await
                .ok();
        }
        state.gateway.events().publish(GatewayEvent::ServerUpdated {
            server_id: server.id,
            slug: server.slug.clone(),
        });

        added.push(server.slug.clone());
        if server.auth_type == AuthType::Oauth {
            oauth_slugs.push(server.slug.clone());
            if oauth_provider.is_none() {
                oauth_provider.clone_from(&server.oauth_provider);
            }
        }
    }

    let redirect_url = if !oauth_slugs.is_empty()
        && let Some(prov) = oauth_provider.as_deref()
        && mcps_auth::providers::is_provider_ready(state.gateway.store(), prov).await
    {
        let joined = oauth_slugs.join(",");
        let qs = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("servers", &joined)
            .append_pair("return_to", "/servers")
            .finish();
        Some(format!("/auth/upstream/suite/start?{qs}"))
    } else {
        None
    };

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "added": added,
            "oauth_slugs": oauth_slugs,
            "oauth_provider": oauth_provider,
            "redirect_url": redirect_url,
        })),
    ))
}
