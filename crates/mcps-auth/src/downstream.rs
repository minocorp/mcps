use std::{
    net::{SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use mcps_core::{
    crypto::{constant_time_eq_hex, sha256_base64url},
    types::User,
};
use mcps_store::{Store, oauth::DownstreamClient};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use rmcp::transport::OAuthAddressPolicy;
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::{AuthError, Result};

const MAX_CIMD_BODY_BYTES: usize = 65_536;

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
    pub client_id_metadata_document_supported: bool,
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

#[derive(Debug, Deserialize)]
struct ClientMetadataDoc {
    client_id: String,
    #[serde(default)]
    client_name: Option<String>,
    #[serde(default)]
    redirect_uris: Vec<String>,
    #[serde(default)]
    token_endpoint_auth_method: Option<String>,
}

struct PublicOnlyResolver {
    policy: OAuthAddressPolicy,
}

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let policy = self.policy;
        Box::pin(async move {
            let resolved: Vec<SocketAddr> =
                tokio::task::spawn_blocking(move || (host.as_str(), 0).to_socket_addrs())
                    .await
                    .map_err(|e| std::io::Error::other(e.to_string()))??
                    .collect();
            let allowed: Vec<SocketAddr> = resolved
                .into_iter()
                .filter(|addr| policy.allows_resolved_ip(addr.ip()))
                .collect();
            if allowed.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "resolved address is not allowed for client metadata document",
                ))
                    as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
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
        client_id_metadata_document_supported: true,
        response_types_supported: vec!["code".to_owned()],
        grant_types_supported: vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
        code_challenge_methods_supported: vec!["S256".to_owned()],
        token_endpoint_auth_methods_supported: vec!["none".to_owned()],
    }
}

pub fn is_cimd_client_id(value: &str) -> bool {
    if value.bytes().any(|b| b <= b' ' || b == 0x7f || b == b'\\') {
        return false;
    }
    let Some(rest) = value.get(..8).and_then(|prefix| {
        prefix
            .eq_ignore_ascii_case("https://")
            .then(|| value.get(8..).unwrap_or_default())
    }) else {
        return false;
    };
    let split_idx = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path_and_query) = rest.split_at(split_idx);
    let path = path_and_query
        .split('?')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let Ok(parsed) = Url::parse(value) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str().is_some()
        && parsed.path() != "/"
        && !authority.is_empty()
        && !authority.contains('@')
        && !value.contains('#')
        && !path.contains("%2f")
        && !path.contains("%5c")
        && path
            .split('/')
            .all(|seg| !matches!(seg.replace("%2e", ".").as_str(), "." | ".."))
}

pub fn validate_redirect_uri(uri: &str) -> Result<()> {
    let parsed = Url::parse(uri)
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

pub fn validate_redirect_uri_for_client(redirect_uri: &str, client_id: &str) -> Result<()> {
    if validate_redirect_uri(redirect_uri).is_ok() {
        return Ok(());
    }
    if is_cimd_client_id(client_id)
        && let (Ok(client_url), Ok(redirect_url)) =
            (Url::parse(client_id), Url::parse(redirect_uri))
        && redirect_url.scheme() == "https"
        && redirect_url
            .host_str()
            .zip(client_url.host_str())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        return Ok(());
    }
    Err(AuthError::BadRequest(format!(
        "redirect_uri is not allowed for client: {redirect_uri}"
    )))
}

pub async fn resolve_downstream_client(store: &Store, client_id: &str) -> Result<DownstreamClient> {
    if !is_cimd_client_id(client_id) {
        return store
            .get_oauth_client(client_id)
            .await?
            .ok_or_else(|| AuthError::BadRequest("unknown client_id".to_owned()));
    }

    let url = Url::parse(client_id)?;
    let policy = OAuthAddressPolicy::new(&Url::parse("https://cimd.invalid")?);
    if !policy.allows_url(&url) {
        return Err(AuthError::BadRequest(
            "client_id metadata URL host is not allowed".to_owned(),
        ));
    }

    let client = reqwest::Client::builder()
        .user_agent(format!("mcps/{}", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .dns_resolver(Arc::new(PublicOnlyResolver { policy }))
        .build()?;

    let mut resp = client
        .get(url.clone())
        .header(http::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|e| AuthError::BadRequest(format!("failed to fetch client metadata: {e}")))?;

    if !resp.status().is_success() {
        return Err(AuthError::BadRequest(format!(
            "client metadata document returned HTTP {}",
            resp.status()
        )));
    }

    let mut body = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AuthError::BadRequest(format!("failed to read client metadata: {e}")))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_CIMD_BODY_BYTES {
            return Err(AuthError::BadRequest(
                "client metadata document exceeds size limit".to_owned(),
            ));
        }
        body.extend_from_slice(&chunk);
    }

    let doc: ClientMetadataDoc = serde_json::from_slice(&body)
        .map_err(|e| AuthError::BadRequest(format!("invalid client metadata JSON: {e}")))?;

    if doc.client_id != client_id {
        return Err(AuthError::BadRequest(
            "client metadata document client_id mismatch".to_owned(),
        ));
    }
    if doc.redirect_uris.is_empty() {
        return Err(AuthError::BadRequest(
            "client metadata document missing redirect_uris".to_owned(),
        ));
    }
    if let Some(method) = doc.token_endpoint_auth_method.as_deref()
        && method != "none"
    {
        return Err(AuthError::BadRequest(format!(
            "unsupported client token_endpoint_auth_method: {method}"
        )));
    }
    for uri in &doc.redirect_uris {
        validate_redirect_uri_for_client(uri, client_id)?;
    }

    let client_name = doc
        .client_name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| url.host_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "MCP Client".to_owned());

    Ok(store
        .upsert_oauth_client(&doc.client_id, &client_name, &doc.redirect_uris)
        .await?)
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

    #[test]
    fn validates_cimd_client_id_urls() {
        assert!(is_cimd_client_id(
            "https://mcps.example.com/.well-known/oauth-client.json"
        ));
        assert!(is_cimd_client_id("https://app.example.com/client.json"));
        assert!(!is_cimd_client_id("http://app.example.com/client.json"));
        assert!(!is_cimd_client_id("https://app.example.com/"));
        assert!(!is_cimd_client_id("https://app.example.com"));
        assert!(!is_cimd_client_id(
            "https://user@app.example.com/client.json"
        ));
        assert!(!is_cimd_client_id(
            "https://app.example.com/client.json#frag"
        ));
        assert!(!is_cimd_client_id(
            "https://app.example.com/a/../client.json"
        ));
        assert!(!is_cimd_client_id(
            "https://app.example.com/%2e%2e/client.json"
        ));
        assert!(!is_cimd_client_id("mcps_client_abc123"));
    }

    #[test]
    fn allows_same_host_https_redirect_for_cimd_client() {
        let cid = "https://agent.example.com/.well-known/oauth-client.json";
        assert!(validate_redirect_uri_for_client("https://agent.example.com/cb", cid).is_ok());
        assert!(validate_redirect_uri_for_client("http://127.0.0.1:8787/cb", cid).is_ok());
        assert!(validate_redirect_uri_for_client("https://evil.example/cb", cid).is_err());
    }

    #[test]
    fn auth_server_metadata_advertises_cimd() {
        let meta = auth_server_metadata("https://mcps.example.com");
        assert!(meta.client_id_metadata_document_supported);
    }
}
