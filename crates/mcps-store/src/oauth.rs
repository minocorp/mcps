use chrono::{DateTime, Duration, Utc};
use mcps_core::{
    crypto::{Vault, constant_time_eq_hex, random_urlsafe, sha256_hex, state_aad},
    types::AgentSessionSummary,
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store};

#[derive(Debug, Clone)]
pub struct UpstreamOAuthState {
    pub state: String,
    pub server_id: Uuid,
    pub user_id: Uuid,
    pub code_verifier: String,
    pub return_to: String,
}

#[derive(Debug, Clone)]
pub struct DownstreamClient {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DownstreamAuthCode {
    pub code: String,
    pub client_id: String,
    pub user_id: Uuid,
    pub redirect_uri: String,
    pub code_challenge: String,
}

#[derive(Debug, Clone)]
pub struct IssuedAgentTokens {
    pub session_id: Uuid,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedSession {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub client_name: String,
}

impl Store {
    pub async fn create_upstream_oauth_state(
        &self,
        vault: &Vault,
        server_id: Uuid,
        user_id: Uuid,
        code_verifier: &str,
        return_to: &str,
    ) -> Result<String> {
        let state = random_urlsafe(32)?;
        self.store_upstream_oauth_state(
            vault,
            &state,
            server_id,
            user_id,
            code_verifier,
            return_to,
        )
        .await?;
        Ok(state)
    }

