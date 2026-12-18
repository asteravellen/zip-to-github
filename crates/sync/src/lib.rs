use pouchly_application::SyncRepository;
use pouchly_domain::SyncChange;
use pouchly_error::PouchlyResult;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictWinner {
    Local,
    Remote,
}

/// Deterministic conflict resolver comparing entity version first, then timestamp (Module 81).
pub fn resolve_conflict(local: &SyncChange, remote: &SyncChange) -> ConflictWinner {
    if local.version > remote.version {
        ConflictWinner::Local
    } else if remote.version > local.version {
        ConflictWinner::Remote
    } else if local.updated_at >= remote.updated_at {
        ConflictWinner::Local
    } else {
        ConflictWinner::Remote
    }
}

/// Offline outbox queue holding local mutations until connectivity returns (Module 82).
#[derive(Default, Debug, Clone)]
pub struct OfflineOutbox {
    queue: VecDeque<SyncChange>,
}

impl OfflineOutbox {
    pub fn enqueue(&mut self, change: SyncChange) {
        self.queue.push_back(change);
    }

    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }

    pub fn drain_batch(&mut self, max_items: usize) -> Vec<SyncChange> {
        let mut batch = Vec::new();
        for _ in 0..max_items {
            match self.queue.pop_front() {
                Some(item) => batch.push(item),
                None => break,
            }
        }
        batch
    }
}

pub struct SyncService {
    repo: Arc<dyn SyncRepository>,
}

impl SyncService {
    pub fn new(repo: Arc<dyn SyncRepository>) -> Self {
        Self { repo }
    }

    pub async fn push(&self, changes: Vec<SyncChange>) -> PouchlyResult<u64> {
        let mut latest_cursor = 0u64;
        for change in &changes {
            latest_cursor = self.repo.append_change(change).await?;
        }
        Ok(latest_cursor)
    }

    pub async fn pull(
        &self,
        workspace_id: &str,
        since_cursor: u64,
        limit: usize,
    ) -> PouchlyResult<(u64, Vec<SyncChange>)> {
        self.repo.pull_since(workspace_id, since_cursor, limit.clamp(1, 500)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use pouchly_domain::SyncOperation;

    fn sample(version: u64) -> SyncChange {
        SyncChange {
            id: format!("chg_{version}"),
            workspace_id: "ws_1".into(),
            device_id: "dev_1".into(),
            entity_type: "conversation".into(),
            entity_id: "conv_1".into(),
            operation: SyncOperation::Upsert,
            version,
            payload: serde_json::json!({}),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn higher_version_wins_conflict() {
        assert_eq!(resolve_conflict(&sample(3), &sample(2)), ConflictWinner::Local);
        assert_eq!(resolve_conflict(&sample(1), &sample(4)), ConflictWinner::Remote);
    }

    #[test]
    fn outbox_drains_fifo() {
        let mut box_q = OfflineOutbox::default();
        box_q.enqueue(sample(1));
        box_q.enqueue(sample(2));
        let batch = box_q.drain_batch(1);
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].version, 1);
        assert_eq!(box_q.pending_count(), 1);
    }
}
