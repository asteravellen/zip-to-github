use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Stable machine-readable error codes exposed in API contracts and logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ValidationFailed,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    RateLimited,
    Timeout,
    PreconditionFailed,
    ProviderUnavailable,
    ProviderError,
    McpError,
    ToolDenied,
    ToolApprovalRequired,
    StorageError,
    NetworkError,
    ConfigurationError,
    SerializationError,
    InternalError,
}

impl ErrorCode {
    pub fn http_status(self) -> u16 {
        match self {
            Self::ValidationFailed => 400,
            Self::Unauthorized => 401,
            Self::Forbidden | Self::ToolDenied => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::PreconditionFailed | Self::ToolApprovalRequired => 412,
            Self::RateLimited => 429,
            Self::ProviderUnavailable => 503,
            Self::Timeout => 504,
            Self::ProviderError | Self::McpError | Self::NetworkError => 502,
            Self::StorageError
            | Self::ConfigurationError
            | Self::SerializationError
            | Self::InternalError => 500,
        }
    }

    pub fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::RateLimited | Self::Timeout | Self::ProviderUnavailable | Self::NetworkError
        )
    }
}

/// Primary error type for Pouchly domain, application, and infrastructure layers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("{code:?}: {message}")]
pub struct PouchlyError {
    pub code: ErrorCode,
    pub message: String,
    pub details: BTreeMap<String, String>,
    pub retry_after_ms: Option<u64>,
}

impl PouchlyError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: BTreeMap::new(),
            retry_after_ms: None,
        }
    }

    pub fn with_detail(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.details.insert(key.into(), value.into());
        self
    }

    pub fn with_retry_after(mut self, ms: u64) -> Self {
        self.retry_after_ms = Some(ms);
        self
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ValidationFailed, message)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unauthorized, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Forbidden, message)
    }

    pub fn not_found(entity: &str, id: &str) -> Self {
        Self::new(ErrorCode::NotFound, format!("{entity} not found: {id}"))
            .with_detail("entity", entity)
            .with_detail("id", id)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }

    pub fn rate_limited(retry_after_ms: u64) -> Self {
        Self::new(ErrorCode::RateLimited, "rate limit exceeded")
            .with_retry_after(retry_after_ms)
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::StorageError, message)
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ConfigurationError, message)
    }

    pub fn provider(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ProviderError, message)
    }

    pub fn mcp(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::McpError, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, message)
    }

    pub fn http_status(&self) -> u16 {
        self.code.http_status()
    }

    pub fn is_retryable(&self) -> bool {
        self.code.is_retryable()
    }
}

pub type PouchlyResult<T> = Result<T, PouchlyError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_codes_to_expected_http_status_and_retryability() {
        assert_eq!(ErrorCode::ValidationFailed.http_status(), 400);
        assert_eq!(ErrorCode::Unauthorized.http_status(), 401);
        assert_eq!(ErrorCode::ToolDenied.http_status(), 403);
        assert_eq!(ErrorCode::NotFound.http_status(), 404);
        assert_eq!(ErrorCode::RateLimited.http_status(), 429);
        assert!(ErrorCode::RateLimited.is_retryable());
        assert!(ErrorCode::ProviderUnavailable.is_retryable());
        assert!(!ErrorCode::ValidationFailed.is_retryable());
    }

    #[test]
    fn builder_attaches_details_and_retry_hint() {
        let err = PouchlyError::not_found("conversation", "conv-1")
            .with_retry_after(500);
        assert_eq!(err.details.get("entity").map(String::as_str), Some("conversation"));
        assert_eq!(err.retry_after_ms, Some(500));
        assert!(err.to_string().contains("conv-1"));
    }
}
