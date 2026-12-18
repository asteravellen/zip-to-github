use pouchly_error::{PouchlyError, PouchlyResult};
use pouchly_security::validate_outbound_url;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct NetworkPolicy {
    pub timeout_ms: u64,
    pub allow_local_urls: bool,
    pub user_agent: String,
}

impl Default for NetworkPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            allow_local_urls: false,
            user_agent: "Pouchly/0.1.0".to_string(),
        }
    }
}

pub fn build_http_client(policy: &NetworkPolicy) -> PouchlyResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(policy.timeout_ms.max(500)))
        .user_agent(&policy.user_agent)
        .redirect(reqwest::redirect::Policy::limited(3))
        .build()
        .map_err(|e| PouchlyError::new(pouchly_error::ErrorCode::NetworkError, e.to_string()))
}

pub fn validate_request_target(url: &str, policy: &NetworkPolicy) -> PouchlyResult<String> {
    validate_outbound_url(url, policy.allow_local_urls).map(|u| u.to_string())
}

/// Computes bounded exponential backoff delay in milliseconds.
pub fn exponential_backoff_ms(base_ms: u64, attempt: u32, max_ms: u64) -> u64 {
    let mult = 1u64.checked_shl(attempt.min(10)).unwrap_or(1024);
    base_ms.saturating_mul(mult).min(max_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_scales_and_caps() {
        assert_eq!(exponential_backoff_ms(250, 0, 5_000), 250);
        assert_eq!(exponential_backoff_ms(250, 2, 5_000), 1_000);
        assert_eq!(exponential_backoff_ms(250, 8, 5_000), 5_000);
    }
}
