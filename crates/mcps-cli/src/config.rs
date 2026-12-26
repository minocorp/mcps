use std::net::SocketAddr;

use anyhow::{Context, Result, bail};
use mcps_auth::provider::AuthMode;
use mcps_core::crypto::Vault;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub(crate) struct ServeConfig {
    pub(crate) listen: SocketAddr,
    pub(crate) public_url: String,
    pub(crate) database_url: String,
    pub(crate) vault: Vault,
    pub(crate) cookie_secret: [u8; 32],
    pub(crate) auth_mode: AuthMode,
    pub(crate) admin_emails: Vec<String>,
    pub(crate) allow_stdio: bool,
    pub(crate) cf_team_domain: Option<String>,
    pub(crate) cf_aud: Option<String>,
    pub(crate) oidc_issuer: Option<String>,
    pub(crate) oidc_client_id: Option<String>,
    pub(crate) oidc_client_secret: Option<String>,
    pub(crate) otlp_endpoint: Option<String>,
}

impl ServeConfig {
    pub(crate) fn from_env(listen_override: Option<SocketAddr>) -> Result<Self> {
        let listen = match listen_override {
            Some(addr) => addr,
            None => std::env::var("MCPS_LISTEN")
                .unwrap_or_else(|_| "0.0.0.0:4242".to_owned())
                .parse()
                .context("invalid MCPS_LISTEN address")?,
        };

        let public_url = std::env::var("MCPS_PUBLIC_URL")
            .unwrap_or_else(|_| format!("http://127.0.0.1:{}", listen.port()))
            .trim_end_matches('/')
            .to_owned();

        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL is required")?;

        let master_key_raw =
            std::env::var("MCPS_MASTER_KEY").context("MCPS_MASTER_KEY is required")?;
        let vault = Vault::from_key_material(&master_key_raw)?;

        let mut hasher = Sha256::new();
        hasher.update(b"mcps:cookie-secret:v1:");
        hasher.update(master_key_raw.as_bytes());
        let cookie_secret: [u8; 32] = hasher.finalize().into();

        let auth_raw = std::env::var("MCPS_AUTH").unwrap_or_else(|_| "local".to_owned());
        let auth_mode = AuthMode::parse(&auth_raw)
            .ok_or_else(|| anyhow::anyhow!("invalid MCPS_AUTH: {auth_raw}"))?;

        let admin_emails: Vec<String> = std::env::var("MCPS_ADMIN_EMAILS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();

        let allow_stdio = std::env::var("MCPS_ALLOW_STDIO")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));

        let cf_team_domain = env_non_empty("MCPS_CF_TEAM_DOMAIN");
        let cf_aud = env_non_empty("MCPS_CF_AUD");
        let oidc_issuer = env_non_empty("MCPS_OIDC_ISSUER");
        let oidc_client_id = env_non_empty("MCPS_OIDC_CLIENT_ID");
        let oidc_client_secret = env_non_empty("MCPS_OIDC_CLIENT_SECRET");
        let otlp_endpoint = env_non_empty("OTEL_EXPORTER_OTLP_ENDPOINT");

        match auth_mode {
            AuthMode::Local => {}
            AuthMode::Cloudflare => {
                if cf_team_domain.is_none() || cf_aud.is_none() {
                    bail!(
                        "MCPS_CF_TEAM_DOMAIN and MCPS_CF_AUD are required when MCPS_AUTH=cloudflare"
                    );
                }
            }
            AuthMode::Oidc => {
                if oidc_issuer.is_none() || oidc_client_id.is_none() || oidc_client_secret.is_none()
                {
                    bail!(
                        "MCPS_OIDC_ISSUER, MCPS_OIDC_CLIENT_ID, and MCPS_OIDC_CLIENT_SECRET are required when MCPS_AUTH=oidc"
                    );
                }
            }
        }

        Ok(Self {
            listen,
            public_url,
            database_url,
            vault,
            cookie_secret,
            auth_mode,
            admin_emails,
            allow_stdio,
            cf_team_domain,
            cf_aud,
            oidc_issuer,
            oidc_client_id,
            oidc_client_secret,
            otlp_endpoint,
        })
    }
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}