    pub async fn store_upstream_oauth_state(
        &self,
        vault: &Vault,
        state: &str,
        server_id: Uuid,
        user_id: Uuid,
        payload: &str,
        return_to: &str,
    ) -> Result<()> {
        let aad = state_aad(server_id, user_id);
        let encrypted = vault.encrypt_bytes(payload.as_bytes(), &aad)?;
        let expires_at = Utc::now() + Duration::minutes(10);

        sqlx::query("DELETE FROM upstream_oauth_states WHERE expires_at < now()")
            .execute(&self.pool)
            .await?;

        sqlx::query(
            "INSERT INTO upstream_oauth_states (state, server_id, user_id, code_verifier, return_to, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(state)
        .bind(server_id)
        .bind(user_id)
        .bind(encrypted)
        .bind(return_to)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn consume_upstream_oauth_state(
        &self,
        vault: &Vault,
        state: &str,
        expected_user_id: Uuid,
    ) -> Result<Option<UpstreamOAuthState>> {
        let row = sqlx::query(
            "DELETE FROM upstream_oauth_states
             WHERE state = $1 AND user_id = $2 AND expires_at > now()
             RETURNING state, server_id, user_id, code_verifier, return_to",
        )
        .bind(state)
        .bind(expected_user_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let server_id: Uuid = row.try_get("server_id")?;
        let user_id: Uuid = row.try_get("user_id")?;
        let blob: Vec<u8> = row.try_get("code_verifier")?;
        let aad = state_aad(server_id, user_id);
        let verifier_bytes = vault.decrypt_bytes(&blob, &aad)?;
        let code_verifier = String::from_utf8(verifier_bytes)
            .map_err(|_| crate::StoreError::InvalidData("invalid utf8 verifier".to_owned()))?;

        Ok(Some(UpstreamOAuthState {
            state: row.try_get("state")?,
            server_id,
            user_id,
            code_verifier,
            return_to: row.try_get("return_to")?,
        }))
    }

    pub async fn register_oauth_client(
        &self,
        client_name: &str,
        redirect_uris: &[String],
    ) -> Result<DownstreamClient> {
        let client_id = format!("mcps_client_{}", random_urlsafe(18)?);
        self.upsert_oauth_client(&client_id, client_name, redirect_uris)
            .await
    }

    pub async fn upsert_oauth_client(
        &self,
        client_id: &str,
        client_name: &str,
        redirect_uris: &[String],
    ) -> Result<DownstreamClient> {
        sqlx::query(
            "INSERT INTO oauth_clients (client_id, client_name, redirect_uris)
             VALUES ($1, $2, $3)
             ON CONFLICT (client_id)
             DO UPDATE SET client_name = EXCLUDED.client_name, redirect_uris = EXCLUDED.redirect_uris",
        )
        .bind(client_id)
        .bind(client_name)
        .bind(redirect_uris)
        .execute(&self.pool)
        .await?;

        Ok(DownstreamClient {
            client_id: client_id.to_owned(),
            client_name: client_name.to_owned(),
            redirect_uris: redirect_uris.to_vec(),
        })
    }

    pub async fn get_oauth_client(&self, client_id: &str) -> Result<Option<DownstreamClient>> {
        let row = sqlx::query(
            "SELECT client_id, client_name, redirect_uris FROM oauth_clients WHERE client_id = $1",
        )
        .bind(client_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(DownstreamClient {
            client_id: row.try_get("client_id")?,
            client_name: row.try_get("client_name")?,
            redirect_uris: row.try_get("redirect_uris")?,
        }))
    }

    pub async fn create_oauth_code(
        &self,
        client_id: &str,
        user_id: Uuid,
        redirect_uri: &str,
        code_challenge: &str,
    ) -> Result<String> {
        let code = random_urlsafe(32)?;
        let expires_at = Utc::now() + Duration::seconds(90);

        sqlx::query("DELETE FROM oauth_codes WHERE expires_at < now()")
            .execute(&self.pool)
            .await?;

        sqlx::query(
            "INSERT INTO oauth_codes (code, client_id, user_id, redirect_uri, code_challenge, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&code)
        .bind(client_id)
        .bind(user_id)
        .bind(redirect_uri)
        .bind(code_challenge)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;

        Ok(code)
    }

    pub async fn consume_oauth_code(&self, code: &str) -> Result<Option<DownstreamAuthCode>> {
        let row = sqlx::query(
            "DELETE FROM oauth_codes
             WHERE code = $1 AND expires_at > now()
             RETURNING code, client_id, user_id, redirect_uri, code_challenge",
        )
        .bind(code)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(DownstreamAuthCode {
            code: row.try_get("code")?,
            client_id: row.try_get("client_id")?,
            user_id: row.try_get("user_id")?,
            redirect_uri: row.try_get("redirect_uri")?,
            code_challenge: row.try_get("code_challenge")?,
        }))
    }

    pub async fn create_agent_session(
        &self,
        client_id: &str,
        client_name: &str,
        user_id: Uuid,
    ) -> Result<IssuedAgentTokens> {
        let session_id = Uuid::now_v7();
        let access_token = format!("mcps_at_{}", random_urlsafe(32)?);
        let refresh_token = format!("mcps_rt_{}", random_urlsafe(32)?);
        let access_hash = sha256_hex(access_token.as_bytes());
        let refresh_hash = sha256_hex(refresh_token.as_bytes());
        let access_expires_at = Utc::now() + Duration::hours(1);
        let refresh_expires_at = Utc::now() + Duration::days(90);

        sqlx::query(
            "INSERT INTO agent_sessions (
                id, client_id, client_name, user_id,
                access_token_hash, refresh_token_hash, access_expires_at, refresh_expires_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(session_id)
        .bind(client_id)
        .bind(client_name)
        .bind(user_id)
        .bind(&access_hash)
        .bind(&refresh_hash)
        .bind(access_expires_at)
        .bind(refresh_expires_at)
        .execute(&self.pool)
        .await?;

        Ok(IssuedAgentTokens {
            session_id,
            access_token,
            refresh_token,
            expires_in: 3600,
        })
    }

    pub async fn rotate_agent_session(
        &self,
        refresh_token: &str,
    ) -> Result<Option<IssuedAgentTokens>> {
        let refresh_hash = sha256_hex(refresh_token.as_bytes());
        let row = sqlx::query(
            "SELECT id, refresh_token_hash FROM agent_sessions
             WHERE refresh_token_hash = $1 AND revoked_at IS NULL AND refresh_expires_at > now()",
        )
        .bind(&refresh_hash)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let stored_hash: String = row.try_get("refresh_token_hash")?;
        if !constant_time_eq_hex(&stored_hash, &refresh_hash) {
            return Ok(None);
        }
        let session_id: Uuid = row.try_get("id")?;
        let new_access = format!("mcps_at_{}", random_urlsafe(32)?);
        let new_refresh = format!("mcps_rt_{}", random_urlsafe(32)?);
        let new_access_hash = sha256_hex(new_access.as_bytes());
        let new_refresh_hash = sha256_hex(new_refresh.as_bytes());
        let access_expires_at = Utc::now() + Duration::hours(1);
        let refresh_expires_at = Utc::now() + Duration::days(90);

        sqlx::query(
            "UPDATE agent_sessions
             SET access_token_hash = $2, refresh_token_hash = $3,
                 access_expires_at = $4, refresh_expires_at = $5, last_used_at = now()
             WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(session_id)
        .bind(&new_access_hash)
        .bind(&new_refresh_hash)
        .bind(access_expires_at)
        .bind(refresh_expires_at)
        .execute(&self.pool)
        .await?;

        Ok(Some(IssuedAgentTokens {
            session_id,
            access_token: new_access,
            refresh_token: new_refresh,
            expires_in: 3600,
        }))
    }

    pub async fn verify_agent_access_token(
        &self,
        access_token: &str,
    ) -> Result<Option<AuthenticatedSession>> {
        let hash = sha256_hex(access_token.as_bytes());
        let row = sqlx::query(
            "SELECT id, user_id, client_name, access_token_hash, last_used_at
             FROM agent_sessions
             WHERE access_token_hash = $1 AND revoked_at IS NULL AND access_expires_at > now()",
        )
        .bind(&hash)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let stored_hash: String = row.try_get("access_token_hash")?;
        if !constant_time_eq_hex(&stored_hash, &hash) {
            return Ok(None);
        }
        let session_id: Uuid = row.try_get("id")?;
        let last_used: Option<DateTime<Utc>> = row.try_get("last_used_at")?;
        let should_touch = last_used.is_none_or(|t| Utc::now() - t > Duration::seconds(60));
        if should_touch {
            sqlx::query("UPDATE agent_sessions SET last_used_at = now() WHERE id = $1")
                .bind(session_id)
                .execute(&self.pool)
                .await
                .ok();
        }

        Ok(Some(AuthenticatedSession {
            session_id,
            user_id: row.try_get("user_id")?,
            client_name: row.try_get("client_name")?,
        }))
    }

    pub async fn list_agent_sessions(
        &self,
        user_id: Option<Uuid>,
    ) -> Result<Vec<AgentSessionSummary>> {
        let rows = match user_id {
            Some(uid) => sqlx::query(
                "SELECT id, client_id, client_name, user_id, last_used_at, revoked_at, created_at
                     FROM agent_sessions WHERE user_id = $1 ORDER BY created_at DESC",
            )
            .bind(uid)
            .fetch_all(&self.pool)
            .await?,
            None => sqlx::query(
                "SELECT id, client_id, client_name, user_id, last_used_at, revoked_at, created_at
                     FROM agent_sessions ORDER BY created_at DESC",
            )
            .fetch_all(&self.pool)
            .await?,
        };

        rows.into_iter()
            .map(|r| {
                Ok(AgentSessionSummary {
                    id: r.try_get("id")?,
                    client_id: r.try_get("client_id")?,
                    client_name: r.try_get("client_name")?,
                    user_id: r.try_get("user_id")?,
                    last_used_at: r.try_get("last_used_at")?,
                    revoked_at: r.try_get("revoked_at")?,
                    created_at: r.try_get("created_at")?,
                })
            })
            .collect()
    }

    pub async fn revoke_agent_session(
        &self,
        session_id: Uuid,
        owner_filter: Option<Uuid>,
    ) -> Result<bool> {
        let rows = match owner_filter {
            Some(uid) => {
                sqlx::query("UPDATE agent_sessions SET revoked_at = now() WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL")
                    .bind(session_id)
                    .bind(uid)
                    .execute(&self.pool)
                    .await?
                    .rows_affected()
            }
            None => {
                sqlx::query("UPDATE agent_sessions SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
                    .bind(session_id)
                    .execute(&self.pool)
                    .await?
                    .rows_affected()
            }
        };
        Ok(rows > 0)
    }
}
