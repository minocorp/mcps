use mcps_core::{
    crypto::{constant_time_eq_hex, sha256_base64url},
    types::User,
};
use mcps_store::Store;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AuthError, Result};

#[derive(Debug, Clone)]
pub struct AuthenticatedAgent {
    pub user: User,
    pub agent_name: String,
}

#[derive(Debug, Serialize)]
pub struct ProtectedResourceMetadata {
    pub resource: String,
    pub authorization_servers: Vec<String>,
    pub bearer_methods_supported: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct AuthServerMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: String,
    pub response_types_supported: Vec<String>,
    pub grant_types_supported: Vec<String>,
    pub code_challenge_methods_supported: Vec<String>,
    pub token_endpoint_auth_methods_supported: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct DcrRequest {
    pub client_name: Option<String>,
    pub redirect_uris: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct DcrResponse {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: String,
}

#[derive(Debug, Deserialize)]
pub struct TokenExchangeRequest {
    pub grant_type: String,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub client_id: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TokenExchangeResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
}

pub fn protected_resource_metadata(public_url: &str) -> ProtectedResourceMetadata {
    let base = public_url.trim_end_matches('/');
    ProtectedResourceMetadata {
        resource: format!("{base}/mcp"),
        authorization_servers: vec![base.to_owned()],
        bearer_methods_supported: vec!["header".to_owned()],
    }
}

pub fn auth_server_metadata(public_url: &str) -> AuthServerMetadata {
    let base = public_url.trim_end_matches('/');
    AuthServerMetadata {
        issuer: base.to_owned(),
        authorization_endpoint: format!("{base}/auth/mcp/authorize"),
        token_endpoint: format!("{base}/auth/mcp/token"),
        registration_endpoint: format!("{base}/auth/mcp/register"),
        response_types_supported: vec!["code".to_owned()],
        grant_types_supported: vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
        code_challenge_methods_supported: vec!["S256".to_owned()],
        token_endpoint_auth_methods_supported: vec!["none".to_owned()],
    }
}

pub fn validate_redirect_uri(uri: &str) -> Result<()> {
    let parsed = url::Url::parse(uri)
        .map_err(|_| AuthError::BadRequest(format!("invalid redirect_uri: {uri}")))?;
    let scheme = parsed.scheme();
    if matches!(scheme, "http" | "https") {
        let host = parsed.host_str().unwrap_or("");
        if matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1") {
            return Ok(());
        }
        return Err(AuthError::BadRequest(format!(
            "redirect_uri must be loopback or an allowed desktop scheme: {uri}"
        )));
    }
    if matches!(
        scheme,
        "cursor" | "vscode" | "vscode-insiders" | "antigravity" | "windsurf" | "claude" | "zed"
    ) {
        return Ok(());
    }
    Err(AuthError::BadRequest(format!(
        "disallowed redirect_uri scheme: {scheme}"
    )))
}

pub async fn register_client(store: &Store, req: DcrRequest) -> Result<DcrResponse> {
    if req.redirect_uris.is_empty() {
        return Err(AuthError::BadRequest(
            "redirect_uris must not be empty".to_owned(),
        ));
    }
    for uri in &req.redirect_uris {
        validate_redirect_uri(uri)?;
    }
    let name = req
        .client_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "MCP Client".to_owned());
    let created = store
        .register_oauth_client(&name, &req.redirect_uris)
        .await?;
    Ok(DcrResponse {
        client_id: created.client_id,
        client_name: created.client_name,
        redirect_uris: created.redirect_uris,
        token_endpoint_auth_method: "none".to_owned(),
    })
}

pub async fn exchange_token(
    store: &Store,
    req: TokenExchangeRequest,
) -> Result<TokenExchangeResponse> {
    match req.grant_type.as_str() {
        "authorization_code" => {
            let code = req
                .code
                .ok_or_else(|| AuthError::BadRequest("missing code".to_owned()))?;
            let verifier = req
                .code_verifier
                .ok_or_else(|| AuthError::BadRequest("missing code_verifier".to_owned()))?;
            let redirect_uri = req
                .redirect_uri
                .ok_or_else(|| AuthError::BadRequest("missing redirect_uri".to_owned()))?;
            let client_id = req
                .client_id
                .ok_or_else(|| AuthError::BadRequest("missing client_id".to_owned()))?;

            let record = store
                .consume_oauth_code(&code)
                .await?
                .ok_or_else(|| AuthError::Unauthorized("invalid or expired code".to_owned()))?;
            if record.client_id != client_id || record.redirect_uri != redirect_uri {
                return Err(AuthError::Unauthorized("code binding mismatch".to_owned()));
            }
            let computed = sha256_base64url(verifier.as_bytes());
            if !constant_time_eq_hex(&computed, &record.code_challenge) {
                return Err(AuthError::Unauthorized(
                    "pkce verification failed".to_owned(),
                ));
            }

            let client = store
                .get_oauth_client(&client_id)
                .await?
                .ok_or_else(|| AuthError::Unauthorized("unknown client".to_owned()))?;
            let tokens = store
                .create_agent_session(&client.client_id, &client.client_name, record.user_id)
                .await?;
            Ok(TokenExchangeResponse {
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token,
                token_type: "Bearer".to_owned(),
                expires_in: tokens.expires_in,
            })
        }
        "refresh_token" => {
            let refresh_token = req
                .refresh_token
                .ok_or_else(|| AuthError::BadRequest("missing refresh_token".to_owned()))?;
            let rotated = store
                .rotate_agent_session(&refresh_token)
                .await?
                .ok_or_else(|| {
                    AuthError::Unauthorized("invalid or revoked refresh_token".to_owned())
                })?;
            Ok(TokenExchangeResponse {
                access_token: rotated.access_token,
                refresh_token: rotated.refresh_token,
                token_type: "Bearer".to_owned(),
                expires_in: rotated.expires_in,
            })
        }
        other => Err(AuthError::BadRequest(format!(
            "unsupported grant_type: {other}"
        ))),
    }
}

pub async fn verify_mcp_bearer(store: &Store, token: &str) -> Result<AuthenticatedAgent> {
    let (user_id, agent_name): (Uuid, String) = if token.starts_with("mcps_at_") {
        let session = store
            .verify_agent_access_token(token)
            .await?
            .ok_or_else(|| AuthError::Unauthorized("invalid or expired agent token".to_owned()))?;
        (session.user_id, session.client_name)
    } else if token.starts_with("mcps_") {
        let key = store
            .verify_api_key(token)
            .await?
            .ok_or_else(|| AuthError::Unauthorized("invalid or revoked api key".to_owned()))?;
        (key.user_id, key.name)
    } else {
        return Err(AuthError::Unauthorized(
            "unrecognized bearer token".to_owned(),
        ));
    };

    let user = store
        .get_user_by_id(user_id)
        .await?
        .ok_or_else(|| AuthError::Unauthorized("user not found".to_owned()))?;
    if user.disabled {
        return Err(AuthError::Forbidden("user is disabled".to_owned()));
    }
    Ok(AuthenticatedAgent { user, agent_name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uri_whitelist() {
        assert!(validate_redirect_uri("http://127.0.0.1:49200/callback").is_ok());
        assert!(validate_redirect_uri("http://localhost:3000/cb").is_ok());
        assert!(validate_redirect_uri("cursor://oauth/callback").is_ok());
        assert!(validate_redirect_uri("https://evil.example/steal").is_err());
        assert!(validate_redirect_uri("javascript:alert(1)").is_err());
    }
}
