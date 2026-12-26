use async_trait::async_trait;
use http::HeaderMap;

use crate::{
    AuthError, Result,
    provider::{AuthMode, IdentityProvider, VerifiedIdentity},
};

pub struct LocalProvider {
    email: String,
    name: String,
}

impl LocalProvider {
    pub fn new(email: String, name: String) -> Self {
        Self { email, name }
    }
}

impl Default for LocalProvider {
    fn default() -> Self {
        Self {
            email: "local@localhost".to_owned(),
            name: "Local Admin".to_owned(),
        }
    }
}

#[async_trait]
impl IdentityProvider for LocalProvider {
    async fn authenticate(&self, headers: &HeaderMap) -> Result<Option<VerifiedIdentity>> {
        verify_local_host(headers)?;
        Ok(Some(VerifiedIdentity {
            email: self.email.clone(),
            name: self.name.clone(),
            source: "local".to_owned(),
            external_id: Some("local".to_owned()),
        }))
    }

    fn mode(&self) -> AuthMode {
        AuthMode::Local
    }
}

pub fn verify_local_host(headers: &HeaderMap) -> Result<()> {
    if let Some(host_val) = headers
        .get(http::header::HOST)
        .and_then(|v| v.to_str().ok())
    {
        let host_only = host_val.split(':').next().unwrap_or("");
        let is_loopback = matches!(host_only, "127.0.0.1" | "localhost" | "[::1]");
        if !is_loopback {
            return Err(AuthError::Forbidden(format!(
                "non-loopback host rejected in local mode: {host_val}"
            )));
        }
    }
    Ok(())
}

pub fn verify_local_csrf(headers: &HeaderMap) -> Result<()> {
    verify_local_host(headers)?;
    if let Some(sec_site) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok())
        && !matches!(sec_site, "same-origin" | "none")
    {
        return Err(AuthError::Forbidden(format!(
            "cross-site request blocked: {sec_site}"
        )));
    }
    if let Some(origin) = headers
        .get(http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
    {
        let parsed = url::Url::parse(origin)
            .map_err(|_| AuthError::Forbidden("invalid origin".to_owned()))?;
        let host = parsed.host_str().unwrap_or("");
        if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
            return Err(AuthError::Forbidden(format!(
                "cross-origin request blocked: {origin}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use http::{HeaderMap, HeaderValue};

    use super::*;

    #[test]
    fn blocks_cross_origin_in_local_mode() {
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::HOST,
            HeaderValue::from_static("127.0.0.1:4242"),
        );
        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert!(verify_local_csrf(&headers).is_err());

        headers.insert(
            http::header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:4242"),
        );
        assert!(verify_local_csrf(&headers).is_ok());
    }
}
