use chrono::{DateTime, Duration, Utc};
use mcps_core::{
    crypto::{constant_time_eq_hex, random_urlsafe, sha256_hex},
    types::ApiKeySummary,
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store};

#[derive(Debug, Clone)]
pub struct CreatedApiKey {
    pub summary: ApiKeySummary,
    pub secret_token: String,
}

#[derive(Debug, Clone)]
pub struct VerifiedApiKey {
    pub key_id: Uuid,
    pub user_id: Uuid,
    pub name: String,
}

impl Store {
    pub async fn create_api_key(&self, user_id: Uuid, name: &str) -> Result<CreatedApiKey> {
        let id = Uuid::now_v7();
        let raw_prefix = random_urlsafe(6)?;
        let prefix: String = raw_prefix.chars().take(8).collect();
        let secret_part = random_urlsafe(24)?;
        let full_token = format!("mcps_{prefix}_{secret_part}");
        let key_hash = sha256_hex(full_token.as_bytes());

        let created_at: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO api_keys (id, user_id, name, key_prefix, key_hash)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING created_at",
        )
        .bind(id)
        .bind(user_id)
        .bind(name.trim())
        .bind(&prefix)
        .bind(&key_hash)
        .fetch_one(&self.pool)
        .await?;

        Ok(CreatedApiKey {
            summary: ApiKeySummary {
                id,
                user_id,
                name: name.trim().to_owned(),
                key_prefix: prefix,
                last_used_at: None,
                revoked_at: None,
                created_at,
            },
            secret_token: full_token,
        })
    }

    pub async fn verify_api_key(&self, token: &str) -> Result<Option<VerifiedApiKey>> {
        let Some(rest) = token.strip_prefix("mcps_") else {
            return Ok(None);
        };
        let Some((prefix, _)) = rest.split_once('_') else {
            return Ok(None);
        };
        if prefix.is_empty() {
            return Ok(None);
        }

        let row = sqlx::query(
            "SELECT id, user_id, name, key_hash, last_used_at
             FROM api_keys
             WHERE key_prefix = $1 AND revoked_at IS NULL",
        )
        .bind(prefix)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let stored_hash: String = row.try_get("key_hash")?;
        let candidate_hash = sha256_hex(token.as_bytes());
        if !constant_time_eq_hex(&stored_hash, &candidate_hash) {
            return Ok(None);
        }

        let key_id: Uuid = row.try_get("id")?;
        let last_used: Option<DateTime<Utc>> = row.try_get("last_used_at")?;
        if last_used.is_none_or(|t| Utc::now() - t > Duration::seconds(60)) {
            sqlx::query("UPDATE api_keys SET last_used_at = now() WHERE id = $1")
                .bind(key_id)
                .execute(&self.pool)
                .await
                .ok();
        }

        Ok(Some(VerifiedApiKey {
            key_id,
            user_id: row.try_get("user_id")?,
            name: row.try_get("name")?,
        }))
    }

    pub async fn list_api_keys(&self, user_filter: Option<Uuid>) -> Result<Vec<ApiKeySummary>> {
        let rows = match user_filter {
            Some(uid) => {
                sqlx::query(
                    "SELECT id, user_id, name, key_prefix, last_used_at, revoked_at, created_at
                     FROM api_keys WHERE user_id = $1 ORDER BY created_at DESC",
                )
                .bind(uid)
                .fetch_all(&self.pool)
                .await?
            }
            None => {
                sqlx::query(
                    "SELECT id, user_id, name, key_prefix, last_used_at, revoked_at, created_at
                     FROM api_keys ORDER BY created_at DESC",
                )
                .fetch_all(&self.pool)
                .await?
            }
        };

        rows.into_iter()
            .map(|r| {
                Ok(ApiKeySummary {
                    id: r.try_get("id")?,
                    user_id: r.try_get("user_id")?,
                    name: r.try_get("name")?,
                    key_prefix: r.try_get("key_prefix")?,
                    last_used_at: r.try_get("last_used_at")?,
                    revoked_at: r.try_get("revoked_at")?,
                    created_at: r.try_get("created_at")?,
                })
            })
            .collect()
    }

    pub async fn revoke_api_key(&self, id: Uuid, owner_filter: Option<Uuid>) -> Result<bool> {
        let rows = match owner_filter {
            Some(uid) => {
                sqlx::query("UPDATE api_keys SET revoked_at = now() WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL")
                    .bind(id)
                    .bind(uid)
                    .execute(&self.pool)
                    .await?
                    .rows_affected()
            }
            None => {
                sqlx::query("UPDATE api_keys SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
                    .bind(id)
                    .execute(&self.pool)
                    .await?
                    .rows_affected()
            }
        };
        Ok(rows > 0)
    }
}
