pub mod tracing_ctx;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use tracing_subscriber::EnvFilter;

pub fn init_tracing(default_level: &str) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(default_level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .json()
        .try_init();
}

/// Lightweight atomic runtime metrics snapshot (Module 92).
#[derive(Default)]
pub struct MetricsRegistry {
    pub http_requests_total: AtomicU64,
    pub ai_requests_total: AtomicU64,
    pub ai_errors_total: AtomicU64,
    pub tool_executions_total: AtomicU64,
    pub tool_denials_total: AtomicU64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsSnapshot {
    pub http_requests_total: u64,
    pub ai_requests_total: u64,
    pub ai_errors_total: u64,
    pub tool_executions_total: u64,
    pub tool_denials_total: u64,
}

impl MetricsRegistry {
    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            http_requests_total: self.http_requests_total.load(Ordering::Relaxed),
            ai_requests_total: self.ai_requests_total.load(Ordering::Relaxed),
            ai_errors_total: self.ai_errors_total.load(Ordering::Relaxed),
            tool_executions_total: self.tool_executions_total.load(Ordering::Relaxed),
            tool_denials_total: self.tool_denials_total.load(Ordering::Relaxed),
        }
    }
}

/// Aggregates component health checks (Module 94).
pub fn aggregate_health(checks: &BTreeMap<String, String>) -> &'static str {
    if checks.values().all(|v| v == "ok") {
        "ok"
    } else if checks.values().any(|v| v == "down") {
        "unhealthy"
    } else {
        "degraded"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_aggregation_reflects_worst_status() {
        let mut checks = BTreeMap::new();
        checks.insert("db".into(), "ok".into());
        assert_eq!(aggregate_health(&checks), "ok");
        checks.insert("mcp".into(), "degraded".into());
        assert_eq!(aggregate_health(&checks), "degraded");
        checks.insert("db".into(), "down".into());
        assert_eq!(aggregate_health(&checks), "unhealthy");
    }
}
