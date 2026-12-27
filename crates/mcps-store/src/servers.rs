use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use mcps_core::{
    crypto::{Vault, oauth_client_secret_aad},
    types::{
        AccessMode, AuthScope, AuthType, OAuthServerConfig, Server, TransportKind, validate_slug,
    },
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store, StoreError};

#[derive(Debug, Clone)]
pub struct CreateServerInput {
    pub slug: String,
    pub display_name: String,
    pub description: String,
    pub transport: TransportKind,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env_keys: Vec<String>,
    pub auth_type: AuthType,
    pub auth_scope: AuthScope,
    pub oauth_config: OAuthServerConfig,
    pub oauth_provider: Option<String>,
    pub extra_headers: BTreeMap<String, String>,
    pub builtin_kind: Option<String>,
    pub builtin_config: serde_json::Value,
    pub oauth_env_var: Option<String>,
    pub access_mode: AccessMode,
    pub allowed_groups: Vec<String>,
    pub enabled: bool,
    pub timeout_ms: i32,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateServerInput {
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub url: Option<Option<String>>,
    pub command: Option<Option<String>>,
    pub args: Option<Vec<String>>,
    pub cwd: Option<Option<String>>,
    pub env_keys: Option<Vec<String>>,
    pub auth_type: Option<AuthType>,
    pub auth_scope: Option<AuthScope>,
    pub oauth_config: Option<OAuthServerConfig>,
    pub oauth_provider: Option<Option<String>>,
    pub extra_headers: Option<BTreeMap<String, String>>,
    pub builtin_kind: Option<Option<String>>,
    pub builtin_config: Option<serde_json::Value>,
    pub oauth_env_var: Option<Option<String>>,
    pub access_mode: Option<AccessMode>,
    pub allowed_groups: Option<Vec<String>>,
    pub enabled: Option<bool>,
    pub timeout_ms: Option<i32>,
}

impl Store {
    pub async fn create_server(
        &self,
        vault: &Vault,
        mut input: CreateServerInput,
    ) -> Result<Server> {
        validate_slug(&input.slug)?;
        let id = Uuid::now_v7();
        encrypt_oauth_config_secret(vault, id, &mut input.oauth_config)?;
        let oauth_json = serde_json::to_value(&input.oauth_config)?;
        let extra_headers_json = serde_json::to_value(&input.extra_headers)?;
        let builtin_config = if input.builtin_config.is_null() {
            serde_json::json!({})
        } else {
            input.builtin_config
        };

        sqlx::query(
            "INSERT INTO servers (
                id, slug, display_name, description, transport, url, command, args, cwd, env_keys,
                auth_type, auth_scope, oauth_config, oauth_provider, extra_headers,
                builtin_kind, builtin_config, oauth_env_var,
                access_mode, allowed_groups, enabled, timeout_ms
             ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                $11, $12, $13, $14, $15,
                $16, $17, $18,
                $19, $20, $21, $22
             )",
        )
        .bind(id)
        .bind(&input.slug)
        .bind(&input.display_name)
        .bind(&input.description)
        .bind(input.transport.as_str())
        .bind(&input.url)
        .bind(&input.command)
        .bind(&input.args)
        .bind(&input.cwd)
        .bind(&input.env_keys)
        .bind(input.auth_type.as_str())
        .bind(input.auth_scope.as_str())
        .bind(oauth_json)
        .bind(&input.oauth_provider)
        .bind(extra_headers_json)
        .bind(&input.builtin_kind)
        .bind(builtin_config)
        .bind(&input.oauth_env_var)
        .bind(input.access_mode.as_str())
        .bind(&input.allowed_groups)
        .bind(input.enabled)
        .bind(input.timeout_ms.max(1000))
        .execute(&self.pool)
        .await?;

        self.get_server_by_id(id)
            .await?
            .ok_or_else(|| StoreError::NotFound(input.slug))
    }

