use chrono::{DateTime, Duration, Utc};
use mcps_core::{
    policy::validate_glob,
    types::{Approval, ApprovalStatus, ApproverRole, Rule, RuleAction},
};
use sqlx::Row;
use uuid::Uuid;

use crate::{Result, Store, StoreError};

#[derive(Debug, Clone)]
pub struct CreateRuleInput {
    pub target_role: String,
    pub target_group: Option<String>,
    pub server_glob: String,
    pub tool_glob: String,
    pub destructive_only: bool,
    pub action: RuleAction,
    pub approver_role: ApproverRole,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct CreateApprovalInput {
    pub requester_id: Uuid,
    pub agent_name: String,
    pub server_id: Uuid,
    pub tool_name: String,
    pub args_hash: Option<String>,
    pub args_preview: Option<serde_json::Value>,
    pub reason: String,
    pub ttl_seconds: i64,
}

impl Store {
    pub async fn create_rule(&self, input: CreateRuleInput) -> Result<Rule> {
        validate_glob(&input.server_glob)?;
        validate_glob(&input.tool_glob)?;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO rules (id, target_role, target_group, server_glob, tool_glob, destructive_only, action, approver_role, note)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(&input.target_role)
        .bind(&input.target_group)
        .bind(&input.server_glob)
        .bind(&input.tool_glob)
        .bind(input.destructive_only)
        .bind(input.action.as_str())
        .bind(input.approver_role.as_str())
        .bind(&input.note)
        .execute(&self.pool)
        .await?;

        self.list_rules()
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| StoreError::NotFound(id.to_string()))
    }

    pub async fn list_rules(&self) -> Result<Vec<Rule>> {
        let rows = sqlx::query(
            "SELECT id, target_role, target_group, server_glob, tool_glob,
                    destructive_only, action, approver_role, note, created_at
             FROM rules ORDER BY created_at ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|r| {
                let action_str: String = r.try_get("action")?;
                let approver_str: String = r.try_get("approver_role")?;
                Ok(Rule {
                    id: r.try_get("id")?,
                    target_role: r.try_get("target_role")?,
                    target_group: r.try_get("target_group")?,
                    server_glob: r.try_get("server_glob")?,
                    tool_glob: r.try_get("tool_glob")?,
                    destructive_only: r.try_get("destructive_only")?,
                    action: RuleAction::parse(&action_str).ok_or_else(|| {
                        StoreError::InvalidData(format!("invalid rule action: {action_str}"))
                    })?,
                    approver_role: ApproverRole::parse(&approver_str).ok_or_else(|| {
                        StoreError::InvalidData(format!("invalid approver_role: {approver_str}"))
                    })?,
                    note: r.try_get("note")?,
                    created_at: r.try_get("created_at")?,
                })
            })
            .collect()
    }

    pub async fn delete_rule(&self, id: Uuid) -> Result<bool> {
        let rows = sqlx::query("DELETE FROM rules WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(rows > 0)
    }

    pub async fn create_approval(&self, input: CreateApprovalInput) -> Result<Approval> {
        let id = Uuid::now_v7();
        let expires_at = Utc::now() + Duration::seconds(input.ttl_seconds.max(60));
        sqlx::query(
            "INSERT INTO approvals (
                id, requester_id, agent_name, server_id, tool_name,
                args_hash, args_preview, reason, status, expires_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', $9)",
        )
        .bind(id)
        .bind(input.requester_id)
        .bind(&input.agent_name)
        .bind(input.server_id)
        .bind(&input.tool_name)
        .bind(&input.args_hash)
        .bind(&input.args_preview)
        .bind(&input.reason)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;

        self.get_approval(id)
            .await?
            .ok_or_else(|| StoreError::NotFound(id.to_string()))
    }

    pub async fn get_approval(&self, id: Uuid) -> Result<Option<Approval>> {
        let row = sqlx::query(
            "SELECT a.id, a.requester_id, u.email AS requester_email, a.agent_name,
                    a.server_id, s.slug AS server_slug, a.tool_name, a.args_hash, a.args_preview,
                    a.reason, a.status, a.decided_by, a.decision_note, a.expires_at, a.created_at, a.decided_at
             FROM approvals a
             LEFT JOIN users u ON u.id = a.requester_id
             LEFT JOIN servers s ON s.id = a.server_id
             WHERE a.id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_approval).transpose()
    }

    pub async fn list_approvals(&self, requester_filter: Option<Uuid>) -> Result<Vec<Approval>> {
        sqlx::query(
            "UPDATE approvals SET status = 'expired' WHERE status = 'pending' AND expires_at <= now()",
        )
        .execute(&self.pool)
        .await
        .ok();

        let rows = match requester_filter {
            Some(uid) => {
                sqlx::query(
                    "SELECT a.id, a.requester_id, u.email AS requester_email, a.agent_name,
                            a.server_id, s.slug AS server_slug, a.tool_name, a.args_hash, a.args_preview,
                            a.reason, a.status, a.decided_by, a.decision_note, a.expires_at, a.created_at, a.decided_at
                     FROM approvals a
                     LEFT JOIN users u ON u.id = a.requester_id
                     LEFT JOIN servers s ON s.id = a.server_id
                     WHERE a.requester_id = $1
                     ORDER BY a.created_at DESC LIMIT 100",
                )
                .bind(uid)
                .fetch_all(&self.pool)
                .await?
            }
            None => {
                sqlx::query(
                    "SELECT a.id, a.requester_id, u.email AS requester_email, a.agent_name,
                            a.server_id, s.slug AS server_slug, a.tool_name, a.args_hash, a.args_preview,
                            a.reason, a.status, a.decided_by, a.decision_note, a.expires_at, a.created_at, a.decided_at
                     FROM approvals a
                     LEFT JOIN users u ON u.id = a.requester_id
                     LEFT JOIN servers s ON s.id = a.server_id
                     ORDER BY a.created_at DESC LIMIT 100",
                )
                .fetch_all(&self.pool)
                .await?
            }
        };

        rows.iter().map(row_to_approval).collect()
    }

    pub async fn find_and_consume_approved(
        &self,
        requester_id: Uuid,
        server_id: Uuid,
        tool_name: &str,
        args_hash: &str,
    ) -> Result<Option<Uuid>> {
        let grant_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM approvals
             WHERE requester_id = $1 AND server_id = $2
               AND (tool_name = $3 OR tool_name = '*')
               AND args_hash IS NULL
               AND status = 'approved'
               AND expires_at > now()
             ORDER BY expires_at DESC LIMIT 1",
        )
        .bind(requester_id)
        .bind(server_id)
        .bind(tool_name)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(id) = grant_id {
            return Ok(Some(id));
        }

        let single_id: Option<Uuid> = sqlx::query_scalar(
            "UPDATE approvals
             SET status = 'consumed'
             WHERE id = (
                 SELECT id FROM approvals
                 WHERE requester_id = $1 AND server_id = $2 AND tool_name = $3
                   AND args_hash = $4 AND status = 'approved' AND expires_at > now()
                 ORDER BY created_at DESC LIMIT 1
                 FOR UPDATE SKIP LOCKED
             )
             RETURNING id",
        )
        .bind(requester_id)
        .bind(server_id)
        .bind(tool_name)
        .bind(args_hash)
        .fetch_optional(&self.pool)
        .await?;

        Ok(single_id)
    }

