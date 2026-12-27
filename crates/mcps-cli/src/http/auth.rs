use axum::{
    Form, Json,
    extract::{FromRequestParts, Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
};
use mcps_auth::{
    downstream::{
        DcrRequest, TokenExchangeRequest, auth_server_metadata, exchange_token,
        protected_resource_metadata, register_client, resolve_downstream_client,
        validate_redirect_uri_for_client,
    },
    local::verify_local_csrf,
    oidc::SESSION_COOKIE_NAME,
    provider::AuthMode,
    upstream::{
        client_metadata_document, finish_upstream_oauth, start_suite_oauth, start_upstream_oauth,
    },
};
use mcps_core::types::{Role, User};
use serde::Deserialize;
use serde_json::json;

use crate::http::{ApiError, AppState};

pub(crate) struct AuthUser(pub(crate) User);

pub(crate) struct AdminUser(pub(crate) User);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = resolve_human_user(state, &parts.method, &parts.headers).await?;
        Ok(Self(user))
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = resolve_human_user(state, &parts.method, &parts.headers).await?;
        if user.role != Role::Admin {
            return Err(ApiError::Forbidden("admin role required".to_owned()));
        }
        Ok(Self(user))
    }
}

async fn resolve_human_user(
    state: &AppState,
    method: &Method,
    headers: &HeaderMap,
) -> Result<User, ApiError> {
    if state.identity_provider.mode() == AuthMode::Local
        && !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
    {
        verify_local_csrf(headers)?;
    }

    let Some(identity) = state.identity_provider.authenticate(headers).await? else {
        return Err(ApiError::Unauthorized("authentication required".to_owned()));
    };

    let user = state
        .gateway
        .store()
        .upsert_user_from_sso(
            &identity.email,
            &identity.name,
            &identity.source,
            identity.external_id.as_deref(),
            &state.admin_emails,
        )
        .await?;

    if user.disabled {
        return Err(ApiError::Forbidden("user account is disabled".to_owned()));
    }
    Ok(user)
}

pub(crate) async fn well_known_protected_resource(
    State(state): State<AppState>,
) -> impl IntoResponse {
    Json(protected_resource_metadata(state.gateway.public_url()))
}

pub(crate) async fn well_known_auth_server(State(state): State<AppState>) -> impl IntoResponse {
    Json(auth_server_metadata(state.gateway.public_url()))
}

pub(crate) async fn well_known_oauth_client(State(state): State<AppState>) -> impl IntoResponse {
    Json(client_metadata_document(state.gateway.public_url()))
}

pub(crate) async fn mcp_dcr_register(
    State(state): State<AppState>,
    Json(req): Json<DcrRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let resp = register_client(state.gateway.store(), req).await?;
    Ok((StatusCode::CREATED, Json(resp)))
}

#[derive(Debug, Deserialize)]
pub(crate) struct AuthorizeQuery {
    pub(crate) client_id: String,
    pub(crate) redirect_uri: String,
    pub(crate) response_type: String,
    pub(crate) state: Option<String>,
    pub(crate) code_challenge: String,
    pub(crate) code_challenge_method: Option<String>,
}

pub(crate) async fn mcp_authorize_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AuthorizeQuery>,
) -> Result<Response, ApiError> {
    if q.response_type != "code" {
        return Err(ApiError::BadRequest("unsupported response_type".to_owned()));
    }
    if q.code_challenge_method.as_deref().unwrap_or("S256") != "S256" {
        return Err(ApiError::BadRequest("PKCE S256 is required".to_owned()));
    }
    validate_redirect_uri_for_client(&q.redirect_uri, &q.client_id)?;

    let user_opt = state.identity_provider.authenticate(&headers).await?;
    if user_opt.is_none() {
        if state.oidc_provider.is_some() {
            let mut qs = url::form_urlencoded::Serializer::new(String::new());
            qs.append_pair("client_id", &q.client_id)
                .append_pair("redirect_uri", &q.redirect_uri)
                .append_pair("response_type", &q.response_type)
                .append_pair("code_challenge", &q.code_challenge);
            if let Some(s) = &q.state {
                qs.append_pair("state", s);
            }
            let return_to = format!("/auth/mcp/authorize?{}", qs.finish());
            let encoded = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("return_to", &return_to)
                .finish();
            return Ok(Redirect::to(&format!("/auth/oidc/login?{encoded}")).into_response());
        }
        return Err(ApiError::Unauthorized("sign in required".to_owned()));
    }

    let client = resolve_downstream_client(state.gateway.store(), &q.client_id).await?;
    if !client.redirect_uris.iter().any(|u| u == &q.redirect_uri) {
        return Err(ApiError::BadRequest(
            "redirect_uri not registered".to_owned(),
        ));
    }

    let mut qs = url::form_urlencoded::Serializer::new(String::new());
    qs.append_pair("client_id", &q.client_id)
        .append_pair("client_name", &client.client_name)
        .append_pair("redirect_uri", &q.redirect_uri)
        .append_pair("code_challenge", &q.code_challenge);
    if let Some(s) = &q.state {
        qs.append_pair("state", s);
    }
    Ok(Redirect::to(&format!("/consent?{}", qs.finish())).into_response())
}

