pub mod cloudflare;
pub mod downstream;
pub mod local;
pub mod oidc;
pub mod provider;
pub mod providers;
pub mod upstream;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, AuthError>;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("invalid request: {0}")]
    BadRequest(String),
    #[error("oauth upstream error: {0}")]
    UpstreamOAuth(String),
    #[error("upstream authorization server requires manual OAuth client credentials")]
    ManualClientRequired,
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("store error: {0}")]
    Store(#[from] mcps_store::StoreError),
    #[error("core error: {0}")]
    Core(#[from] mcps_core::CoreError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("url error: {0}")]
    Url(#[from] url::ParseError),
}
