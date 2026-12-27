use std::{
    collections::HashMap,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use mcps_core::{
    crypto::{Vault, oauth_client_secret_aad},
    types::{CredOwner, CredentialPayload, Server},
};
use mcps_store::Store;
use rmcp::transport::auth::{
    AuthError as RmcpAuthError, AuthorizationManager, AuthorizationMetadata, AuthorizationRequest,
    AuthorizationSession, CredentialStore, OAuthClientConfig, OAuthTokenResponse, StateStore,
    StoredAuthorizationState, StoredCredentials,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::{AuthError, Result};

#[derive(Debug, Serialize, Deserialize)]
struct SavedUpstreamFlow {
    stored_state: StoredAuthorizationState,
    metadata: AuthorizationMetadata,
    client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_secret: Option<String>,
    redirect_uri: String,
    #[serde(default)]
    scopes: Vec<String>,
    base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Serialize)]
struct ConfidentialDcrRequest {
    client_name: String,
    client_uri: String,
    redirect_uris: Vec<String>,
    grant_types: Vec<String>,
    response_types: Vec<String>,
    token_endpoint_auth_method: String,
}

#[derive(Debug, Deserialize)]
struct ConfidentialDcrResponse {
    client_id: String,
    #[serde(default)]
    client_secret: Option<String>,
    #[serde(default)]
    token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenFields {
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

#[derive(Clone, Default)]
struct CaptureStateStore {
    state: Arc<Mutex<Option<StoredAuthorizationState>>>,
}

impl CaptureStateStore {
    fn with_state(initial: StoredAuthorizationState) -> Self {
        Self {
            state: Arc::new(Mutex::new(Some(initial))),
        }
    }

    async fn take(&self) -> Option<StoredAuthorizationState> {
        self.state.lock().await.take()
    }
}

#[async_trait]
impl StateStore for CaptureStateStore {
    async fn save(
        &self,
        _csrf_token: &str,
        state: StoredAuthorizationState,
    ) -> std::result::Result<(), RmcpAuthError> {
        *self.state.lock().await = Some(state);
        Ok(())
    }

    async fn load(
        &self,
        csrf_token: &str,
    ) -> std::result::Result<Option<StoredAuthorizationState>, RmcpAuthError> {
        let guard = self.state.lock().await;
        Ok(guard
            .as_ref()
            .filter(|s| s.csrf_token == csrf_token)
            .cloned())
    }

    async fn delete(&self, csrf_token: &str) -> std::result::Result<(), RmcpAuthError> {
        let mut guard = self.state.lock().await;
        if guard.as_ref().is_some_and(|s| s.csrf_token == csrf_token) {
            *guard = None;
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct MemoryCredentialStore {
    creds: Arc<Mutex<Option<StoredCredentials>>>,
}

impl MemoryCredentialStore {
    fn with_credentials(initial: StoredCredentials) -> Self {
        Self {
            creds: Arc::new(Mutex::new(Some(initial))),
        }
    }
}

#[async_trait]
impl CredentialStore for MemoryCredentialStore {
    async fn load(&self) -> std::result::Result<Option<StoredCredentials>, RmcpAuthError> {
        Ok(self.creds.lock().await.clone())
    }

    async fn save(&self, credentials: StoredCredentials) -> std::result::Result<(), RmcpAuthError> {
        *self.creds.lock().await = Some(credentials);
        Ok(())
    }

    async fn clear(&self) -> std::result::Result<(), RmcpAuthError> {
        *self.creds.lock().await = None;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct EnvOAuthClient {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scopes: Vec<String>,
}

pub fn env_oauth_client(slug: &str) -> Option<EnvOAuthClient> {
    let prefix = env_oauth_prefix(slug);
    let client_id = std::env::var(format!("{prefix}_CLIENT_ID"))
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())?;
    let client_secret = std::env::var(format!("{prefix}_CLIENT_SECRET"))
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let scopes = std::env::var(format!("{prefix}_SCOPES"))
        .ok()
        .map_or_default(|raw| {
            raw.split(|c: char| c.is_whitespace() || c == ',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        });
    Some(EnvOAuthClient {
        client_id,
        client_secret,
        scopes,
    })
}

pub fn is_env_oauth_configured(slug: &str) -> bool {
    env_oauth_client(slug).is_some()
}

pub fn env_oauth_prefix(slug: &str) -> String {
    let normalized: String = slug
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("MCPS_OAUTH_{normalized}")
}

pub fn encrypt_oauth_secret(vault: &Vault, server_id: Uuid, secret: &str) -> Result<String> {
    let aad = oauth_client_secret_aad(server_id);
    Ok(vault.encrypt_prefixed_string(secret, &aad)?)
}

pub fn decrypt_oauth_secret(vault: &Vault, server_id: Uuid, stored: &str) -> Result<String> {
    let aad = oauth_client_secret_aad(server_id);
    Ok(vault.decrypt_prefixed_string(stored, &aad)?)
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
        _http: &reqwest::Client,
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
            access_token,
            refresh_token,
            token_type,
            expires_at,
            token_endpoint,
            client_id,
            client_secret,
            scopes,
            token_endpoint_auth_method,
            issuer,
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

        let base_url = server
            .oauth_config
            .resource_url
            .as_deref()
            .or(server.url.as_deref())
            .unwrap_or(&token_endpoint);

        let mut manager = AuthorizationManager::new(base_url)
            .await
            .map_err(|e| map_rmcp_auth_err(&e))?;
        manager.set_allow_missing_issuer(true);
        manager.set_allow_missing_response_issuer(true);

        let mut metadata = AuthorizationMetadata::default();
        metadata.authorization_endpoint.clone_from(&token_endpoint);
        metadata.token_endpoint.clone_from(&token_endpoint);
        metadata.issuer.clone_from(&issuer);
        if let Some(method) = token_endpoint_auth_method.as_deref() {
            metadata.additional_fields.insert(
                "token_endpoint_auth_methods_supported".to_owned(),
                json!([method]),
            );
        }
        manager.set_metadata(metadata);

        let mut client_cfg = OAuthClientConfig::new(client_id.clone(), base_url);
        if let Some(secret) = &client_secret {
            client_cfg = client_cfg.with_client_secret(secret.clone());
        }
        manager
            .configure_client(client_cfg)
            .map_err(|e| map_rmcp_auth_err(&e))?;

        let mut seed_json = json!({
            "access_token": access_token,
            "token_type": if token_type.is_empty() { "Bearer" } else { token_type.as_str() },
            "refresh_token": rt,
        });
        if let Some(scope_str) = &scopes
            && !scope_str.is_empty()
            && let Some(obj) = seed_json.as_object_mut()
        {
            obj.insert("scope".to_owned(), Value::String(scope_str.clone()));
        }
        let seed_token: OAuthTokenResponse = serde_json::from_value(seed_json)?;
        let granted_scopes: Vec<String> = scopes
            .as_deref()
            .map_or_default(|s| s.split_whitespace().map(ToOwned::to_owned).collect());
        let recorded_server = issuer.clone().unwrap_or_else(|| token_endpoint.clone());
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let stored_creds = StoredCredentials::new(
            client_id.clone(),
            Some(seed_token),
            granted_scopes,
            Some(now_secs),
        )
        .with_issuer(Some(recorded_server));
        manager.set_credential_store(MemoryCredentialStore::with_credentials(stored_creds));

        let refreshed_resp = match manager.refresh_token().await {
            Ok(resp) => resp,
            Err(err) => {
                let err_msg = format!("refresh failed: {err}");
                store
                    .set_credential_error(server.id, owner, Some(&err_msg))
                    .await
                    .ok();
                return Err(AuthError::UpstreamOAuth(err_msg));
            }
        };

        let fields: TokenFields = serde_json::from_value(serde_json::to_value(&refreshed_resp)?)?;
        let new_expires = fields
            .expires_in
            .map(|secs| Utc::now() + Duration::seconds(secs));
        let updated = CredentialPayload::OAuth21 {
            access_token: fields.access_token,
            refresh_token: fields.refresh_token.or(Some(rt)),
            token_type: if fields.token_type.is_empty() {
                token_type
            } else {
                fields.token_type
            },
            expires_at: new_expires,
            token_endpoint,
            client_id,
            client_secret,
            scopes: fields.scope.or(scopes),
            token_endpoint_auth_method,
            issuer,
        };
        store
            .upsert_credential(vault, server.id, owner, &updated)
            .await?;
        Ok(Some(updated))
    }
}

pub fn client_metadata_document(public_url: &str) -> Value {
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
    let base_url = server
        .oauth_config
        .resource_url
        .as_deref()
        .unwrap_or(mcp_url);

    let challenge = probe_post_challenge(http, mcp_url).await;

    let mut manager = AuthorizationManager::new(base_url)
        .await
        .map_err(|e| map_rmcp_auth_err(&e))?;
    manager.set_allow_missing_response_issuer(true);

    let resolution = manager
        .resolve_metadata_from_challenge(challenge.as_deref())
        .await
        .map_err(|e| map_rmcp_auth_err(&e))?;
    if !resolution.source.is_discovered() {
        return Err(AuthError::UpstreamOAuth(format!(
            "failed to discover oauth metadata for {mcp_url}"
        )));
    }
    let metadata = resolution.metadata;
    manager.set_metadata(metadata.clone());

    let state_store = CaptureStateStore::default();
    manager.set_state_store(state_store.clone());

    let base_public = public_url.trim_end_matches('/');
    let redirect_uri = format!("{base_public}/auth/upstream/callback");
    let cimd_url = base_public
        .starts_with("https://")
        .then(|| format!("{base_public}/.well-known/oauth-client.json"));
    let supports_cimd = metadata
        .additional_fields
        .get("client_id_metadata_document_supported")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && cimd_url.is_some();

    let mut request = AuthorizationRequest::new(&redirect_uri)
        .with_initial_scope_selection()
        .with_client_name(format!("MCPs ({})", server.slug));

    if base_public.starts_with("https://") {
        request = request.with_application_type("web");
    }

    let env_client = env_oauth_client(&server.slug);
    let configured_scopes = if !server.oauth_config.scopes.is_empty() {
        server.oauth_config.scopes.clone()
    } else if let Some(env) = &env_client {
        env.scopes.clone()
    } else {
        Vec::new()
    };
    if !configured_scopes.is_empty() {
        request = request.with_scopes(configured_scopes.clone());
    }

    let mut resolved_client_secret: Option<String> = None;
    let mut resolved_auth_method: Option<String> = None;
    let mut should_cache_public_dcr = false;

    if let Some(cid) = server
        .oauth_config
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        request = request.with_preregistered_client(cid);
        if let Some(raw_secret) = server
            .oauth_config
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let secret = decrypt_oauth_secret(vault, server.id, raw_secret)?;
            request = request.with_client_secret(secret.clone());
            resolved_client_secret = Some(secret);
        }
    } else if let Some(env) = env_client {
        request = request.with_preregistered_client(env.client_id);
        if let Some(secret) = env.client_secret {
            request = request.with_client_secret(secret.clone());
            resolved_client_secret = Some(secret);
        }
    } else if supports_cimd && let Some(url) = cimd_url {
        request = request.with_client_metadata_url(url);
        resolved_auth_method = Some("none".to_owned());
    } else if let Some((cid, secret, auth_method)) =
        load_cached_dcr(store, vault, server.id, &redirect_uri).await?
    {
        request = request.with_preregistered_client(cid);
        if let Some(s) = secret {
            request = request.with_client_secret(s.clone());
            resolved_client_secret = Some(s);
        }
        resolved_auth_method = auth_method;
    } else if let Some(reg_url) = metadata.registration_endpoint.as_deref() {
        if let Some(conf_method) = confidential_dcr_method(&metadata) {
            let registered = register_confidential_client(
                http,
                reg_url,
                &server.slug,
                base_public,
                &redirect_uri,
                conf_method,
                &metadata,
            )
            .await?;
            save_cached_dcr(
                store,
                vault,
                server.id,
                &redirect_uri,
                &registered.client_id,
                registered.client_secret.as_deref(),
                Some(&registered.token_endpoint_auth_method),
            )
            .await;
            request = request.with_preregistered_client(registered.client_id);
            if let Some(secret) = registered.client_secret {
                request = request.with_client_secret(secret.clone());
                resolved_client_secret = Some(secret);
            }
            resolved_auth_method = Some(registered.token_endpoint_auth_method);
        } else {
            should_cache_public_dcr = true;
            resolved_auth_method = Some("none".to_owned());
        }
    } else {
        return Err(AuthError::ManualClientRequired);
    }

    let session = AuthorizationSession::new(manager, request)
        .await
        .map_err(|(_, err)| map_session_err(&err))?;

    let (client_id, _) = session
        .get_credentials()
        .await
        .map_err(|e| map_rmcp_auth_err(&e))?;

    if should_cache_public_dcr {
        save_cached_dcr(
            store,
            vault,
            server.id,
            &redirect_uri,
            &client_id,
            None,
            Some("none"),
        )
        .await;
    }

    let stored_state = state_store
        .take()
        .await
        .ok_or_else(|| AuthError::UpstreamOAuth("missing generated oauth state".to_owned()))?;
    let csrf_token = stored_state.csrf_token.clone();

    let effective_auth_method = resolved_auth_method.or_else(|| {
        Some(infer_auth_method(&metadata, resolved_client_secret.is_some()).to_owned())
    });

    let flow = SavedUpstreamFlow {
        stored_state,
        metadata,
        client_id,
        client_secret: resolved_client_secret,
        redirect_uri,
        scopes: configured_scopes,
        base_url: base_url.to_owned(),
        token_endpoint_auth_method: effective_auth_method,
    };
    let flow_json = serde_json::to_string(&flow)?;
    store
        .store_upstream_oauth_state(
            vault,
            &csrf_token,
            server.id,
            user_id,
            &flow_json,
            return_to,
        )
        .await?;

    let mut auth_url = url::Url::parse(session.get_authorization_url())?;
    if server.oauth_config.omit_resource_param {
        let kept: Vec<(String, String)> = auth_url
            .query_pairs()
            .filter(|(k, _)| k != "resource")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        auth_url.set_query(None);
        let mut pairs = auth_url.query_pairs_mut();
        for (k, v) in kept {
            pairs.append_pair(&k, &v);
        }
    }
    if !server.oauth_config.extra_auth_params.is_empty() {
        let mut pairs = auth_url.query_pairs_mut();
        for (k, v) in &server.oauth_config.extra_auth_params {
            pairs.append_pair(k, v);
        }
    }

    Ok(auth_url.to_string())
}

pub async fn finish_upstream_oauth(
    store: &Store,
    vault: &Vault,
    code: &str,
    state: &str,
    iss: Option<&str>,
    user_id: Uuid,
) -> Result<(Server, String)> {
    let oauth_state = store
        .consume_upstream_oauth_state(vault, state, user_id)
        .await?
        .ok_or_else(|| AuthError::BadRequest("invalid or expired oauth state".to_owned()))?;

    let server = store
        .get_server_by_id(oauth_state.server_id)
        .await?
        .ok_or_else(|| AuthError::BadRequest("server not found".to_owned()))?;

    let flow: SavedUpstreamFlow = serde_json::from_str(&oauth_state.code_verifier)
        .map_err(|_| AuthError::UpstreamOAuth("invalid stored oauth flow state".to_owned()))?;

    let mut manager = AuthorizationManager::new(&flow.base_url)
        .await
        .map_err(|e| map_rmcp_auth_err(&e))?;
    manager.set_allow_missing_issuer(true);
    manager.set_allow_missing_response_issuer(true);
    manager.set_metadata(flow.metadata.clone());
    manager.set_state_store(CaptureStateStore::with_state(flow.stored_state));
    manager.set_credential_store(MemoryCredentialStore::default());

    let mut client_cfg = OAuthClientConfig::new(flow.client_id.clone(), flow.redirect_uri.clone())
        .with_scopes(flow.scopes);
    if let Some(secret) = &flow.client_secret {
        client_cfg = client_cfg.with_client_secret(secret.clone());
    }
    manager
        .configure_client(client_cfg)
        .map_err(|e| map_rmcp_auth_err(&e))?;

    let token_resp = manager
        .exchange_code_for_token_with_issuer(code, state, iss)
        .await
        .map_err(|e| map_rmcp_auth_err(&e))?;

    let fields: TokenFields = serde_json::from_value(serde_json::to_value(&token_resp)?)?;
    let expires_at = fields
        .expires_in
        .map(|secs| Utc::now() + Duration::seconds(secs));

    let payload = CredentialPayload::OAuth21 {
        access_token: fields.access_token,
        refresh_token: fields.refresh_token,
        token_type: fields.token_type,
        expires_at,
        token_endpoint: flow.metadata.token_endpoint,
        client_id: flow.client_id,
        client_secret: flow.client_secret,
        scopes: fields.scope,
        token_endpoint_auth_method: flow.token_endpoint_auth_method,
        issuer: flow.metadata.issuer,
    };

    let owner = CredOwner::for_server(&server, user_id);
    store
        .upsert_credential(vault, server.id, owner, &payload)
        .await?;

    Ok((server, oauth_state.return_to))
}

async fn probe_post_challenge(http: &reqwest::Client, mcp_url: &str) -> Option<String> {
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
    let resp = http
        .post(mcp_url)
        .header(http::header::ACCEPT, "application/json, text/event-stream")
        .json(&init_payload)
        .send()
        .await
        .ok()?;
    if resp.status() != http::StatusCode::UNAUTHORIZED {
        return None;
    }
    resp.headers()
        .get(http::header::WWW_AUTHENTICATE)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned)
}

fn confidential_dcr_method(metadata: &AuthorizationMetadata) -> Option<&'static str> {
    let methods = metadata
        .additional_fields
        .get("token_endpoint_auth_methods_supported")
        .and_then(Value::as_array)?;
    if methods.is_empty() || methods.iter().any(|m| m.as_str() == Some("none")) {
        return None;
    }
    if methods
        .iter()
        .any(|m| m.as_str() == Some("client_secret_post"))
    {
        return Some("client_secret_post");
    }
    if methods
        .iter()
        .any(|m| m.as_str() == Some("client_secret_basic"))
    {
        return Some("client_secret_basic");
    }
    None
}

fn infer_auth_method(metadata: &AuthorizationMetadata, has_secret: bool) -> &'static str {
    if !has_secret {
        return "none";
    }
    let uses_post = metadata
        .additional_fields
        .get("token_endpoint_auth_methods_supported")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            let has_basic = arr
                .iter()
                .any(|m| m.as_str() == Some("client_secret_basic"));
            let has_post = arr.iter().any(|m| m.as_str() == Some("client_secret_post"));
            has_post && !has_basic
        });
    if uses_post {
        "client_secret_post"
    } else {
        "client_secret_basic"
    }
}

struct RegisteredConfidentialClient {
    client_id: String,
    client_secret: Option<String>,
    token_endpoint_auth_method: String,
}

async fn register_confidential_client(
    http: &reqwest::Client,
    reg_url: &str,
    slug: &str,
    base_public: &str,
    redirect_uri: &str,
    auth_method: &str,
    metadata: &AuthorizationMetadata,
) -> Result<RegisteredConfidentialClient> {
    let mut grant_types = vec!["authorization_code".to_owned()];
    let supports_refresh = metadata
        .additional_fields
        .get("grant_types_supported")
        .and_then(Value::as_array)
        .is_none_or(|arr| {
            arr.is_empty() || arr.iter().any(|g| g.as_str() == Some("refresh_token"))
        });
    if supports_refresh {
        grant_types.push("refresh_token".to_owned());
    }

    let body = ConfidentialDcrRequest {
        client_name: format!("MCPs ({slug})"),
        client_uri: base_public.to_owned(),
        redirect_uris: vec![redirect_uri.to_owned()],
        grant_types,
        response_types: vec!["code".to_owned()],
        token_endpoint_auth_method: auth_method.to_owned(),
    };
    let resp = http
        .post(reg_url)
        .header(http::header::ACCEPT, "application/json")
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AuthError::UpstreamOAuth(format!(
            "dynamic client registration failed ({status}): {text}"
        )));
    }
    let dcr: ConfidentialDcrResponse = resp.json().await?;
    Ok(RegisteredConfidentialClient {
        client_id: dcr.client_id,
        client_secret: dcr.client_secret.filter(|s| !s.is_empty()),
        token_endpoint_auth_method: dcr
            .token_endpoint_auth_method
            .unwrap_or_else(|| auth_method.to_owned()),
    })
}

