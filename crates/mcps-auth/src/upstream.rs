use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use chrono::{Duration, Utc};
use mcps_core::{
    crypto::{Vault, random_urlsafe, sha256_base64url},
    types::{CredOwner, CredentialPayload, Server},
};
use mcps_store::Store;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::{AuthError, Result};

#[derive(Debug, Deserialize)]
struct ProtectedResourceDoc {
    #[serde(default)]
    authorization_servers: Vec<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuthServerDoc {
    #[serde(rename = "authorization_endpoint")]
    authorization: String,
    #[serde(rename = "token_endpoint")]
    token: String,
    #[serde(default, rename = "registration_endpoint")]
    registration: Option<String>,
    #[serde(default)]
    client_id_metadata_document_supported: bool,
    #[serde(default)]
    token_endpoint_auth_methods_supported: Vec<String>,
    #[serde(default)]
    grant_types_supported: Vec<String>,
}

#[derive(Debug, Serialize)]
struct UpstreamDcrRequest {
    client_name: String,
    client_uri: String,
    redirect_uris: Vec<String>,
    grant_types: Vec<String>,
    response_types: Vec<String>,
    token_endpoint_auth_method: String,
}

#[derive(Debug, Deserialize)]
struct UpstreamDcrResponse {
    client_id: String,
    #[serde(default)]
    client_secret: Option<String>,
    #[serde(default)]
    token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpstreamTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default = "default_bearer")]
    token_type: String,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    scope: Option<String>,
}

fn default_bearer() -> String {
    "Bearer".to_owned()
}

#[derive(Debug, Clone)]
pub struct DiscoveredOAuth {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    pub client_id_metadata_document_supported: bool,
    pub token_endpoint_auth_methods_supported: Vec<String>,
    pub grant_types_supported: Vec<String>,
    pub default_scopes: Vec<String>,
}

#[derive(Debug, Clone)]
struct ResolvedClient {
    client_id: String,
    client_secret: Option<String>,
    token_endpoint_auth_method: String,
}

type RefreshLockMap = HashMap<(Uuid, CredOwner), Arc<Mutex<()>>>;

#[derive(Clone, Default)]
pub struct RefreshCoordinator {
    locks: Arc<RwLock<RefreshLockMap>>,
}

impl RefreshCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    async fn lock_for(&self, key: (Uuid, CredOwner)) -> Arc<Mutex<()>> {
        if let Some(existing) = self.locks.read().await.get(&key) {
            return Arc::clone(existing);
        }
        let mut guard = self.locks.write().await;
        Arc::clone(guard.entry(key).or_insert_with(|| Arc::new(Mutex::new(()))))
    }

    pub async fn ensure_fresh_oauth(
        &self,
        store: &Store,
        vault: &Vault,
        http: &reqwest::Client,
        server: &Server,
        owner: CredOwner,
        force_refresh: bool,
    ) -> Result<Option<CredentialPayload>> {
        let Some(current) = store.get_credential(vault, server.id, owner).await? else {
            return Ok(None);
        };

        let needs_refresh = match &current {
            CredentialPayload::Header { .. } => return Ok(Some(current)),
            CredentialPayload::OAuth21 {
                expires_at,
                refresh_token,
                ..
            } => {
                refresh_token.is_some()
                    && (force_refresh
                        || expires_at.is_some_and(|exp| exp <= Utc::now() + Duration::seconds(60)))
            }
        };

        if !needs_refresh {
            return Ok(Some(current));
        }

        let mutex = self.lock_for((server.id, owner)).await;
        let _guard = mutex.lock().await;

        let Some(latest) = store.get_credential(vault, server.id, owner).await? else {
            return Ok(None);
        };
        let CredentialPayload::OAuth21 {
            access_token: _,
            refresh_token,
            token_type,
            expires_at,
            token_endpoint,
            client_id,
            client_secret,
            scopes,
            token_endpoint_auth_method,
        } = latest.clone()
        else {
            return Ok(Some(latest));
        };

        let still_needs = force_refresh
            || expires_at.is_some_and(|exp| exp <= Utc::now() + Duration::seconds(60));
        if !still_needs {
            return Ok(Some(latest));
        }

        let Some(rt) = refresh_token else {
            return Ok(Some(latest));
        };

        let auth_method = token_endpoint_auth_method
            .as_deref()
            .unwrap_or("client_secret_post");
        let resp = send_token_request(
            http,
            &token_endpoint,
            auth_method,
            &client_id,
            client_secret.as_deref(),
            vec![
                ("grant_type", "refresh_token".to_owned()),
                ("refresh_token", rt.clone()),
            ],
        )
        .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let err_msg = format!("refresh failed ({status}): {body}");
            store
                .set_credential_error(server.id, owner, Some(&err_msg))
                .await
                .ok();
            return Err(AuthError::UpstreamOAuth(err_msg));
        }

        let refreshed: UpstreamTokenResponse = resp.json().await?;
        let new_expires = refreshed
            .expires_in
            .map(|secs| Utc::now() + Duration::seconds(secs));
        let updated = CredentialPayload::OAuth21 {
            access_token: refreshed.access_token,
            refresh_token: refreshed.refresh_token.or(Some(rt)),
            token_type: if refreshed.token_type.is_empty() {
                token_type
            } else {
                refreshed.token_type
            },
            expires_at: new_expires,
            token_endpoint,
            client_id,
            client_secret,
            scopes: refreshed.scope.or(scopes),
            token_endpoint_auth_method,
        };
        store
            .upsert_credential(vault, server.id, owner, &updated)
            .await?;
        Ok(Some(updated))
    }
}

