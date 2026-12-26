use chrono::{DateTime, Utc};
use mcps_core::{
    crypto::{Vault, credential_aad},
    types::{CredOwner, CredentialPayload},
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store};

#[derive(Debug, Clone)]
pub struct CredentialMeta {
    pub id: Uuid,
    pub server_id: Uuid,
    pub user_id: Option<Uuid>,
    pub kind: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub scopes: Option<String>,
    pub last_error: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl Store {
    pub async fn upsert_credential(
        &self,
        vault: &Vault,
        server_id: Uuid,
        owner: CredOwner,
        payload: &CredentialPayload,
    ) -> Result<()> {
        let aad = credential_aad(server_id, owner);
        let encrypted = vault.encrypt_json(payload, &aad)?;
        let (kind, expires_at, scopes) = match payload {
            CredentialPayload::Header { .. } => ("header", None, None),
            CredentialPayload::OAuth21 {
                expires_at, scopes, ..
            } => ("oauth21", *expires_at, scopes.clone()),
        };
        let id = Uuid::now_v7();

        match owner {
            CredOwner::Shared => {
                sqlx::query("DELETE FROM credentials WHERE server_id = $1 AND user_id IS NULL")
                    .bind(server_id)
                    .execute(&self.pool)
                    .await?;
                sqlx::query(
                    "INSERT INTO credentials (id, server_id, user_id, kind, encrypted_payload, expires_at, scopes, last_error, updated_at)
                     VALUES ($1, $2, NULL, $3, $4, $5, $6, NULL, now())",
                )
                .bind(id)
                .bind(server_id)
                .bind(kind)
                .bind(encrypted)
                .bind(expires_at)
                .bind(scopes)
                .execute(&self.pool)
                .await?;
            }
            CredOwner::Personal(user_id) => {
                sqlx::query("DELETE FROM credentials WHERE server_id = $1 AND user_id = $2")
                    .bind(server_id)
                    .bind(user_id)
                    .execute(&self.pool)
                    .await?;
                sqlx::query(
                    "INSERT INTO credentials (id, server_id, user_id, kind, encrypted_payload, expires_at, scopes, last_error, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, now())",
                )
                .bind(id)
                .bind(server_id)
                .bind(user_id)
                .bind(kind)
                .bind(encrypted)
                .bind(expires_at)
                .bind(scopes)
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn get_credential(
        &self,
        vault: &Vault,
        server_id: Uuid,
        owner: CredOwner,
    ) -> Result<Option<CredentialPayload>> {
        let encrypted: Option<Vec<u8>> = match owner {
            CredOwner::Shared => {
                sqlx::query_scalar(
                    "SELECT encrypted_payload FROM credentials WHERE server_id = $1 AND user_id IS NULL",
                )
                .bind(server_id)
                .fetch_optional(&self.pool)
                .await?
            }
            CredOwner::Personal(user_id) => {
                sqlx::query_scalar(
                    "SELECT encrypted_payload FROM credentials WHERE server_id = $1 AND user_id = $2",
                )
                .bind(server_id)
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?
            }
        };

        let Some(blob) = encrypted else {
            return Ok(None);
        };
        let aad = credential_aad(server_id, owner);
        let payload: CredentialPayload = vault.decrypt_json(&blob, &aad)?;
        Ok(Some(payload))
    }

    pub async fn get_credential_meta(
        &self,
        server_id: Uuid,
        owner: CredOwner,
    ) -> Result<Option<CredentialMeta>> {
        let row = match owner {
            CredOwner::Shared => sqlx::query(
                "SELECT id, server_id, user_id, kind, expires_at, scopes, last_error, updated_at
                     FROM credentials WHERE server_id = $1 AND user_id IS NULL",
            )
            .bind(server_id)
            .fetch_optional(&self.pool)
            .await?,
            CredOwner::Personal(user_id) => sqlx::query(
                "SELECT id, server_id, user_id, kind, expires_at, scopes, last_error, updated_at
                     FROM credentials WHERE server_id = $1 AND user_id = $2",
            )
            .bind(server_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?,
        };

        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(CredentialMeta {
            id: row.try_get("id")?,
            server_id: row.try_get("server_id")?,
            user_id: row.try_get("user_id")?,
            kind: row.try_get("kind")?,
            expires_at: row.try_get("expires_at")?,
            scopes: row.try_get("scopes")?,
            last_error: row.try_get("last_error")?,
            updated_at: row.try_get("updated_at")?,
        }))
    }

    pub async fn set_credential_error(
        &self,
        server_id: Uuid,
        owner: CredOwner,
        error: Option<&str>,
    ) -> Result<()> {
        match owner {
            CredOwner::Shared => {
                sqlx::query(
                    "UPDATE credentials SET last_error = $2, updated_at = now() WHERE server_id = $1 AND user_id IS NULL",
                )
                .bind(server_id)
                .bind(error)
                .execute(&self.pool)
                .await?;
            }
            CredOwner::Personal(user_id) => {
                sqlx::query(
                    "UPDATE credentials SET last_error = $3, updated_at = now() WHERE server_id = $1 AND user_id = $2",
                )
                .bind(server_id)
                .bind(user_id)
                .bind(error)
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn delete_credential(&self, server_id: Uuid, owner: CredOwner) -> Result<bool> {
        let rows = match owner {
            CredOwner::Shared => {
                sqlx::query("DELETE FROM credentials WHERE server_id = $1 AND user_id IS NULL")
                    .bind(server_id)
                    .execute(&self.pool)
                    .await?
                    .rows_affected()
            }
            CredOwner::Personal(user_id) => {
                sqlx::query("DELETE FROM credentials WHERE server_id = $1 AND user_id = $2")
                    .bind(server_id)
                    .bind(user_id)
                    .execute(&self.pool)
                    .await?
                    .rows_affected()
            }
        };
        Ok(rows > 0)
    }
}
