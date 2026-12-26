use std::{collections::HashMap, sync::Arc};

use chrono::{Duration, Utc};
use mcps_core::{
    crypto::{Vault, random_urlsafe, sha256_base64url},
    types::{CredOwner, CredentialPayload, Server},
};
use mcps_store::Store;
use serde::{Deserialize, Serialize};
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
}

#[derive(Debug, Serialize)]
struct UpstreamDcrRequest {
    client_name: String,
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
    pub default_scopes: Vec<String>,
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

        let mut form: Vec<(&str, String)> = vec![
            ("grant_type", "refresh_token".to_owned()),
            ("refresh_token", rt.clone()),
            ("client_id", client_id.clone()),
        ];
        if let Some(secret) = &client_secret {
            form.push(("client_secret", secret.clone()));
        }

        let resp = http.post(&token_endpoint).form(&form).send().await?;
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
        };
        store
            .upsert_credential(vault, server.id, owner, &updated)
            .await?;
        Ok(Some(updated))
    }
}

pub async fn discover_upstream_oauth(
    http: &reqwest::Client,
    mcp_url: &str,
) -> Result<DiscoveredOAuth> {
    let parsed = url::Url::parse(mcp_url)?;
    let origin = parsed.origin().ascii_serialization();
    let probe = http.get(mcp_url).send().await;

    let mut resource_meta_urls: Vec<String> = Vec::new();
    if let Ok(resp) = probe
        && let Some(www) = resp
            .headers()
            .get(http::header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
        && let Some(meta_url) = extract_bearer_param(www, "resource_metadata")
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

    for candidate in resource_meta_urls {
        if let Ok(resp) = http.get(&candidate).send().await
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
    let as_trimmed = as_base.trim_end_matches('/');
    let as_candidates = [
        format!("{as_trimmed}/.well-known/oauth-authorization-server"),
        format!("{as_trimmed}/.well-known/openid-configuration"),
    ];

    for candidate in as_candidates {
        if let Ok(resp) = http.get(&candidate).send().await
            && resp.status().is_success()
            && let Ok(doc) = resp.json::<AuthServerDoc>().await
        {
            return Ok(DiscoveredOAuth {
                authorization_endpoint: doc.authorization,
                token_endpoint: doc.token,
                registration_endpoint: doc.registration,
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

    let (client_id, client_secret) =
        resolve_or_register_client(store, http, server, &discovered, &redirect_uri).await?;

    store
        .set_setting(
            &format!("oauth_meta:{}", server.id),
            &serde_json::json!({
                "token_endpoint": discovered.token_endpoint,
                "client_id": client_id,
                "client_secret": client_secret,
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
            .append_pair("client_id", &client_id)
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

    let redirect_uri = format!(
        "{}/auth/upstream/callback",
        public_url.trim_end_matches('/')
    );
    let mut form: Vec<(&str, String)> = vec![
        ("grant_type", "authorization_code".to_owned()),
        ("code", code.to_owned()),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id.clone()),
        ("code_verifier", oauth_state.code_verifier),
    ];
    if let Some(secret) = &client_secret {
        form.push(("client_secret", secret.clone()));
    }
    if !server.oauth_config.omit_resource_param
        && let Some(resource) = server
            .oauth_config
            .resource_url
            .as_deref()
            .or(server.url.as_deref())
    {
        form.push(("resource", resource.to_owned()));
    }

    let resp = http.post(&token_endpoint).form(&form).send().await?;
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
    };

    let owner = CredOwner::for_server(&server, user_id);
    store
        .upsert_credential(vault, server.id, owner, &payload)
        .await?;

    Ok((server, oauth_state.return_to))
}

async fn resolve_or_register_client(
    store: &Store,
    http: &reqwest::Client,
    server: &Server,
    discovered: &DiscoveredOAuth,
    redirect_uri: &str,
) -> Result<(String, Option<String>)> {
    if let Some(cid) = &server.oauth_config.client_id
        && !cid.trim().is_empty()
    {
        return Ok((cid.clone(), server.oauth_config.client_secret.clone()));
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
        return Ok((cid.to_owned(), secret));
    }

    let reg_url = discovered.registration_endpoint.as_deref().ok_or_else(|| {
        AuthError::UpstreamOAuth(
            "upstream authorization server does not support DCR; configure client_id manually"
                .to_owned(),
        )
    })?;

    let req = UpstreamDcrRequest {
        client_name: format!("mcps ({})", server.slug),
        redirect_uris: vec![redirect_uri.to_owned()],
        grant_types: vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
        response_types: vec!["code".to_owned()],
        token_endpoint_auth_method: "none".to_owned(),
    };

    let resp = http.post(reg_url).json(&req).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(AuthError::UpstreamOAuth(format!(
            "dynamic client registration failed ({status}): {body}"
        )));
    }
    let dcr: UpstreamDcrResponse = resp.json().await?;
    store
        .set_setting(
            &format!("oauth_dcr:{}:{redirect_uri}", server.id),
            &serde_json::json!({
                "client_id": dcr.client_id,
                "client_secret": dcr.client_secret,
            }),
        )
        .await
        .ok();
    Ok((dcr.client_id, dcr.client_secret))
}

fn extract_bearer_param(header: &str, param: &str) -> Option<String> {
    let needle = format!("{param}=\"");
    let start = header.find(&needle)? + needle.len();
    let rest = header.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(ToOwned::to_owned)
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
    }
}