pub fn client_metadata_document(public_url: &str) -> serde_json::Value {
    let base = public_url.trim_end_matches('/');
    json!({
        "client_id": format!("{base}/.well-known/oauth-client.json"),
        "client_name": "MCPs",
        "client_uri": base,
        "redirect_uris": [format!("{base}/auth/upstream/callback")],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    })
}

pub async fn discover_upstream_oauth(
    http: &reqwest::Client,
    mcp_url: &str,
) -> Result<DiscoveredOAuth> {
    let parsed = url::Url::parse(mcp_url)?;
    let origin = parsed.origin().ascii_serialization();

    let mut resource_meta_urls: Vec<String> = Vec::new();
    let init_payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {
                "name": "MCPs",
                "version": env!("CARGO_PKG_VERSION")
            }
        }
    });

    if let Ok(resp) = http
        .post(mcp_url)
        .header(http::header::ACCEPT, "application/json, text/event-stream")
        .json(&init_payload)
        .send()
        .await
        && let Some(meta_url) = extract_resource_metadata_url(&parsed, resp.headers())
    {
        resource_meta_urls.push(meta_url);
    }

    if resource_meta_urls.is_empty()
        && let Ok(resp) = http.get(mcp_url).send().await
        && let Some(meta_url) = extract_resource_metadata_url(&parsed, resp.headers())
    {
        resource_meta_urls.push(meta_url);
    }

    let path = parsed.path().trim_end_matches('/');
    if !path.is_empty() && path != "/" {
        resource_meta_urls.push(format!(
            "{origin}/.well-known/oauth-protected-resource{path}"
        ));
    }
    resource_meta_urls.push(format!("{origin}/.well-known/oauth-protected-resource"));

    let mut auth_server_base: Option<String> = None;
    let mut default_scopes: Vec<String> = Vec::new();

    for candidate in dedup_urls(resource_meta_urls) {
        if let Ok(resp) = http
            .get(&candidate)
            .header(http::header::ACCEPT, "application/json")
            .send()
            .await
            && resp.status().is_success()
            && let Ok(doc) = resp.json::<ProtectedResourceDoc>().await
            && let Some(first) = doc.authorization_servers.into_iter().next()
        {
            auth_server_base = Some(first);
            default_scopes = doc.scopes_supported;
            break;
        }
    }

    let as_base = auth_server_base.unwrap_or(origin);
    let as_candidates = build_auth_server_candidates(&as_base);

    for candidate in as_candidates {
        if let Ok(resp) = http
            .get(&candidate)
            .header(http::header::ACCEPT, "application/json")
            .send()
            .await
            && resp.status().is_success()
            && let Ok(doc) = resp.json::<AuthServerDoc>().await
            && !doc.authorization.is_empty()
            && !doc.token.is_empty()
        {
            return Ok(DiscoveredOAuth {
                authorization_endpoint: doc.authorization,
                token_endpoint: doc.token,
                registration_endpoint: doc.registration,
                client_id_metadata_document_supported: doc.client_id_metadata_document_supported,
                token_endpoint_auth_methods_supported: doc.token_endpoint_auth_methods_supported,
                grant_types_supported: doc.grant_types_supported,
                default_scopes,
            });
        }
    }

    Err(AuthError::UpstreamOAuth(format!(
        "failed to discover oauth metadata for {mcp_url}"
    )))
}