async fn load_cached_dcr(
    store: &Store,
    vault: &Vault,
    server_id: Uuid,
    redirect_uri: &str,
) -> Result<Option<(String, Option<String>, Option<String>)>> {
    let Some(cached) = store
        .get_setting(&format!("oauth_dcr:{server_id}:{redirect_uri}"))
        .await?
    else {
        return Ok(None);
    };
    let Some(cid) = cached
        .get("client_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let secret = match cached
        .get("client_secret")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        Some(stored) => Some(decrypt_oauth_secret(vault, server_id, stored)?),
        None => None,
    };
    let auth_method = cached
        .get("token_endpoint_auth_method")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    Ok(Some((cid.to_owned(), secret, auth_method)))
}

async fn save_cached_dcr(
    store: &Store,
    vault: &Vault,
    server_id: Uuid,
    redirect_uri: &str,
    client_id: &str,
    client_secret: Option<&str>,
    auth_method: Option<&str>,
) {
    let encrypted_secret = client_secret
        .filter(|s| !s.is_empty())
        .and_then(|s| encrypt_oauth_secret(vault, server_id, s).ok());
    store
        .set_setting(
            &format!("oauth_dcr:{server_id}:{redirect_uri}"),
            &json!({
                "client_id": client_id,
                "client_secret": encrypted_secret,
                "token_endpoint_auth_method": auth_method,
            }),
        )
        .await
        .ok();
}