#[derive(Debug, Deserialize)]
pub(crate) struct ConsentApproveRequest {
    pub(crate) client_id: String,
    pub(crate) redirect_uri: String,
    pub(crate) code_challenge: String,
    pub(crate) state: Option<String>,
}

pub(crate) async fn mcp_authorize_approve(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<ConsentApproveRequest>,
) -> Result<impl IntoResponse, ApiError> {
    validate_redirect_uri_for_client(&req.redirect_uri, &req.client_id)?;
    let client = state
        .gateway
        .store()
        .get_oauth_client(&req.client_id)
        .await?
        .ok_or_else(|| ApiError::BadRequest("unknown client_id".to_owned()))?;
    if !client.redirect_uris.iter().any(|u| u == &req.redirect_uri) {
        return Err(ApiError::BadRequest("redirect_uri mismatch".to_owned()));
    }

    let code = state
        .gateway
        .store()
        .create_oauth_code(
            &req.client_id,
            user.id,
            &req.redirect_uri,
            &req.code_challenge,
        )
        .await?;

    let mut redirect =
        url::Url::parse(&req.redirect_uri).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    {
        let mut pairs = redirect.query_pairs_mut();
        pairs.append_pair("code", &code);
        if let Some(s) = &req.state {
            pairs.append_pair("state", s);
        }
    }

    Ok(Json(json!({ "redirect_url": redirect.to_string() })))
}