pub async fn start_upstream_oauth(
    store: &Store,
    vault: &Vault,
    http: &reqwest::Client,
    server: &Server,
    user_id: Uuid,
    public_url: &str,
    return_to: &str,
) -> Result<String> {
    let mcp_url = server
        .url
        .as_deref()
        .ok_or_else(|| AuthError::BadRequest("server missing url".to_owned()))?;
    let discovered = discover_upstream_oauth(http, mcp_url).await?;
    let redirect_uri = format!(
        "{}/auth/upstream/callback",
        public_url.trim_end_matches('/')
    );

    let resolved =
        resolve_or_register_client(store, http, server, &discovered, public_url, &redirect_uri)
            .await?;

    store
        .set_setting(
            &format!("oauth_meta:{}", server.id),
            &json!({
                "token_endpoint": discovered.token_endpoint,
                "client_id": resolved.client_id,
                "client_secret": resolved.client_secret,
                "token_endpoint_auth_method": resolved.token_endpoint_auth_method,
            }),
        )
        .await
        .ok();

    let verifier = random_urlsafe(32)?;
    let challenge = sha256_base64url(verifier.as_bytes());
    let state = store
        .create_upstream_oauth_state(vault, server.id, user_id, &verifier, return_to)
        .await?;

    let scopes = if server.oauth_config.scopes.is_empty() {
        discovered.default_scopes.join(" ")
    } else {
        server.oauth_config.scopes.join(" ")
    };

    let mut auth_url = url::Url::parse(&discovered.authorization_endpoint)?;
    {
        let mut pairs = auth_url.query_pairs_mut();
        pairs
            .append_pair("response_type", "code")
            .append_pair("client_id", &resolved.client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        if !scopes.is_empty() {
            pairs.append_pair("scope", &scopes);
        }
        if !server.oauth_config.omit_resource_param {
            let resource = server
                .oauth_config
                .resource_url
                .as_deref()
                .unwrap_or(mcp_url);
            pairs.append_pair("resource", resource);
        }
        for (k, v) in &server.oauth_config.extra_auth_params {
            pairs.append_pair(k, v);
        }
    }

    Ok(auth_url.to_string())
}

pub async fn finish_upstream_oauth(
    store: &Store,
    vault: &Vault,
    http: &reqwest::Client,
    code: &str,
    state: &str,
    user_id: Uuid,
    public_url: &str,
) -> Result<(Server, String)> {
    let oauth_state = store
        .consume_upstream_oauth_state(vault, state, user_id)
        .await?
        .ok_or_else(|| AuthError::BadRequest("invalid or expired oauth state".to_owned()))?;

    let server = store
        .get_server_by_id(oauth_state.server_id)
        .await?
        .ok_or_else(|| AuthError::BadRequest("server not found".to_owned()))?;

    let meta = store
        .get_setting(&format!("oauth_meta:{}", server.id))
        .await?
        .ok_or_else(|| AuthError::UpstreamOAuth("missing oauth client metadata".to_owned()))?;

    let token_endpoint = meta
        .get("token_endpoint")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AuthError::UpstreamOAuth("missing token_endpoint".to_owned()))?
        .to_owned();
    let client_id = meta
        .get("client_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AuthError::UpstreamOAuth("missing client_id".to_owned()))?
        .to_owned();
    let client_secret = meta
        .get("client_secret")
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let token_endpoint_auth_method = meta
        .get("token_endpoint_auth_method")
        .and_then(|v| v.as_str())
        .unwrap_or("client_secret_post")
        .to_owned();

    let redirect_uri = format!(
        "{}/auth/upstream/callback",
        public_url.trim_end_matches('/')
    );
    let mut params: Vec<(&str, String)> = vec![
        ("grant_type", "authorization_code".to_owned()),
        ("code", code.to_owned()),
        ("redirect_uri", redirect_uri),
        ("code_verifier", oauth_state.code_verifier),
    ];
    if !server.oauth_config.omit_resource_param
        && let Some(resource) = server
            .oauth_config
            .resource_url
            .as_deref()
            .or(server.url.as_deref())
    {
        params.push(("resource", resource.to_owned()));
    }

    let resp = send_token_request(
        http,
        &token_endpoint,
        &token_endpoint_auth_method,
        &client_id,
        client_secret.as_deref(),
        params,
    )
    .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(AuthError::UpstreamOAuth(format!(
            "token exchange failed ({status}): {body}"
        )));
    }

    let token_resp: UpstreamTokenResponse = resp.json().await?;
    let expires_at = token_resp
        .expires_in
        .map(|secs| Utc::now() + Duration::seconds(secs));

    let payload = CredentialPayload::OAuth21 {
        access_token: token_resp.access_token,
        refresh_token: token_resp.refresh_token,
        token_type: token_resp.token_type,
        expires_at,
        token_endpoint,
        client_id,
        client_secret,
        scopes: token_resp.scope,
        token_endpoint_auth_method: Some(token_endpoint_auth_method),
    };

    let owner = CredOwner::for_server(&server, user_id);
    store
        .upsert_credential(vault, server.id, owner, &payload)
        .await?;

    Ok((server, oauth_state.return_to))
}

