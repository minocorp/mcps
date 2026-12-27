use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use mcps_core::{
    crypto::{Vault, oauth_provider_secret_aad, provider_credential_aad},
    types::{CredOwner, CredentialPayload, OAuthProvider, validate_slug},
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store, StoreError};

#[derive(Debug, Clone)]
pub struct UpsertOAuthProviderInput {
    pub slug: String,
    pub display_name: String,
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: Option<String>,
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub default_extra_auth_params: BTreeMap<String, String>,
    pub omit_resource_param: bool,
    pub token_endpoint_auth_method: Option<String>,
    pub setup_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProviderCredentialMeta {
    pub id: Uuid,
    pub provider_slug: String,
    pub user_id: Option<Uuid>,
    pub expires_at: Option<DateTime<Utc>>,
    pub scopes: Option<String>,
    pub last_error: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl Store {
    pub async fn upsert_oauth_provider(
        &self,
        vault: &Vault,
        input: UpsertOAuthProviderInput,
    ) -> Result<OAuthProvider> {
        validate_slug(&input.slug)?;

        let existing = self.get_oauth_provider(&input.slug).await?;
        let encrypted_secret = match input.client_secret.as_deref().map(str::trim) {
            Some("") => None,
            Some(secret) => {
                let aad = oauth_provider_secret_aad(&input.slug);
                Some(vault.encrypt_prefixed_string(secret, &aad)?)
            }
            None => existing.and_then(|p| p.client_secret),
        };
        let client_id = input
            .client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let extra_params_json = serde_json::to_value(&input.default_extra_auth_params)?;

        sqlx::query(
            "INSERT INTO oauth_providers (
                slug, display_name, authorization_endpoint, token_endpoint, issuer,
                client_id, encrypted_client_secret, default_extra_auth_params,
                omit_resource_param, token_endpoint_auth_method, setup_url
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (slug) DO UPDATE SET
                display_name = EXCLUDED.display_name,
                authorization_endpoint = EXCLUDED.authorization_endpoint,
                token_endpoint = EXCLUDED.token_endpoint,
                issuer = EXCLUDED.issuer,
                client_id = EXCLUDED.client_id,
                encrypted_client_secret = EXCLUDED.encrypted_client_secret,
                default_extra_auth_params = EXCLUDED.default_extra_auth_params,
                omit_resource_param = EXCLUDED.omit_resource_param,
                token_endpoint_auth_method = EXCLUDED.token_endpoint_auth_method,
                setup_url = EXCLUDED.setup_url,
                updated_at = now()",
        )
        .bind(&input.slug)
        .bind(&input.display_name)
        .bind(&input.authorization_endpoint)
        .bind(&input.token_endpoint)
        .bind(&input.issuer)
        .bind(&client_id)
        .bind(&encrypted_secret)
        .bind(extra_params_json)
        .bind(input.omit_resource_param)
        .bind(&input.token_endpoint_auth_method)
        .bind(&input.setup_url)
        .execute(&self.pool)
        .await?;

        self.get_oauth_provider(&input.slug)
            .await?
            .ok_or_else(|| StoreError::NotFound(input.slug))
    }

    pub async fn get_oauth_provider(&self, slug: &str) -> Result<Option<OAuthProvider>> {
        let row = sqlx::query(
            "SELECT slug, display_name, authorization_endpoint, token_endpoint, issuer,
                    client_id, encrypted_client_secret, default_extra_auth_params,
                    omit_resource_param, token_endpoint_auth_method, setup_url,
                    created_at, updated_at
             FROM oauth_providers WHERE slug = $1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_provider).transpose()
    }

    pub async fn list_oauth_providers(&self) -> Result<Vec<OAuthProvider>> {
        let rows = sqlx::query(
            "SELECT slug, display_name, authorization_endpoint, token_endpoint, issuer,
                    client_id, encrypted_client_secret, default_extra_auth_params,
                    omit_resource_param, token_endpoint_auth_method, setup_url,
                    created_at, updated_at
             FROM oauth_providers ORDER BY slug ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_provider).collect()
    }

    pub async fn delete_oauth_provider(&self, slug: &str) -> Result<bool> {
        let rows = sqlx::query("DELETE FROM oauth_providers WHERE slug = $1")
            .bind(slug)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(rows > 0)
    }

    pub async fn upsert_provider_credential(
        &self,
        vault: &Vault,
        provider_slug: &str,
        owner: CredOwner,
        payload: &CredentialPayload,
    ) -> Result<()> {
        let aad = provider_credential_aad(provider_slug, owner);
        let encrypted = vault.encrypt_json(payload, &aad)?;
        let (expires_at, scopes) = match payload {
            CredentialPayload::Header { .. } => (None, None),
            CredentialPayload::OAuth21 {
                expires_at, scopes, ..
            } => (*expires_at, scopes.clone()),
        };
        let id = Uuid::now_v7();

        match owner {
            CredOwner::Shared => {
                sqlx::query(
                    "DELETE FROM provider_credentials WHERE provider_slug = $1 AND user_id IS NULL",
                )
                .bind(provider_slug)
                .execute(&self.pool)
                .await?;
                sqlx::query(
                    "INSERT INTO provider_credentials (id, provider_slug, user_id, encrypted_payload, expires_at, scopes, last_error, updated_at)
                     VALUES ($1, $2, NULL, $3, $4, $5, NULL, now())",
                )
                .bind(id)
                .bind(provider_slug)
                .bind(encrypted)
                .bind(expires_at)
                .bind(scopes)
                .execute(&self.pool)
                .await?;
            }
            CredOwner::Personal(user_id) => {
                sqlx::query(
                    "DELETE FROM provider_credentials WHERE provider_slug = $1 AND user_id = $2",
                )
                .bind(provider_slug)
                .bind(user_id)
                .execute(&self.pool)
                .await?;
                sqlx::query(
                    "INSERT INTO provider_credentials (id, provider_slug, user_id, encrypted_payload, expires_at, scopes, last_error, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, NULL, now())",
                )
                .bind(id)
                .bind(provider_slug)
                .bind(user_id)
                .bind(encrypted)
                .bind(expires_at)
                .bind(scopes)
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn get_provider_credential(
        &self,
        vault: &Vault,
        provider_slug: &str,
        owner: CredOwner,
    ) -> Result<Option<CredentialPayload>> {
        let encrypted: Option<Vec<u8>> = match owner {
            CredOwner::Shared => {
                sqlx::query_scalar(
                    "SELECT encrypted_payload FROM provider_credentials WHERE provider_slug = $1 AND user_id IS NULL",
                )
                .bind(provider_slug)
                .fetch_optional(&self.pool)
                .await?
            }
            CredOwner::Personal(user_id) => {
                sqlx::query_scalar(
                    "SELECT encrypted_payload FROM provider_credentials WHERE provider_slug = $1 AND user_id = $2",
                )
                .bind(provider_slug)
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?
            }
        };

        let Some(blob) = encrypted else {
            return Ok(None);
        };
        let aad = provider_credential_aad(provider_slug, owner);
        let payload: CredentialPayload = vault.decrypt_json(&blob, &aad)?;
        Ok(Some(payload))
    }

    pub async fn get_provider_credential_meta(
        &self,
        provider_slug: &str,
        owner: CredOwner,
    ) -> Result<Option<ProviderCredentialMeta>> {
        let row =
            match owner {
                CredOwner::Shared => sqlx::query(
                    "SELECT id, provider_slug, user_id, expires_at, scopes, last_error, updated_at
                     FROM provider_credentials WHERE provider_slug = $1 AND user_id IS NULL",
                )
                .bind(provider_slug)
                .fetch_optional(&self.pool)
                .await?,
                CredOwner::Personal(user_id) => sqlx::query(
                    "SELECT id, provider_slug, user_id, expires_at, scopes, last_error, updated_at
                     FROM provider_credentials WHERE provider_slug = $1 AND user_id = $2",
                )
                .bind(provider_slug)
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?,
            };

        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(ProviderCredentialMeta {
            id: row.try_get("id")?,
            provider_slug: row.try_get("provider_slug")?,
            user_id: row.try_get("user_id")?,
            expires_at: row.try_get("expires_at")?,
            scopes: row.try_get("scopes")?,
            last_error: row.try_get("last_error")?,
            updated_at: row.try_get("updated_at")?,
        }))
    }

    pub async fn set_provider_credential_error(
        &self,
        provider_slug: &str,
        owner: CredOwner,
        error: Option<&str>,
    ) -> Result<()> {
        match owner {
            CredOwner::Shared => {
                sqlx::query(
                    "UPDATE provider_credentials SET last_error = $2, updated_at = now()
                     WHERE provider_slug = $1 AND user_id IS NULL",
                )
                .bind(provider_slug)
                .bind(error)
                .execute(&self.pool)
                .await?;
            }
            CredOwner::Personal(user_id) => {
                sqlx::query(
                    "UPDATE provider_credentials SET last_error = $3, updated_at = now()
                     WHERE provider_slug = $1 AND user_id = $2",
                )
                .bind(provider_slug)
                .bind(user_id)
                .bind(error)
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn delete_provider_credential(
        &self,
        provider_slug: &str,
        owner: CredOwner,
    ) -> Result<bool> {
        let rows = match owner {
            CredOwner::Shared => sqlx::query(
                "DELETE FROM provider_credentials WHERE provider_slug = $1 AND user_id IS NULL",
            )
            .bind(provider_slug)
            .execute(&self.pool)
            .await?
            .rows_affected(),
            CredOwner::Personal(user_id) => sqlx::query(
                "DELETE FROM provider_credentials WHERE provider_slug = $1 AND user_id = $2",
            )
            .bind(provider_slug)
            .bind(user_id)
            .execute(&self.pool)
            .await?
            .rows_affected(),
        };
        Ok(rows > 0)
    }
}

fn row_to_provider(row: &sqlx::postgres::PgRow) -> Result<OAuthProvider> {
    let extra_json: serde_json::Value = row.try_get("default_extra_auth_params")?;
    Ok(OAuthProvider {
        slug: row.try_get("slug")?,
        display_name: row.try_get("display_name")?,
        authorization_endpoint: row.try_get("authorization_endpoint")?,
        token_endpoint: row.try_get("token_endpoint")?,
        issuer: row.try_get("issuer")?,
        client_id: row.try_get("client_id")?,
        client_secret: row.try_get("encrypted_client_secret")?,
        default_extra_auth_params: serde_json::from_value(extra_json).unwrap_or_default(),
        omit_resource_param: row.try_get("omit_resource_param")?,
        token_endpoint_auth_method: row.try_get("token_endpoint_auth_method")?,
        setup_url: row.try_get("setup_url")?,
        created_at: row.try_get::<DateTime<Utc>, _>("created_at")?,
        updated_at: row.try_get::<DateTime<Utc>, _>("updated_at")?,
    })
}