    pub async fn get_server_by_id(&self, id: Uuid) -> Result<Option<Server>> {
        let row = sqlx::query(
            "SELECT id, slug, display_name, description, transport, url, command, args, cwd, env_keys,
                    auth_type, auth_scope, oauth_config, oauth_provider, extra_headers,
                    builtin_kind, builtin_config, oauth_env_var,
                    access_mode, allowed_groups, enabled, timeout_ms, created_at, updated_at
             FROM servers WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_server).transpose()
    }

    pub async fn get_server_by_slug(&self, slug: &str) -> Result<Option<Server>> {
        let row = sqlx::query(
            "SELECT id, slug, display_name, description, transport, url, command, args, cwd, env_keys,
                    auth_type, auth_scope, oauth_config, oauth_provider, extra_headers,
                    builtin_kind, builtin_config, oauth_env_var,
                    access_mode, allowed_groups, enabled, timeout_ms, created_at, updated_at
             FROM servers WHERE slug = $1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_server).transpose()
    }

    pub async fn list_servers(&self) -> Result<Vec<Server>> {
        let rows = sqlx::query(
            "SELECT id, slug, display_name, description, transport, url, command, args, cwd, env_keys,
                    auth_type, auth_scope, oauth_config, oauth_provider, extra_headers,
                    builtin_kind, builtin_config, oauth_env_var,
                    access_mode, allowed_groups, enabled, timeout_ms, created_at, updated_at
             FROM servers ORDER BY slug ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_server).collect()
    }

    pub async fn update_server(
        &self,
        vault: &Vault,
        slug: &str,
        input: UpdateServerInput,
    ) -> Result<Server> {
        let current = self
            .get_server_by_slug(slug)
            .await?
            .ok_or_else(|| StoreError::NotFound(slug.to_owned()))?;

        let display_name = input.display_name.unwrap_or(current.display_name);
        let description = input.description.unwrap_or(current.description);
        let url = input.url.unwrap_or(current.url);
        let command = input.command.unwrap_or(current.command);
        let args = input.args.unwrap_or(current.args);
        let cwd = input.cwd.unwrap_or(current.cwd);
        let env_keys = input.env_keys.unwrap_or(current.env_keys);
        let auth_type = input.auth_type.unwrap_or(current.auth_type);
        let auth_scope = input.auth_scope.unwrap_or(current.auth_scope);
        let mut oauth_config = input.oauth_config.unwrap_or(current.oauth_config);
        encrypt_oauth_config_secret(vault, current.id, &mut oauth_config)?;
        let oauth_provider = input.oauth_provider.unwrap_or(current.oauth_provider);
        let extra_headers = input.extra_headers.unwrap_or(current.extra_headers);
        let builtin_kind = input.builtin_kind.unwrap_or(current.builtin_kind);
        let builtin_config = input.builtin_config.unwrap_or(current.builtin_config);
        let oauth_env_var = input.oauth_env_var.unwrap_or(current.oauth_env_var);
        let access_mode = input.access_mode.unwrap_or(current.access_mode);
        let allowed_groups = input.allowed_groups.unwrap_or(current.allowed_groups);
        let enabled = input.enabled.unwrap_or(current.enabled);
        let timeout_ms = input.timeout_ms.unwrap_or(current.timeout_ms).max(1000);
        let oauth_json = serde_json::to_value(&oauth_config)?;
        let extra_headers_json = serde_json::to_value(&extra_headers)?;

        sqlx::query(
            "UPDATE servers SET
                display_name = $2, description = $3, url = $4, command = $5, args = $6, cwd = $7,
                env_keys = $8, auth_type = $9, auth_scope = $10, oauth_config = $11,
                oauth_provider = $12, extra_headers = $13, builtin_kind = $14, builtin_config = $15,
                oauth_env_var = $16, access_mode = $17, allowed_groups = $18, enabled = $19,
                timeout_ms = $20, updated_at = now()
             WHERE id = $1",
        )
        .bind(current.id)
        .bind(&display_name)
        .bind(&description)
        .bind(&url)
        .bind(&command)
        .bind(&args)
        .bind(&cwd)
        .bind(&env_keys)
        .bind(auth_type.as_str())
        .bind(auth_scope.as_str())
        .bind(oauth_json)
        .bind(&oauth_provider)
        .bind(extra_headers_json)
        .bind(&builtin_kind)
        .bind(builtin_config)
        .bind(&oauth_env_var)
        .bind(access_mode.as_str())
        .bind(&allowed_groups)
        .bind(enabled)
        .bind(timeout_ms)
        .execute(&self.pool)
        .await?;

        self.get_server_by_id(current.id)
            .await?
            .ok_or_else(|| StoreError::NotFound(slug.to_owned()))
    }