async fn send_token_request(
    http: &reqwest::Client,
    token_endpoint: &str,
    auth_method: &str,
    client_id: &str,
    client_secret: Option<&str>,
    mut params: Vec<(&str, String)>,
) -> Result<reqwest::Response> {
    let use_basic = auth_method == "client_secret_basic" && client_secret.is_some();
    if !use_basic {
        params.push(("client_id", client_id.to_owned()));
        if let Some(secret) = client_secret {
            params.push(("client_secret", secret.to_owned()));
        }
    }

    let mut req = http
        .post(token_endpoint)
        .header(http::header::ACCEPT, "application/json");
    if use_basic {
        req = req.basic_auth(client_id, client_secret);
    }

    Ok(req.form(&params).send().await?)
}

async fn resolve_or_register_client(
    store: &Store,
    http: &reqwest::Client,
    server: &Server,
    discovered: &DiscoveredOAuth,
    public_url: &str,
    redirect_uri: &str,
) -> Result<ResolvedClient> {
    if let Some(cid) = &server.oauth_config.client_id
        && !cid.trim().is_empty()
    {
        let secret = server
            .oauth_config
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let auth_method = choose_manual_auth_method(
            &discovered.token_endpoint_auth_methods_supported,
            secret.is_some(),
        );
        return Ok(ResolvedClient {
            client_id: cid.trim().to_owned(),
            client_secret: secret,
            token_endpoint_auth_method: auth_method.to_owned(),
        });
    }

    if let Some(cached) = store
        .get_setting(&format!("oauth_dcr:{}:{redirect_uri}", server.id))
        .await?
        && let Some(cid) = cached.get("client_id").and_then(|v| v.as_str())
    {
        let secret = cached
            .get("client_secret")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        let auth_method = cached
            .get("token_endpoint_auth_method")
            .and_then(|v| v.as_str())
            .map_or_else(
                || {
                    choose_manual_auth_method(
                        &discovered.token_endpoint_auth_methods_supported,
                        secret.is_some(),
                    )
                    .to_owned()
                },
                ToOwned::to_owned,
            );
        return Ok(ResolvedClient {
            client_id: cid.to_owned(),
            client_secret: secret,
            token_endpoint_auth_method: auth_method,
        });
    }

    let cimd_client_id =
        if discovered.client_id_metadata_document_supported && public_url.starts_with("https://") {
            Some(format!(
                "{}/.well-known/oauth-client.json",
                public_url.trim_end_matches('/')
            ))
        } else {
            None
        };

    if let Some(reg_url) = discovered.registration_endpoint.as_deref() {
        let auth_method = choose_dcr_auth_method(&discovered.token_endpoint_auth_methods_supported);
        let grant_types = choose_grant_types(&discovered.grant_types_supported);
        let req = UpstreamDcrRequest {
            client_name: format!("MCPs ({})", server.slug),
            client_uri: public_url.trim_end_matches('/').to_owned(),
            redirect_uris: vec![redirect_uri.to_owned()],
            grant_types,
            response_types: vec!["code".to_owned()],
            token_endpoint_auth_method: auth_method.to_owned(),
        };

        let resp = http
            .post(reg_url)
            .header(http::header::ACCEPT, "application/json")
            .json(&req)
            .send()
            .await?;

        if resp.status().is_success() {
            let dcr: UpstreamDcrResponse = resp.json().await?;
            let resolved_method = dcr
                .token_endpoint_auth_method
                .unwrap_or_else(|| auth_method.to_owned());
            store
                .set_setting(
                    &format!("oauth_dcr:{}:{redirect_uri}", server.id),
                    &json!({
                        "client_id": dcr.client_id,
                        "client_secret": dcr.client_secret,
                        "token_endpoint_auth_method": resolved_method,
                    }),
                )
                .await
                .ok();
            return Ok(ResolvedClient {
                client_id: dcr.client_id,
                client_secret: dcr.client_secret,
                token_endpoint_auth_method: resolved_method,
            });
        }

        if let Some(cimd_id) = cimd_client_id {
            return Ok(ResolvedClient {
                client_id: cimd_id,
                client_secret: None,
                token_endpoint_auth_method: "none".to_owned(),
            });
        }

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(AuthError::UpstreamOAuth(format!(
            "dynamic client registration failed ({status}): {body}"
        )));
    }

    if let Some(cimd_id) = cimd_client_id {
        return Ok(ResolvedClient {
            client_id: cimd_id,
            client_secret: None,
            token_endpoint_auth_method: "none".to_owned(),
        });
    }

    Err(AuthError::ManualClientRequired)
}

