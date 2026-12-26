use chrono::{DateTime, Utc};
use mcps_core::{crypto::sha256_hex, types::CachedTool};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store};

#[derive(Debug, Clone)]
pub struct CachedCatalog {
    pub server_id: Uuid,
    pub scope_key: String,
    pub tools: Vec<CachedTool>,
    pub resources: Vec<serde_json::Value>,
    pub prompts: Vec<serde_json::Value>,
    pub schema_hash: String,
    pub fetched_at: DateTime<Utc>,
}

impl Store {
    pub async fn upsert_catalog(
        &self,
        server_id: Uuid,
        scope_key: &str,
        tools: &[CachedTool],
        resources: &[serde_json::Value],
        prompts: &[serde_json::Value],
    ) -> Result<String> {
        let tools_json = serde_json::to_value(tools)?;
        let resources_json = serde_json::to_value(resources)?;
        let prompts_json = serde_json::to_value(prompts)?;
        let hash_input = serde_json::to_vec(&(&tools_json, &resources_json, &prompts_json))?;
        let schema_hash = sha256_hex(&hash_input);

        sqlx::query(
            "INSERT INTO catalog_cache (server_id, scope_key, tools, resources, prompts, schema_hash, fetched_at)
             VALUES ($1, $2, $3, $4, $5, $6, now())
             ON CONFLICT (server_id, scope_key) DO UPDATE SET
                 tools = EXCLUDED.tools,
                 resources = EXCLUDED.resources,
                 prompts = EXCLUDED.prompts,
                 schema_hash = EXCLUDED.schema_hash,
                 fetched_at = now()",
        )
        .bind(server_id)
        .bind(scope_key)
        .bind(tools_json)
        .bind(resources_json)
        .bind(prompts_json)
        .bind(&schema_hash)
        .execute(&self.pool)
        .await?;

        Ok(schema_hash)
    }

    pub async fn get_catalog(
        &self,
        server_id: Uuid,
        scope_key: &str,
    ) -> Result<Option<CachedCatalog>> {
        let row = sqlx::query(
            "SELECT server_id, scope_key, tools, resources, prompts, schema_hash, fetched_at
             FROM catalog_cache
             WHERE server_id = $1 AND scope_key = $2",
        )
        .bind(server_id)
        .bind(scope_key)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        row_to_catalog(&row).map(Some)
    }

    pub async fn get_catalog_for_user(
        &self,
        server_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<CachedCatalog>> {
        let user_key = user_id.to_string();
        if let Some(personal) = self.get_catalog(server_id, &user_key).await? {
            return Ok(Some(personal));
        }
        if let Some(shared) = self.get_catalog(server_id, "shared").await? {
            return Ok(Some(shared));
        }
        let fallback = sqlx::query(
            "SELECT server_id, scope_key, tools, resources, prompts, schema_hash, fetched_at
             FROM catalog_cache WHERE server_id = $1 ORDER BY fetched_at DESC LIMIT 1",
        )
        .bind(server_id)
        .fetch_optional(&self.pool)
        .await?;
        fallback.as_ref().map(row_to_catalog).transpose()
    }
}

fn row_to_catalog(row: &sqlx::postgres::PgRow) -> Result<CachedCatalog> {
    let tools_val: serde_json::Value = row.try_get("tools")?;
    let resources_val: serde_json::Value = row.try_get("resources")?;
    let prompts_val: serde_json::Value = row.try_get("prompts")?;
    Ok(CachedCatalog {
        server_id: row.try_get("server_id")?,
        scope_key: row.try_get("scope_key")?,
        tools: serde_json::from_value(tools_val).unwrap_or_default(),
        resources: serde_json::from_value(resources_val).unwrap_or_default(),
        prompts: serde_json::from_value(prompts_val).unwrap_or_default(),
        schema_hash: row.try_get("schema_hash")?,
        fetched_at: row.try_get("fetched_at")?,
    })
}