    pub async fn delete_server(&self, slug: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM servers WHERE slug = $1")
            .bind(slug)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn set_tool_enabled(
        &self,
        server_id: Uuid,
        tool_name: &str,
        enabled: bool,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO tool_overrides (server_id, tool_name, enabled) VALUES ($1, $2, $3)
             ON CONFLICT (server_id, tool_name) DO UPDATE SET enabled = EXCLUDED.enabled",
        )
        .bind(server_id)
        .bind(tool_name)
        .bind(enabled)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_disabled_tools(&self, server_id: Uuid) -> Result<Vec<String>> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT tool_name FROM tool_overrides WHERE server_id = $1 AND enabled = FALSE",
        )
        .bind(server_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn is_tool_enabled(&self, server_id: Uuid, tool_name: &str) -> Result<bool> {
        let row = sqlx::query_scalar::<_, bool>(
            "SELECT enabled FROM tool_overrides WHERE server_id = $1 AND tool_name = $2",
        )
        .bind(server_id)
        .bind(tool_name)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.unwrap_or(true))
    }
}

fn encrypt_oauth_config_secret(
    vault: &Vault,
    server_id: Uuid,
    cfg: &mut OAuthServerConfig,
) -> Result<()> {
    if let Some(secret) = cfg.client_secret.as_deref().map(str::trim) {
        if secret.is_empty() {
            cfg.client_secret = None;
        } else {
            let aad = oauth_client_secret_aad(server_id);
            cfg.client_secret = Some(vault.encrypt_prefixed_string(secret, &aad)?);
        }
    }
    Ok(())
}

fn row_to_server(row: &sqlx::postgres::PgRow) -> Result<Server> {
    let transport_str: String = row.try_get("transport")?;
    let auth_type_str: String = row.try_get("auth_type")?;
    let auth_scope_str: String = row.try_get("auth_scope")?;
    let access_mode_str: String = row.try_get("access_mode")?;
    let oauth_json: serde_json::Value = row.try_get("oauth_config")?;
    let extra_headers_json: serde_json::Value = row.try_get("extra_headers")?;
    let builtin_config: serde_json::Value = row.try_get("builtin_config")?;

    Ok(Server {
        id: row.try_get("id")?,
        slug: row.try_get("slug")?,
        display_name: row.try_get("display_name")?,
        description: row.try_get("description")?,
        transport: TransportKind::parse(&transport_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid transport: {transport_str}"))
        })?,
        url: row.try_get("url")?,
        command: row.try_get("command")?,
        args: row.try_get("args")?,
        cwd: row.try_get("cwd")?,
        env_keys: row.try_get("env_keys")?,
        auth_type: AuthType::parse(&auth_type_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid auth_type: {auth_type_str}"))
        })?,
        auth_scope: AuthScope::parse(&auth_scope_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid auth_scope: {auth_scope_str}"))
        })?,
        oauth_config: serde_json::from_value(oauth_json).unwrap_or_default(),
        oauth_provider: row.try_get("oauth_provider")?,
        extra_headers: serde_json::from_value(extra_headers_json).unwrap_or_default(),
        builtin_kind: row.try_get("builtin_kind")?,
        builtin_config,
        oauth_env_var: row.try_get("oauth_env_var")?,
        access_mode: AccessMode::parse(&access_mode_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid access_mode: {access_mode_str}"))
        })?,
        allowed_groups: row.try_get("allowed_groups")?,
        enabled: row.try_get("enabled")?,
        timeout_ms: row.try_get("timeout_ms")?,
        created_at: row.try_get::<DateTime<Utc>, _>("created_at")?,
        updated_at: row.try_get::<DateTime<Utc>, _>("updated_at")?,
    })
}