fn choose_dcr_auth_method(supported: &[String]) -> &'static str {
    if supported.is_empty() || supported.iter().any(|m| m == "none") {
        return "none";
    }
    if supported.iter().any(|m| m == "client_secret_post") {
        return "client_secret_post";
    }
    if supported.iter().any(|m| m == "client_secret_basic") {
        return "client_secret_basic";
    }
    "none"
}

fn choose_manual_auth_method(supported: &[String], has_secret: bool) -> &'static str {
    if !has_secret {
        return "none";
    }
    if supported.is_empty() || supported.iter().any(|m| m == "client_secret_post") {
        return "client_secret_post";
    }
    if supported.iter().any(|m| m == "client_secret_basic") {
        return "client_secret_basic";
    }
    "client_secret_post"
}

fn choose_grant_types(supported: &[String]) -> Vec<String> {
    let mut grants = vec!["authorization_code".to_owned()];
    if supported.is_empty() || supported.iter().any(|g| g == "refresh_token") {
        grants.push("refresh_token".to_owned());
    }
    grants
}

fn build_auth_server_candidates(as_base: &str) -> Vec<String> {
    let trimmed = as_base.trim_end_matches('/');
    let mut candidates = Vec::new();
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let origin = parsed.origin().ascii_serialization();
        let path = parsed.path().trim_end_matches('/');
        if !path.is_empty() && path != "/" {
            candidates.push(format!(
                "{origin}/.well-known/oauth-authorization-server{path}"
            ));
            candidates.push(format!("{origin}/.well-known/openid-configuration{path}"));
            candidates.push(format!("{trimmed}/.well-known/openid-configuration"));
            candidates.push(format!("{trimmed}/.well-known/oauth-authorization-server"));
        }
        candidates.push(format!("{origin}/.well-known/oauth-authorization-server"));
        candidates.push(format!("{origin}/.well-known/openid-configuration"));
    } else {
        candidates.push(format!("{trimmed}/.well-known/oauth-authorization-server"));
        candidates.push(format!("{trimmed}/.well-known/openid-configuration"));
    }
    dedup_urls(candidates)
}

