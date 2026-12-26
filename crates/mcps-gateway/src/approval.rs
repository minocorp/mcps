use std::{collections::HashMap, sync::Arc, time::Duration};

use hmac::{Hmac, KeyInit, Mac};
use mcps_core::types::{Approval, ApprovalStatus};
use mcps_store::Store;
use serde::Serialize;
use sha2::Sha256;
use tokio::sync::{RwLock, watch};
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone)]
pub enum ApprovalOutcome {
    Pending,
    Approved { approval_id: Uuid },
    Denied { note: Option<String> },
}

#[derive(Clone, Default)]
pub struct ApprovalBroker {
    waiters: Arc<RwLock<HashMap<Uuid, watch::Sender<ApprovalOutcome>>>>,
}

#[derive(Debug, Serialize)]
struct WebhookPayload<'a> {
    event: &'a str,
    approval_id: Uuid,
    requester_email: Option<&'a str>,
    agent_name: &'a str,
    server_slug: Option<&'a str>,
    tool_name: &'a str,
    args_preview: &'a Option<serde_json::Value>,
    reason: &'a str,
    approval_url: String,
}

impl ApprovalBroker {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register_waiter(&self, id: Uuid) -> watch::Receiver<ApprovalOutcome> {
        let (tx, rx) = watch::channel(ApprovalOutcome::Pending);
        self.waiters.write().await.insert(id, tx);
        rx
    }

    pub async fn notify_decided(&self, approval: &Approval) {
        if let Some(tx) = self.waiters.write().await.remove(&approval.id) {
            let outcome = match approval.status {
                ApprovalStatus::Approved | ApprovalStatus::Consumed => ApprovalOutcome::Approved {
                    approval_id: approval.id,
                },
                ApprovalStatus::Denied | ApprovalStatus::Expired | ApprovalStatus::Pending => {
                    ApprovalOutcome::Denied {
                        note: approval.decision_note.clone(),
                    }
                }
            };
            tx.send(outcome).ok();
        }
    }

    pub async fn wait_with_timeout(
        &self,
        id: Uuid,
        mut rx: watch::Receiver<ApprovalOutcome>,
        timeout: Duration,
    ) -> ApprovalOutcome {
        let result = tokio::time::timeout(timeout, async {
            loop {
                let current = rx.borrow().clone();
                if !matches!(current, ApprovalOutcome::Pending) {
                    return current;
                }
                if rx.changed().await.is_err() {
                    return ApprovalOutcome::Pending;
                }
            }
        })
        .await;

        self.waiters.write().await.remove(&id);
        result.unwrap_or(ApprovalOutcome::Pending)
    }

    pub async fn dispatch_webhook(
        &self,
        store: &Store,
        http: &reqwest::Client,
        public_url: &str,
        approval: &Approval,
    ) {
        let Ok(Some(cfg)) = store.get_setting("webhook").await else {
            return;
        };
        let Some(url) = cfg.get("url").and_then(|v| v.as_str()) else {
            return;
        };
        if url.trim().is_empty() {
            return;
        }
        let secret = cfg.get("secret").and_then(|v| v.as_str()).unwrap_or("");
        let payload = WebhookPayload {
            event: "approval.requested",
            approval_id: approval.id,
            requester_email: approval.requester_email.as_deref(),
            agent_name: &approval.agent_name,
            server_slug: approval.server_slug.as_deref(),
            tool_name: &approval.tool_name,
            args_preview: &approval.args_preview,
            reason: &approval.reason,
            approval_url: format!(
                "{}/team?approval={}",
                public_url.trim_end_matches('/'),
                approval.id
            ),
        };
        let Ok(body) = serde_json::to_vec(&payload) else {
            return;
        };

        let mut req = http
            .post(url)
            .header("content-type", "application/json")
            .body(body.clone());

        if !secret.is_empty()
            && let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes())
        {
            mac.update(&body);
            let sig = hex::encode(mac.finalize().into_bytes());
            req = req.header("x-mcps-signature", format!("sha256={sig}"));
        }

        req.timeout(Duration::from_secs(5)).send().await.ok();
    }
}
