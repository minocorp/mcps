use chrono::{DateTime, Utc};
use mcps_core::{
    crypto::{Vault, skill_auth_aad},
    types::{AccessMode, SkillFile, SkillSource, SkillSourceType, validate_slug},
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store, StoreError};

#[derive(Debug, Clone)]
pub struct CreateSkillSourceInput {
    pub slug: String,
    pub source_type: SkillSourceType,
    pub repo_url: Option<String>,
    pub branch: Option<String>,
    pub server_id: Option<Uuid>,
    pub auth_token: Option<String>,
    pub access_mode: AccessMode,
    pub allowed_groups: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct UpsertSkillFileInput {
    pub skill_name: String,
    pub rel_path: String,
    pub description: String,
    pub content: String,
    pub byte_size: i32,
    pub sha256: String,
}

impl Store {
    pub async fn create_skill_source(
        &self,
        vault: &Vault,
        input: CreateSkillSourceInput,
    ) -> Result<SkillSource> {
        validate_slug(&input.slug)?;
        let id = Uuid::now_v7();
        let encrypted_auth = match input.auth_token {
            Some(token) if !token.is_empty() => {
                let aad = skill_auth_aad(id);
                Some(vault.encrypt_bytes(token.as_bytes(), &aad)?)
            }
            _ => None,
        };

        sqlx::query(
            "INSERT INTO skill_sources (
                id, slug, source_type, repo_url, branch, server_id, encrypted_auth,
                access_mode, allowed_groups, enabled
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, TRUE)",
        )
        .bind(id)
        .bind(&input.slug)
        .bind(input.source_type.as_str())
        .bind(&input.repo_url)
        .bind(&input.branch)
        .bind(input.server_id)
        .bind(encrypted_auth)
        .bind(input.access_mode.as_str())
        .bind(&input.allowed_groups)
        .execute(&self.pool)
        .await?;

        self.get_skill_source_by_id(id)
            .await?
            .ok_or_else(|| StoreError::NotFound(input.slug))
    }

    pub async fn get_skill_source_by_id(&self, id: Uuid) -> Result<Option<SkillSource>> {
        let row = sqlx::query(
            "SELECT id, slug, source_type, repo_url, branch, server_id, access_mode,
                    allowed_groups, enabled, last_synced_at, last_commit, last_error, created_at
             FROM skill_sources WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_skill_source).transpose()
    }

    pub async fn get_skill_source_by_slug(&self, slug: &str) -> Result<Option<SkillSource>> {
        let row = sqlx::query(
            "SELECT id, slug, source_type, repo_url, branch, server_id, access_mode,
                    allowed_groups, enabled, last_synced_at, last_commit, last_error, created_at
             FROM skill_sources WHERE slug = $1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_skill_source).transpose()
    }

    pub async fn get_skill_source_auth(&self, vault: &Vault, id: Uuid) -> Result<Option<String>> {
        let blob: Option<Option<Vec<u8>>> =
            sqlx::query_scalar("SELECT encrypted_auth FROM skill_sources WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        let Some(Some(encrypted)) = blob else {
            return Ok(None);
        };
        let aad = skill_auth_aad(id);
        let bytes = vault.decrypt_bytes(&encrypted, &aad)?;
        let token = String::from_utf8(bytes)
            .map_err(|_| StoreError::InvalidData("invalid utf8 skill auth".to_owned()))?;
        Ok(Some(token))
    }

    pub async fn list_skill_sources(&self) -> Result<Vec<SkillSource>> {
        let rows = sqlx::query(
            "SELECT id, slug, source_type, repo_url, branch, server_id, access_mode,
                    allowed_groups, enabled, last_synced_at, last_commit, last_error, created_at
             FROM skill_sources ORDER BY slug ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_skill_source).collect()
    }

    pub async fn delete_skill_source(&self, slug: &str) -> Result<bool> {
        let rows = sqlx::query("DELETE FROM skill_sources WHERE slug = $1")
            .bind(slug)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(rows > 0)
    }

    pub async fn replace_skill_files(
        &self,
        source_id: Uuid,
        commit: Option<&str>,
        files: &[UpsertSkillFileInput],
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM skill_files WHERE source_id = $1")
            .bind(source_id)
            .execute(&mut *tx)
            .await?;

        for file in files {
            sqlx::query(
                "INSERT INTO skill_files (source_id, skill_name, rel_path, description, content, byte_size, sha256, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
            )
            .bind(source_id)
            .bind(&file.skill_name)
            .bind(&file.rel_path)
            .bind(&file.description)
            .bind(&file.content)
            .bind(file.byte_size)
            .bind(&file.sha256)
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            "UPDATE skill_sources SET last_synced_at = now(), last_commit = $2, last_error = NULL WHERE id = $1",
        )
        .bind(source_id)
        .bind(commit)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn set_skill_source_error(&self, source_id: Uuid, error: &str) -> Result<()> {
        sqlx::query("UPDATE skill_sources SET last_error = $2 WHERE id = $1")
            .bind(source_id)
            .bind(error)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_skill_files(&self, source_ids: &[Uuid]) -> Result<Vec<SkillFile>> {
        if source_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query(
            "SELECT f.source_id, s.slug AS source_slug, f.skill_name, f.rel_path,
                    f.description, f.content, f.byte_size, f.sha256, f.updated_at
             FROM skill_files f
             JOIN skill_sources s ON s.id = f.source_id
             WHERE f.source_id = ANY($1)
             ORDER BY s.slug ASC, f.skill_name ASC, f.rel_path ASC",
        )
        .bind(source_ids)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|r| {
                Ok(SkillFile {
                    source_id: r.try_get("source_id")?,
                    source_slug: r.try_get("source_slug")?,
                    skill_name: r.try_get("skill_name")?,
                    rel_path: r.try_get("rel_path")?,
                    description: r.try_get("description")?,
                    content: r.try_get("content")?,
                    byte_size: r.try_get("byte_size")?,
                    sha256: r.try_get("sha256")?,
                    updated_at: r.try_get::<DateTime<Utc>, _>("updated_at")?,
                })
            })
            .collect()
    }
}

fn row_to_skill_source(row: &sqlx::postgres::PgRow) -> Result<SkillSource> {
    let source_type_str: String = row.try_get("source_type")?;
    let access_mode_str: String = row.try_get("access_mode")?;
    Ok(SkillSource {
        id: row.try_get("id")?,
        slug: row.try_get("slug")?,
        source_type: SkillSourceType::parse(&source_type_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid source_type: {source_type_str}"))
        })?,
        repo_url: row.try_get("repo_url")?,
        branch: row.try_get("branch")?,
        server_id: row.try_get("server_id")?,
        access_mode: AccessMode::parse(&access_mode_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid access_mode: {access_mode_str}"))
        })?,
        allowed_groups: row.try_get("allowed_groups")?,
        enabled: row.try_get("enabled")?,
        last_synced_at: row.try_get("last_synced_at")?,
        last_commit: row.try_get("last_commit")?,
        last_error: row.try_get("last_error")?,
        created_at: row.try_get("created_at")?,
    })
}
