use chrono::{DateTime, Utc};
use mcps_core::types::{Role, User};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store, StoreError};

impl Store {
    pub async fn upsert_user_from_sso(
        &self,
        email: &str,
        name: &str,
        auth_source: &str,
        external_id: Option<&str>,
        admin_emails: &[String],
    ) -> Result<User> {
        let normalized_email = email.trim().to_ascii_lowercase();
        if let Some(existing) = self.get_user_by_email(&normalized_email).await? {
            sqlx::query("UPDATE users SET last_seen = now(), name = COALESCE(NULLIF($2, ''), name) WHERE id = $1")
                .bind(existing.id)
                .bind(name)
                .execute(&self.pool)
                .await?;
            return self
                .get_user_by_id(existing.id)
                .await?
                .ok_or_else(|| StoreError::NotFound(normalized_email));
        }

        let user_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?;
        let is_admin = user_count == 0
            || admin_emails
                .iter()
                .any(|e| e.trim().eq_ignore_ascii_case(&normalized_email));
        let role = if is_admin { Role::Admin } else { Role::Member };
        let display = if name.trim().is_empty() {
            normalized_email
                .split('@')
                .next()
                .unwrap_or("user")
                .to_owned()
        } else {
            name.trim().to_owned()
        };

        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO users (id, email, name, role, groups, auth_source, external_id, last_seen)
             VALUES ($1, $2, $3, $4, '{}', $5, $6, now())
             ON CONFLICT (email) DO UPDATE SET last_seen = now()",
        )
        .bind(id)
        .bind(&normalized_email)
        .bind(&display)
        .bind(role.as_str())
        .bind(auth_source)
        .bind(external_id)
        .execute(&self.pool)
        .await?;

        self.get_user_by_email(&normalized_email)
            .await?
            .ok_or_else(|| StoreError::NotFound(normalized_email))
    }

    pub async fn get_user_by_id(&self, id: Uuid) -> Result<Option<User>> {
        let row = sqlx::query(
            "SELECT id, email, name, role, groups, auth_source, external_id, disabled, created_at, last_seen
             FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_user).transpose()
    }

    pub async fn get_user_by_email(&self, email: &str) -> Result<Option<User>> {
        let row = sqlx::query(
            "SELECT id, email, name, role, groups, auth_source, external_id, disabled, created_at, last_seen
             FROM users WHERE lower(email) = lower($1)",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_user).transpose()
    }

    pub async fn list_users(&self) -> Result<Vec<User>> {
        let rows = sqlx::query(
            "SELECT id, email, name, role, groups, auth_source, external_id, disabled, created_at, last_seen
             FROM users ORDER BY created_at ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_user).collect()
    }

    pub async fn update_user(
        &self,
        id: Uuid,
        role: Option<Role>,
        groups: Option<&[String]>,
        disabled: Option<bool>,
    ) -> Result<User> {
        let current = self
            .get_user_by_id(id)
            .await?
            .ok_or_else(|| StoreError::NotFound(id.to_string()))?;
        let next_role = role.unwrap_or(current.role);
        let next_groups = groups.map_or(current.groups, ToOwned::to_owned);
        let next_disabled = disabled.unwrap_or(current.disabled);

        sqlx::query("UPDATE users SET role = $2, groups = $3, disabled = $4 WHERE id = $1")
            .bind(id)
            .bind(next_role.as_str())
            .bind(&next_groups)
            .bind(next_disabled)
            .execute(&self.pool)
            .await?;

        self.get_user_by_id(id)
            .await?
            .ok_or_else(|| StoreError::NotFound(id.to_string()))
    }
}

fn row_to_user(row: &sqlx::postgres::PgRow) -> Result<User> {
    let role_str: String = row.try_get("role")?;
    let role = Role::parse(&role_str)
        .ok_or_else(|| StoreError::InvalidData(format!("invalid role: {role_str}")))?;
    Ok(User {
        id: row.try_get("id")?,
        email: row.try_get("email")?,
        name: row.try_get("name")?,
        role,
        groups: row.try_get("groups")?,
        auth_source: row.try_get("auth_source")?,
        external_id: row.try_get("external_id")?,
        disabled: row.try_get("disabled")?,
        created_at: row.try_get::<DateTime<Utc>, _>("created_at")?,
        last_seen: row.try_get::<Option<DateTime<Utc>>, _>("last_seen")?,
    })
}
