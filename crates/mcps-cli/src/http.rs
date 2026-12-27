pub(crate) mod api;
pub(crate) mod assets;
pub(crate) mod auth;
pub(crate) mod directory;
pub(crate) mod sse;

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, patch, post, put},
};
use futures_util::Stream;
use mcps_auth::{downstream::verify_mcp_bearer, oidc::OidcProvider, provider::IdentityProvider};
use mcps_gateway::{
    Gateway, GatewayError,
    downstream::{handle_mcp_request, new_session_id},
    events::GatewayEvent,
};
use serde_json::{Value, json};
use tokio_stream::{StreamExt, wrappers::BroadcastStream};
use tower_http::trace::TraceLayer;

use crate::telemetry::current_trace_id;

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) gateway: Arc<Gateway>,
    pub(crate) identity_provider: Arc<dyn IdentityProvider>,
    pub(crate) oidc_provider: Option<Arc<OidcProvider>>,
    pub(crate) directory: directory::DirectoryState,
    pub(crate) admin_emails: Vec<String>,
    pub(crate) allow_stdio: bool,
}

#[derive(Debug)]
pub(crate) enum ApiError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m),
            Self::Forbidden(m) => (StatusCode::FORBIDDEN, m),
            Self::NotFound(m) => (StatusCode::NOT_FOUND, m),
            Self::Conflict(m) => (StatusCode::CONFLICT, m),
            Self::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, m),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

impl From<mcps_store::StoreError> for ApiError {
    fn from(err: mcps_store::StoreError) -> Self {
        match err {
            mcps_store::StoreError::NotFound(m) => Self::NotFound(m),
            mcps_store::StoreError::Conflict(m) => Self::Conflict(m),
            mcps_store::StoreError::InvalidData(m) => Self::BadRequest(m),
            mcps_store::StoreError::Sqlx(_)
            | mcps_store::StoreError::Migrate(_)
            | mcps_store::StoreError::Core(_)
            | mcps_store::StoreError::Json(_) => Self::Internal(err.to_string()),
        }
    }
}

impl From<mcps_auth::AuthError> for ApiError {
    fn from(err: mcps_auth::AuthError) -> Self {
        match err {
            mcps_auth::AuthError::Unauthorized(m) => Self::Unauthorized(m),
            mcps_auth::AuthError::Forbidden(m) => Self::Forbidden(m),
            mcps_auth::AuthError::BadRequest(m) => Self::BadRequest(m),
            mcps_auth::AuthError::UpstreamOAuth(_)
            | mcps_auth::AuthError::ManualClientRequired
            | mcps_auth::AuthError::Http(_)
            | mcps_auth::AuthError::Store(_)
            | mcps_auth::AuthError::Core(_)
            | mcps_auth::AuthError::Json(_)
            | mcps_auth::AuthError::Url(_) => Self::Internal(err.to_string()),
        }
    }
}

impl From<GatewayError> for ApiError {
    fn from(err: GatewayError) -> Self {
        match err {
            GatewayError::BadRequest(m) => Self::BadRequest(m),
            GatewayError::NotFound(m) => Self::NotFound(m),
            GatewayError::Denied(m) => Self::Forbidden(m),
            GatewayError::AuthRequired { server_slug } => {
                Self::Unauthorized(format!("server '{server_slug}' requires sign-in"))
            }
            GatewayError::PendingApproval { approval_id } => {
                Self::Conflict(format!("approval pending: {approval_id}"))
            }
            GatewayError::Store(_)
            | GatewayError::Core(_)
            | GatewayError::Auth(_)
            | GatewayError::Json(_)
            | GatewayError::Timeout
            | GatewayError::Upstream(_) => Self::Internal(err.to_string()),
        }
    }
}