    pub async fn decide_approval(
        &self,
        id: Uuid,
        decided_by: Uuid,
        approved: bool,
        grant_minutes: Option<i64>,
        note: Option<&str>,
    ) -> Result<Approval> {
        let status = if approved {
            ApprovalStatus::Approved
        } else {
            ApprovalStatus::Denied
        };
        let next_expires = grant_minutes.map_or_else(
            || Utc::now() + Duration::minutes(10),
            |m| Utc::now() + Duration::minutes(m.clamp(1, 480)),
        );

        let rows = if approved && grant_minutes.is_some() {
            sqlx::query(
                "UPDATE approvals
                 SET status = $2, decided_by = $3, decision_note = $4, decided_at = now(),
                     args_hash = NULL, expires_at = $5
                 WHERE id = $1 AND status = 'pending'",
            )
            .bind(id)
            .bind(status.as_str())
            .bind(decided_by)
            .bind(note)
            .bind(next_expires)
            .execute(&self.pool)
            .await?
            .rows_affected()
        } else {
            sqlx::query(
                "UPDATE approvals
                 SET status = $2, decided_by = $3, decision_note = $4, decided_at = now(),
                     expires_at = $5
                 WHERE id = $1 AND status = 'pending'",
            )
            .bind(id)
            .bind(status.as_str())
            .bind(decided_by)
            .bind(note)
            .bind(next_expires)
            .execute(&self.pool)
            .await?
            .rows_affected()
        };

        if rows == 0 {
            return Err(StoreError::Conflict(
                "approval already decided or missing".to_owned(),
            ));
        }

        self.get_approval(id)
            .await?
            .ok_or_else(|| StoreError::NotFound(id.to_string()))
    }
}

fn row_to_approval(row: &sqlx::postgres::PgRow) -> Result<Approval> {
    let status_str: String = row.try_get("status")?;
    Ok(Approval {
        id: row.try_get("id")?,
        requester_id: row.try_get("requester_id")?,
        requester_email: row.try_get("requester_email")?,
        agent_name: row.try_get("agent_name")?,
        server_id: row.try_get("server_id")?,
        server_slug: row.try_get("server_slug")?,
        tool_name: row.try_get("tool_name")?,
        args_hash: row.try_get("args_hash")?,
        args_preview: row.try_get("args_preview")?,
        reason: row.try_get("reason")?,
        status: ApprovalStatus::parse(&status_str).ok_or_else(|| {
            StoreError::InvalidData(format!("invalid approval status: {status_str}"))
        })?,
        decided_by: row.try_get("decided_by")?,
        decision_note: row.try_get("decision_note")?,
        expires_at: row.try_get::<DateTime<Utc>, _>("expires_at")?,
        created_at: row.try_get::<DateTime<Utc>, _>("created_at")?,
        decided_at: row.try_get::<Option<DateTime<Utc>>, _>("decided_at")?,
    })
}
