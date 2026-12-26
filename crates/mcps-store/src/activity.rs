use chrono::{DateTime, Utc};
use mcps_core::{
    redactor::redact_value,
    types::{ActivityRecord, ActivityStatus},
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store, StoreError};

#[derive(Debug, Clone)]
pub struct RecordActivityInput {
    pub user_id: Option<Uuid>,
    pub user_email: Option<String>,
    pub agent_name: String,
    pub server_slug: String,
    pub tool_name: String,
    pub status: ActivityStatus,
    pub duration_ms: i32,
    pub approval_id: Option<Uuid>,
    pub args: Option<serde_json::Value>,
    pub error_message: Option<String>,
    pub trace_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ActivityFilter {
    pub user_id: Option<Uuid>,
    pub server_slug: Option<String>,
    pub status: Option<ActivityStatus>,
    pub limit: i64,
}

impl Store {
    pub async fn record_activity(&self, input: RecordActivityInput) -> Result<ActivityRecord> {
        let redacted = input.args.as_ref().map(redact_value);
        let row = sqlx::query(
            "INSERT INTO activity (
                user_id, user_email, agent_name, server_slug, tool_name,
                status, duration_ms, approval_id, args_redacted, error_message, trace_id
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             RETURNING id, user_id, user_email, agent_name, server_slug, tool_name,
                       status, duration_ms, approval_id, args_redacted, error_message, trace_id, created_at",
        )
        .bind(input.user_id)
        .bind(&input.user_email)
        .bind(&input.agent_name)
        .bind(&input.server_slug)
        .bind(&input.tool_name)
        .bind(input.status.as_str())
        .bind(input.duration_ms)
        .bind(input.approval_id)
        .bind(redacted)
        .bind(&input.error_message)
        .bind(&input.trace_id)
        .fetch_one(&self.pool)
        .await?;

        row_to_activity(&row)
    }

    pub async fn list_activity(&self, filter: ActivityFilter) -> Result<Vec<ActivityRecord>> {
        let limit = if filter.limit <= 0 {
            100
        } else {
            filter.limit.min(500)
        };
        let status_str = filter.status.map(|s| s.as_str().to_owned());

        let rows = sqlx::query(
            "SELECT id, user_id, user_email, agent_name, server_slug, tool_name,
                    status, duration_ms, approval_id, args_redacted, error_message, trace_id, created_at
             FROM activity
             WHERE ($1::uuid IS NULL OR user_id = $1)
               AND ($2::text IS NULL OR server_slug = $2)
               AND ($3::text IS NULL OR status = $3)
             ORDER BY id DESC
             LIMIT $4",
        )
        .bind(filter.user_id)
        .bind(filter.server_slug)
        .bind(status_str)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        rows.iter().map(row_to_activity).collect()
    }
}

fn row_to_activity(row: &sqlx::postgres::PgRow) -> Result<ActivityRecord> {
    let status_str: String = row.try_get("status")?;
    Ok(ActivityRecord {
        id: row.try_get("id")?,
        user_id: row.try_get("user_id")?,
        user_email: row.try_get("user_email")?,
        agent_name: row.try_get("agent_name")?,
        server_slug: row.try_get("server_slug")?,
        tool_name: row.try_get("tool_name")?,
        status: ActivityStatus::parse(&status_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid activity status: {status_str}"))
        })?,
        duration_ms: row.try_get("duration_ms")?,
        approval_id: row.try_get("approval_id")?,
        args_redacted: row.try_get("args_redacted")?,
        error_message: row.try_get("error_message")?,
        trace_id: row.try_get("trace_id")?,
        created_at: row.try_get::<DateTime<Utc>, _>("created_at")?,
    })
}
