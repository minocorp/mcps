use std::collections::HashMap;

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use tokio::sync::RwLock;

use crate::{
    AuthError, Result,
    provider::{AuthMode, IdentityProvider, VerifiedIdentity, extract_cookie},
};

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "mcps_session";

#[derive(Debug, Clone)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub public_url: String,
    pub cookie_secret: [u8; 32],
}

#[derive(Debug, Clone, Deserialize)]
struct DiscoveryDoc {
    #[serde(rename = "authorization_endpoint")]
    authorization: String,
    #[serde(rename = "token_endpoint")]
    token: String,
    #[serde(rename = "userinfo_endpoint")]
    userinfo: Option<String>,
}

#[derive(Debug, Clone)]
struct PendingOidcState {
    code_verifier: String,
    return_to: String,
    expires_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SessionCookiePayload {
    email: String,
    name: String,
    sub: String,
    exp: i64,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    id_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UserInfo {
    sub: String,
    email: Option<String>,
    name: Option<String>,
}

pub struct OidcProvider {
    config: OidcConfig,
    http: reqwest::Client,
    discovery: RwLock<Option<DiscoveryDoc>>,
    pending: RwLock<HashMap<String, PendingOidcState>>,
}

impl OidcProvider {
    pub fn new(config: OidcConfig, http: reqwest::Client) -> Self {
        Self {
            config,
            http,
            discovery: RwLock::new(None),
            pending: RwLock::new(HashMap::new()),
        }
    }

    async fn discover(&self) -> Result<DiscoveryDoc> {
        if let Some(doc) = self.discovery.read().await.as_ref() {
            return Ok(doc.clone());
        }
        let well_known = format!(
            "{}/.well-known/openid-configuration",
            self.config.issuer.trim_end_matches('/')
        );
        let resp = self.http.get(&well_known).send().await?;
        if !resp.status().is_success() {
            return Err(AuthError::Unauthorized(format!(
                "oidc discovery failed: {}",
                resp.status()
            )));
        }
        let doc: DiscoveryDoc = resp.json().await?;
        *self.discovery.write().await = Some(doc.clone());
        Ok(doc)
    }

    pub async fn start_login(&self, return_to: &str) -> Result<String> {
        let doc = self.discover().await?;
        let state = mcps_core::crypto::random_urlsafe(24)?;
        let verifier = mcps_core::crypto::random_urlsafe(32)?;
        let challenge = mcps_core::crypto::sha256_base64url(verifier.as_bytes());
        let redirect_uri = format!(
            "{}/auth/oidc/callback",
            self.config.public_url.trim_end_matches('/')
        );

        let mut guard = self.pending.write().await;
        let now = Utc::now();
        guard.retain(|_, v| v.expires_at > now);
        guard.insert(
            state.clone(),
            PendingOidcState {
                code_verifier: verifier,
                return_to: return_to.to_owned(),
                expires_at: now + Duration::minutes(10),
            },
        );
        drop(guard);

        let mut auth_url = url::Url::parse(&doc.authorization)?;
        auth_url
            .query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.config.client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("scope", "openid email profile")
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");

        Ok(auth_url.to_string())
    }

    pub async fn finish_login(&self, code: &str, state: &str) -> Result<(String, String)> {
        let pending = self
            .pending
            .write()
            .await
            .remove(state)
            .ok_or_else(|| AuthError::BadRequest("invalid or expired oidc state".to_owned()))?;
        if pending.expires_at <= Utc::now() {
            return Err(AuthError::BadRequest("expired oidc state".to_owned()));
        }

        let doc = self.discover().await?;
        let redirect_uri = format!(
            "{}/auth/oidc/callback",
            self.config.public_url.trim_end_matches('/')
        );

        let resp = self
            .http
            .post(&doc.token)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri.as_str()),
                ("client_id", self.config.client_id.as_str()),
                ("client_secret", self.config.client_secret.as_str()),
                ("code_verifier", pending.code_verifier.as_str()),
            ])
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(AuthError::Unauthorized(format!(
                "oidc token exchange failed: {}",
                resp.status()
            )));
        }
        let tokens: TokenResponse = resp.json().await?;
        let user_info = self.resolve_user_info(&doc, &tokens).await?;
        let email = user_info
            .email
            .filter(|e| !e.trim().is_empty())
            .ok_or_else(|| AuthError::Unauthorized("oidc account missing email".to_owned()))?;
        let name = user_info
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| email.split('@').next().unwrap_or("user").to_owned());

        let cookie_val = self.sign_session(&SessionCookiePayload {
            email,
            name,
            sub: user_info.sub,
            exp: (Utc::now() + Duration::days(7)).timestamp(),
        })?;

        Ok((cookie_val, pending.return_to))
    }

    async fn resolve_user_info(
        &self,
        doc: &DiscoveryDoc,
        tokens: &TokenResponse,
    ) -> Result<UserInfo> {
        if let Some(endpoint) = &doc.userinfo {
            let resp = self
                .http
                .get(endpoint)
                .bearer_auth(&tokens.access_token)
                .send()
                .await?;
            if resp.status().is_success() {
                return Ok(resp.json::<UserInfo>().await?);
            }
        }
        if let Some(id_token) = &tokens.id_token {
            let mut parts = id_token.split('.');
            let _ = parts.next();
            if let Some(payload_b64) = parts.next()
                && let Ok(bytes) = URL_SAFE_NO_PAD.decode(payload_b64)
                && let Ok(info) = serde_json::from_slice::<UserInfo>(&bytes)
            {
                return Ok(info);
            }
        }
        Err(AuthError::Unauthorized(
            "could not resolve oidc user info".to_owned(),
        ))
    }

    fn sign_session(&self, payload: &SessionCookiePayload) -> Result<String> {
        let json = serde_json::to_vec(payload)?;
        let encoded = URL_SAFE_NO_PAD.encode(&json);
        let mut mac = HmacSha256::new_from_slice(&self.config.cookie_secret)
            .map_err(|_| AuthError::Unauthorized("hmac init failed".to_owned()))?;
        mac.update(encoded.as_bytes());
        let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        Ok(format!("{encoded}.{sig}"))
    }

    fn verify_session(&self, cookie: &str) -> Option<SessionCookiePayload> {
        let (encoded, sig_b64) = cookie.split_once('.')?;
        let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64).ok()?;
        let mut mac = HmacSha256::new_from_slice(&self.config.cookie_secret).ok()?;
        mac.update(encoded.as_bytes());
        let expected = mac.finalize().into_bytes();
        let valid: bool = expected.as_slice().ct_eq(sig_bytes.as_slice()).into();
        if !valid {
            return None;
        }
        let json = URL_SAFE_NO_PAD.decode(encoded).ok()?;
        let payload: SessionCookiePayload = serde_json::from_slice(&json).ok()?;
        if payload.exp <= Utc::now().timestamp() {
            return None;
        }
        Some(payload)
    }
}

#[async_trait]
impl IdentityProvider for OidcProvider {
    async fn authenticate(&self, headers: &HeaderMap) -> Result<Option<VerifiedIdentity>> {
        let Some(cookie) = extract_cookie(headers, SESSION_COOKIE_NAME) else {
            return Ok(None);
        };
        let Some(payload) = self.verify_session(&cookie) else {
            return Ok(None);
        };
        Ok(Some(VerifiedIdentity {
            email: payload.email,
            name: payload.name,
            source: "oidc".to_owned(),
            external_id: Some(payload.sub),
        }))
    }

    fn mode(&self) -> AuthMode {
        AuthMode::Oidc
    }
}
