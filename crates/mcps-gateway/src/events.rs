use mcps_core::types::{ActivityRecord, Approval};
use serde::Serialize;
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum GatewayEvent {
    ActivityLogged(ActivityRecord),
    ServerUpdated { server_id: Uuid, slug: String },
    ApprovalRequested(Approval),
    ApprovalDecided(Approval),
    SkillsSynced { source_id: Uuid, slug: String },
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<GatewayEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn publish(&self, event: GatewayEvent) {
        self.tx.send(event).ok();
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GatewayEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(512)
    }
}
