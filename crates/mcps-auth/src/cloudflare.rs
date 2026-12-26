use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use http::HeaderMap;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::Deserialize;
use tokio::sync::{Mutex, RwLock};

use crate::{
    AuthError, Result,
    provider::{AuthMode, IdentityProvider, VerifiedIdentity, extract_cookie},
};

const JWKS_TTL: Duration = Duration::from_secs(3600);
const REFRESH_COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Debug, Deserialize)]
struct CloudflareClaims {
    email: Option<String>,
    sub: String,
}

struct CachedJwks {
    jwks: JwkSet,
    fetched_at: Instant,
}

pub struct CloudflareProvider {
    team_domain: String,
    expected_aud: String,
    jwks_url: String,
    issuer: String,
    http: reqwest::Client,
    cache: Arc<RwLock<Option<CachedJwks>>>,
    refresh_lock: Arc<Mutex<Option<Instant>>>,
}

impl CloudflareProvider {
    pub fn new(team_domain: &str, expected_aud: String, http: reqwest::Client) -> Self {
        let normalized = team_domain
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_owned();
        let issuer = format!("https://{normalized}");
        let jwks_url = format!("{issuer}/cdn-cgi/access/certs");
        Self {
            team_domain: normalized,
            expected_aud,
            jwks_url,
            issuer,
            http,
            cache: Arc::new(RwLock::new(None)),
            refresh_lock: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_endpoints(
        issuer: String,
        jwks_url: String,
        expected_aud: String,
        http: reqwest::Client,
    ) -> Self {
        Self {
            team_domain: issuer.clone(),
            expected_aud,
            jwks_url,
            issuer,
            http,
            cache: Arc::new(RwLock::new(None)),
            refresh_lock: Arc::new(Mutex::new(None)),
        }
    }

    pub fn team_domain(&self) -> &str {
        &self.team_domain
    }

    async fn get_key(&self, kid: &str) -> Result<DecodingKey> {
        if let Some(key) = self.lookup_cached_key(kid, false).await? {
            return Ok(key);
        }
        self.refresh_jwks(true).await?;
        self.lookup_cached_key(kid, true)
            .await?
            .ok_or_else(|| AuthError::Unauthorized(format!("unknown jwk kid: {kid}")))
    }

    async fn lookup_cached_key(&self, kid: &str, ignore_ttl: bool) -> Result<Option<DecodingKey>> {
        let guard = self.cache.read().await;
        let Some(entry) = guard.as_ref() else {
            return Ok(None);
        };
        if !ignore_ttl && entry.fetched_at.elapsed() >= JWKS_TTL {
            return Ok(None);
        }
        let Some(jwk) = entry.jwks.find(kid) else {
            return Ok(None);
        };
        let key = DecodingKey::from_jwk(jwk)
            .map_err(|e| AuthError::Unauthorized(format!("invalid jwk: {e}")))?;
        Ok(Some(key))
    }

    async fn refresh_jwks(&self, force: bool) -> Result<()> {
        let mut last_refresh = self.refresh_lock.lock().await;
        if force
            && let Some(prev) = *last_refresh
            && prev.elapsed() < REFRESH_COOLDOWN
        {
            return Ok(());
        }
        let response = self.http.get(&self.jwks_url).send().await?;
        if !response.status().is_success() {
            return Err(AuthError::Unauthorized(format!(
                "jwks fetch failed: {}",
                response.status()
            )));
        }
        let jwks: JwkSet = response.json().await?;
        let mut guard = self.cache.write().await;
        *guard = Some(CachedJwks {
            jwks,
            fetched_at: Instant::now(),
        });
        *last_refresh = Some(Instant::now());
        Ok(())
    }

    pub async fn verify_jwt(&self, token: &str) -> Result<VerifiedIdentity> {
        let header = decode_header(token)
            .map_err(|e| AuthError::Unauthorized(format!("invalid jwt header: {e}")))?;
        let kid = header
            .kid
            .ok_or_else(|| AuthError::Unauthorized("missing kid in jwt".to_owned()))?;
        let decoding_key = self.get_key(&kid).await?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.expected_aud]);

        let token_data = decode::<CloudflareClaims>(token, &decoding_key, &validation)
            .map_err(|e| AuthError::Unauthorized(format!("jwt verification failed: {e}")))?;

        let email = token_data
            .claims
            .email
            .filter(|e| !e.trim().is_empty())
            .ok_or_else(|| AuthError::Unauthorized("jwt missing email claim".to_owned()))?;

        let name = email.split('@').next().unwrap_or("user").to_owned();
        Ok(VerifiedIdentity {
            email,
            name,
            source: "cloudflare".to_owned(),
            external_id: Some(token_data.claims.sub),
        })
    }
}

#[async_trait]
impl IdentityProvider for CloudflareProvider {
    async fn authenticate(&self, headers: &HeaderMap) -> Result<Option<VerifiedIdentity>> {
        let header_token = headers
            .get("cf-access-jwt-assertion")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let token = header_token.or_else(|| extract_cookie(headers, "CF_Authorization"));
        let Some(jwt) = token else {
            return Ok(None);
        };
        let identity = self.verify_jwt(&jwt).await?;
        Ok(Some(identity))
    }

    fn mode(&self) -> AuthMode {
        AuthMode::Cloudflare
    }
}