fn map_rmcp_auth_err(err: &RmcpAuthError) -> AuthError {
    AuthError::UpstreamOAuth(err.to_string())
}

fn map_session_err(err: &RmcpAuthError) -> AuthError {
    if let RmcpAuthError::RegistrationFailed(msg) = err
        && msg.to_ascii_lowercase().contains("not supported")
    {
        return AuthError::ManualClientRequired;
    }
    AuthError::UpstreamOAuth(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_client_metadata_document_for_cimd() {
        let doc = client_metadata_document("https://mcps.minocorp.io/");
        assert_eq!(
            doc.get("client_id").and_then(Value::as_str),
            Some("https://mcps.minocorp.io/.well-known/oauth-client.json")
        );
        assert_eq!(
            doc.get("redirect_uris")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str),
            Some("https://mcps.minocorp.io/auth/upstream/callback")
        );
        assert_eq!(
            doc.get("token_endpoint_auth_method")
                .and_then(Value::as_str),
            Some("none")
        );
    }

    #[test]
    fn derives_env_oauth_prefix() {
        assert_eq!(env_oauth_prefix("slack"), "MCPS_OAUTH_SLACK");
        assert_eq!(
            env_oauth_prefix("google-workspace"),
            "MCPS_OAUTH_GOOGLE_WORKSPACE"
        );
    }

    #[test]
    fn encrypts_and_decrypts_oauth_client_secret() {
        let vault = Vault::from_bytes([9u8; 32]);
        let sid = Uuid::new_v4();
        let enc = encrypt_oauth_secret(&vault, sid, "super-secret").unwrap();
        assert!(enc.starts_with("enc:v1:"));
        assert_ne!(enc, "super-secret");
        assert_eq!(
            decrypt_oauth_secret(&vault, sid, &enc).unwrap(),
            "super-secret"
        );
        assert_eq!(
            decrypt_oauth_secret(&vault, sid, "legacy-plaintext").unwrap(),
            "legacy-plaintext"
        );
        assert!(decrypt_oauth_secret(&vault, Uuid::new_v4(), &enc).is_err());
    }

    #[test]
    fn detects_confidential_dcr_requirement() {
        let mut meta = AuthorizationMetadata::default();
        assert_eq!(confidential_dcr_method(&meta), None);

        meta.additional_fields.insert(
            "token_endpoint_auth_methods_supported".to_owned(),
            json!(["client_secret_post", "client_secret_basic"]),
        );
        assert_eq!(confidential_dcr_method(&meta), Some("client_secret_post"));

        meta.additional_fields.insert(
            "token_endpoint_auth_methods_supported".to_owned(),
            json!(["none", "client_secret_post"]),
        );
        assert_eq!(confidential_dcr_method(&meta), None);
    }
}