pub(crate) async fn mcp_token_exchange(
    State(state): State<AppState>,
    Form(req): Form<TokenExchangeRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let resp = exchange_token(state.gateway.store(), req).await?;
    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
pub(crate) struct ReturnToQuery {
    pub(crate) return_to: Option<String>,
}

pub(crate) async fn upstream_oauth_start(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(slug): Path<String>,
    Query(q): Query<ReturnToQuery>,
) -> Result<Response, ApiError> {
    let server = state
        .gateway
        .store()
        .get_server_by_slug(&slug)
        .await?
        .ok_or(ApiError::NotFound(slug))?;

    if server.auth_scope == mcps_core::types::AuthScope::Shared && user.role != Role::Admin {
        return Err(ApiError::Forbidden(
            "admin required to connect shared oauth server".to_owned(),
        ));
    }

    let return_to = q
        .return_to
        .filter(|r| r.starts_with('/'))
        .unwrap_or_else(|| "/servers".to_owned());

    match start_upstream_oauth(
        state.gateway.store(),
        state.gateway.vault(),
        state.gateway.http(),
        &server,
        user.id,
        state.gateway.public_url(),
        &return_to,
    )
    .await
    {
        Ok(auth_url) => Ok(Redirect::to(&auth_url).into_response()),
        Err(mcps_auth::AuthError::ManualClientRequired) => {
            let qs = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("configure_oauth", &server.slug)
                .finish();
            Ok(Redirect::to(&format!("/servers?{qs}")).into_response())
        }
        Err(err) => {
            let qs = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("oauth_error", &err.to_string())
                .finish();
            let sep = if return_to.contains('?') { '&' } else { '?' };
            Ok(Redirect::to(&format!("{return_to}{sep}{qs}")).into_response())
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct OAuthCallbackQuery {
    pub(crate) code: Option<String>,
    pub(crate) state: Option<String>,
    pub(crate) iss: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SuiteStartQuery {
    pub(crate) servers: String,
    pub(crate) return_to: Option<String>,
}

pub(crate) async fn upstream_suite_oauth_start(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<SuiteStartQuery>,
) -> Result<Response, ApiError> {
    let slugs: Vec<String> = q
        .servers
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if slugs.is_empty() {
        return Err(ApiError::BadRequest("missing servers parameter".to_owned()));
    }

    let mut servers = Vec::with_capacity(slugs.len());
    for slug in &slugs {
        let srv = state
            .gateway
            .store()
            .get_server_by_slug(slug)
            .await?
            .ok_or_else(|| ApiError::NotFound(slug.clone()))?;
        if srv.auth_scope == mcps_core::types::AuthScope::Shared && user.role != Role::Admin {
            return Err(ApiError::Forbidden(
                "admin required to connect shared oauth server".to_owned(),
            ));
        }
        servers.push(srv);
    }

    let return_to = q
        .return_to
        .filter(|r| r.starts_with('/'))
        .unwrap_or_else(|| "/servers".to_owned());

    match start_suite_oauth(
        state.gateway.store(),
        state.gateway.vault(),
        state.gateway.http(),
        &servers,
        user.id,
        state.gateway.public_url(),
        &return_to,
    )
    .await
    {
        Ok(auth_url) => Ok(Redirect::to(&auth_url).into_response()),
        Err(mcps_auth::AuthError::ManualClientRequired) => {
            let provider = servers
                .first()
                .and_then(|s| s.oauth_provider.as_deref())
                .unwrap_or("google");
            let qs = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("tab", "providers")
                .append_pair("configure_provider", provider)
                .finish();
            Ok(Redirect::to(&format!("/team?{qs}")).into_response())
        }
        Err(err) => {
            let qs = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("oauth_error", &err.to_string())
                .finish();
            let sep = if return_to.contains('?') { '&' } else { '?' };
            Ok(Redirect::to(&format!("{return_to}{sep}{qs}")).into_response())
        }
    }
}

pub(crate) async fn upstream_oauth_callback(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<OAuthCallbackQuery>,
) -> Result<Response, ApiError> {
    if let Some(err) = q.error {
        let desc = q.error_description.unwrap_or(err);
        let qs = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("oauth_error", &desc)
            .finish();
        return Ok(Redirect::to(&format!("/servers?{qs}")).into_response());
    }

    let code = q
        .code
        .ok_or_else(|| ApiError::BadRequest("missing code".to_owned()))?;
    let oauth_state = q
        .state
        .ok_or_else(|| ApiError::BadRequest("missing state".to_owned()))?;

    let (servers, return_to) = match finish_upstream_oauth(
        state.gateway.store(),
        state.gateway.vault(),
        &code,
        &oauth_state,
        q.iss.as_deref(),
        user.id,
    )
    .await
    {
        Ok(res) => res,
        Err(err) => {
            let qs = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("oauth_error", &err.to_string())
                .finish();
            return Ok(Redirect::to(&format!("/servers?{qs}")).into_response());
        }
    };

    let mut set = tokio::task::JoinSet::new();
    for server in servers.clone() {
        let gw = state.gateway.clone();
        let u = user.clone();
        set.spawn(async move {
            let slug = server.slug.clone();
            if let Err(err) = gw.refresh_server_catalog(&u, &server).await {
                tracing::warn!(
                    server = %slug,
                    error = %err,
                    "initial catalog refresh after oauth failed"
                );
            }
        });
    }
    while set.join_next().await.is_some() {}

    let label = if servers.len() == 1 {
        servers
            .first()
            .map_or_else(|| "server".to_owned(), |s| s.slug.clone())
    } else {
        format!("{} servers", servers.len())
    };
    let qs = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("connected", &label)
        .finish();
    let sep = if return_to.contains('?') { '&' } else { '?' };
    Ok(Redirect::to(&format!("{return_to}{sep}{qs}")).into_response())
}

pub(crate) async fn oidc_login(
    State(state): State<AppState>,
    Query(q): Query<ReturnToQuery>,
) -> Result<Response, ApiError> {
    let provider = state
        .oidc_provider
        .as_ref()
        .ok_or_else(|| ApiError::NotFound("oidc not enabled".to_owned()))?;
    let return_to = q
        .return_to
        .filter(|r| r.starts_with('/'))
        .unwrap_or_else(|| "/".to_owned());
    let url = provider.start_login(&return_to).await?;
    Ok(Redirect::to(&url).into_response())
}

pub(crate) async fn oidc_callback(
    State(state): State<AppState>,
    Query(q): Query<OAuthCallbackQuery>,
) -> Result<Response, ApiError> {
    let provider = state
        .oidc_provider
        .as_ref()
        .ok_or_else(|| ApiError::NotFound("oidc not enabled".to_owned()))?;
    let code = q
        .code
        .ok_or_else(|| ApiError::BadRequest("missing code".to_owned()))?;
    let oauth_state = q
        .state
        .ok_or_else(|| ApiError::BadRequest("missing state".to_owned()))?;
    let (cookie_val, return_to) = provider.finish_login(&code, &oauth_state).await?;
    let secure = if state.gateway.public_url().starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={cookie_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age=604800{secure}"
    );
    Ok((
        StatusCode::FOUND,
        [(header::SET_COOKIE, cookie), (header::LOCATION, return_to)],
    )
        .into_response())
}

pub(crate) async fn oidc_logout() -> Response {
    let cookie = format!("{SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    (
        StatusCode::FOUND,
        [
            (header::SET_COOKIE, cookie),
            (header::LOCATION, "/".to_owned()),
        ],
    )
        .into_response()
}
