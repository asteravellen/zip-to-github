use chrono::{DateTime, Utc};
use pouchly_error::{PouchlyError, PouchlyResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: String,
    pub kind: String,
    pub status: JobStatus,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// Concurrency-bounded task runtime with job tracking (Module 89).
#[derive(Clone)]
pub struct TaskRuntime {
    semaphore: Arc<Semaphore>,
    jobs: Arc<Mutex<HashMap<String, JobRecord>>>,
}

impl TaskRuntime {
    pub fn new(max_concurrent_tasks: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_concurrent_tasks.max(1))),
            jobs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn enqueue_record(&self, id: impl Into<String>, kind: impl Into<String>) -> JobRecord {
        let rec = JobRecord {
            id: id.into(),
            kind: kind.into(),
            status: JobStatus::Queued,
            attempts: 0,
            last_error: None,
            updated_at: Utc::now(),
        };
        self.jobs.lock().unwrap().insert(rec.id.clone(), rec.clone());
        rec
    }

    pub async fn run_tracked<F, Fut>(&self, id: &str, task: F) -> PouchlyResult<()>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = PouchlyResult<()>> + Send + 'static,
    {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| PouchlyError::internal("task semaphore closed"))?;

        {
            let mut map = self.jobs.lock().unwrap();
            if let Some(j) = map.get_mut(id) {
                j.status = JobStatus::Running;
                j.attempts += 1;
                j.updated_at = Utc::now();
            }
        }

        let res = task().await;
        let mut map = self.jobs.lock().unwrap();
        if let Some(j) = map.get_mut(id) {
            match &res {
                Ok(()) => {
                    j.status = JobStatus::Succeeded;
                    j.last_error = None;
                }
                Err(e) => {
                    j.status = JobStatus::Failed;
                    j.last_error = Some(e.message.clone());
                }
            }
            j.updated_at = Utc::now();
        }
        res
    }

    pub fn get(&self, id: &str) -> Option<JobRecord> {
        self.jobs.lock().unwrap().get(id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tracks_job_lifecycle_to_succeeded() {
        let rt = TaskRuntime::new(2);
        rt.enqueue_record("job_1", "index_document");
        rt.run_tracked("job_1", || async { Ok(()) }).await.unwrap();
        let rec = rt.get("job_1").unwrap();
        assert_eq!(rec.status, JobStatus::Succeeded);
        assert_eq!(rec.attempts, 1);
    }
}