pub(crate) fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/mcp", post(mcp_post).get(mcp_get).delete(mcp_delete))
        .route(
            "/.well-known/oauth-protected-resource",
            get(auth::well_known_protected_resource),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(auth::well_known_protected_resource),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(auth::well_known_auth_server),
        )
        .route(
            "/.well-known/oauth-client.json",
            get(auth::well_known_oauth_client),
        )
        .route("/auth/mcp/register", post(auth::mcp_dcr_register))
        .route(
            "/auth/mcp/authorize",
            get(auth::mcp_authorize_get).post(auth::mcp_authorize_approve),
        )
        .route("/auth/mcp/token", post(auth::mcp_token_exchange))
        .route(
            "/auth/upstream/{slug}/start",
            get(auth::upstream_oauth_start),
        )
        .route(
            "/auth/upstream/suite/start",
            get(auth::upstream_suite_oauth_start),
        )
        .route(
            "/auth/upstream/callback",
            get(auth::upstream_oauth_callback),
        )
        .route("/auth/oidc/login", get(auth::oidc_login))
        .route("/auth/oidc/callback", get(auth::oidc_callback))
        .route("/auth/oidc/logout", post(auth::oidc_logout))
        .route("/api/v1/me", get(api::get_me))
        .route("/api/v1/directory", get(directory::get_directory))
        .route(
            "/api/v1/directory/registry",
            get(directory::search_registry),
        )
        .route("/api/v1/events", get(sse::events_stream))
        .route(
            "/api/v1/servers",
            get(api::list_servers).post(api::create_server),
        )
        .route(
            "/api/v1/servers/{slug}",
            patch(api::update_server).delete(api::delete_server),
        )
        .route("/api/v1/servers/{slug}/refresh", post(api::refresh_server))
        .route("/api/v1/servers/{slug}/secret", put(api::set_server_secret))
        .route(
            "/api/v1/servers/{slug}/credential",
            delete(api::delete_server_credential),
        )
        .route("/api/v1/servers/{slug}/stderr", get(api::get_server_stderr))
        .route("/api/v1/tools", get(api::list_tools))
        .route(
            "/api/v1/servers/{slug}/tools/{tool_name}",
            patch(api::toggle_tool),
        )
        .route("/api/v1/playground/call", post(api::playground_call))
        .route(
            "/api/v1/skills",
            get(api::list_skills).post(api::create_skill_source),
        )
        .route("/api/v1/skills/{slug}/sync", post(api::sync_skill_source))
        .route("/api/v1/skills/{slug}", delete(api::delete_skill_source))
        .route("/api/v1/rules", get(api::list_rules).post(api::create_rule))
        .route("/api/v1/rules/{id}", delete(api::delete_rule))
        .route(
            "/api/v1/approvals",
            get(api::list_approvals).post(api::request_access),
        )
        .route("/api/v1/approvals/{id}/decide", post(api::decide_approval))
        .route("/api/v1/activity", get(api::list_activity))
        .route("/api/v1/users", get(api::list_users))
        .route("/api/v1/users/{id}", patch(api::update_user))
        .route("/api/v1/keys", get(api::list_keys).post(api::create_key))
        .route("/api/v1/keys/{id}", delete(api::revoke_key))
        .route("/api/v1/agents/{id}", delete(api::revoke_agent_session))
        .route("/api/v1/oauth-providers", get(api::list_oauth_providers))
        .route(
            "/api/v1/oauth-providers/{slug}",
            put(api::upsert_oauth_provider).delete(api::delete_oauth_provider),
        )
        .route("/api/v1/directory/suites/install", post(api::install_suite))
        .route(
            "/api/v1/webhook",
            get(api::get_webhook).put(api::set_webhook),
        )
        .fallback(assets::serve_web)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn healthz(State(state): State<AppState>) -> impl IntoResponse {
    match state.gateway.store().ping().await {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") })),
        ),
        Err(e) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn authenticate_mcp(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<mcps_auth::downstream::AuthenticatedAgent, Response> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.strip_prefix("Bearer ")
                .or_else(|| s.strip_prefix("bearer "))
        })
        .map(str::trim);

    let resource_meta = format!(
        "{}/.well-known/oauth-protected-resource/mcp",
        state.gateway.public_url().trim_end_matches('/')
    );
    let challenge = format!("Bearer resource_metadata=\"{resource_meta}\"");

    let Some(token) = bearer else {
        return Err((
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, challenge)],
            Json(json!({ "error": "missing bearer token" })),
        )
            .into_response());
    };

    match verify_mcp_bearer(state.gateway.store(), token).await {
        Ok(agent) => Ok(agent),
        Err(err) => Err((
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, challenge)],
            Json(json!({ "error": err.to_string() })),
        )
            .into_response()),
    }
}

async fn mcp_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let agent = match authenticate_mcp(&state, &headers).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    let session_id = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map_or_else(new_session_id, ToOwned::to_owned);

    let trace_id = current_trace_id();
    let reply = handle_mcp_request(&state.gateway, &agent, &payload, trace_id).await;

    match reply {
        Some(body) => {
            (StatusCode::OK, [("mcp-session-id", session_id)], Json(body)).into_response()
        }
        None => (StatusCode::ACCEPTED, [("mcp-session-id", session_id)]).into_response(),
    }
}

async fn mcp_get(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Response> {
    let _agent = authenticate_mcp(&state, &headers).await?;
    let rx = state.gateway.events().subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(GatewayEvent::ServerUpdated { .. } | GatewayEvent::SkillsSynced { .. }) => {
            let notif = json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed"
            });
            Some(Ok(Event::default()
                .event("message")
                .data(notif.to_string())))
        }
        _ => None,
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20))))
}

async fn mcp_delete(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(resp) = authenticate_mcp(&state, &headers).await {
        return resp;
    }
    StatusCode::NO_CONTENT.into_response()
}