fn dedup_urls(urls: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(urls.len());
    for u in urls {
        if seen.insert(u.clone()) {
            out.push(u);
        }
    }
    out
}

fn extract_resource_metadata_url(base: &url::Url, headers: &http::HeaderMap) -> Option<String> {
    let www = headers
        .get(http::header::WWW_AUTHENTICATE)
        .and_then(|v| v.to_str().ok())?;
    let raw = extract_bearer_param(www, "resource_metadata")?;
    if raw.starts_with("http://") || raw.starts_with("https://") {
        Some(raw)
    } else {
        base.join(&raw).ok().map(|u| u.to_string())
    }
}

fn extract_bearer_param(header: &str, param: &str) -> Option<String> {
    let quoted = format!("{param}=\"");
    if let Some(pos) = header.find(&quoted) {
        let rest = header.get(pos + quoted.len()..)?;
        let end = rest.find('"')?;
        return rest.get(..end).map(ToOwned::to_owned);
    }
    let bare = format!("{param}=");
    let pos = header.find(&bare)?;
    let rest = header.get(pos + bare.len()..)?;
    let end = rest.find([',', ' ', ';']).unwrap_or(rest.len());
    let val = rest.get(..end)?.trim().trim_matches('"');
    (!val.is_empty()).then(|| val.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resource_metadata_header() {
        let header = r#"Bearer realm="mcp", resource_metadata="https://mcp.linear.app/.well-known/oauth-protected-resource""#;
        assert_eq!(
            extract_bearer_param(header, "resource_metadata").as_deref(),
            Some("https://mcp.linear.app/.well-known/oauth-protected-resource")
        );

        let unquoted = "Bearer resource_metadata=https://example.com/.well-known/oauth-protected-resource, error=invalid_token";
        assert_eq!(
            extract_bearer_param(unquoted, "resource_metadata").as_deref(),
            Some("https://example.com/.well-known/oauth-protected-resource")
        );
    }

    #[test]
    fn builds_rfc8414_candidates_with_path() {
        let c = build_auth_server_candidates("https://access.stripe.com/mcp");
        assert_eq!(
            c.first().map(String::as_str),
            Some("https://access.stripe.com/.well-known/oauth-authorization-server/mcp")
        );
        assert!(
            c.iter()
                .any(|u| u == "https://access.stripe.com/mcp/.well-known/openid-configuration")
        );
        assert!(
            c.iter()
                .any(|u| u == "https://access.stripe.com/.well-known/oauth-authorization-server")
        );
    }

    #[test]
    fn negotiates_dcr_auth_method_and_grant_types() {
        assert_eq!(choose_dcr_auth_method(&[]), "none");
        assert_eq!(
            choose_dcr_auth_method(&[
                "client_secret_basic".to_owned(),
                "client_secret_post".to_owned()
            ]),
            "client_secret_post"
        );
        assert_eq!(
            choose_dcr_auth_method(&["client_secret_basic".to_owned()]),
            "client_secret_basic"
        );
        assert_eq!(
            choose_manual_auth_method(&["client_secret_basic".to_owned()], true),
            "client_secret_basic"
        );
        assert_eq!(
            choose_grant_types(&["authorization_code".to_owned()]),
            vec!["authorization_code".to_owned()]
        );
        assert_eq!(
            choose_grant_types(&[]),
            vec!["authorization_code".to_owned(), "refresh_token".to_owned()]
        );
    }
}
