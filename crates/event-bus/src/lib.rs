use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainEventEnvelope {
    pub event_type: String,
    pub workspace_id: String,
    pub payload: serde_json::Value,
    pub occurred_at: DateTime<Utc>,
}

impl DomainEventEnvelope {
    pub fn new(
        event_type: impl Into<String>,
        workspace_id: impl Into<String>,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            event_type: event_type.into(),
            workspace_id: workspace_id.into(),
            payload,
            occurred_at: Utc::now(),
        }
    }
}

/// Broadcast in-process event bus (Module 88). Contains zero domain logic.
#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<DomainEventEnvelope>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.max(16));
        Self { sender }
    }

    pub fn publish(&self, event: DomainEventEnvelope) -> usize {
        self.sender.send(event).unwrap_or(0)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DomainEventEnvelope> {
        self.sender.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn delivers_published_event_to_subscriber() {
        let bus = EventBus::new(16);
        let mut rx = bus.subscribe();
        bus.publish(DomainEventEnvelope::new(
            "message.created",
            "ws_1",
            serde_json::json!({"id": "msg_1"}),
        ));
        let evt = rx.recv().await.unwrap();
        assert_eq!(evt.event_type, "message.created");
        assert_eq!(evt.workspace_id, "ws_1");
    }
}
