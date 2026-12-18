use chrono::{DateTime, Utc};
use pouchly_error::{ErrorCode, PouchlyError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const API_VERSION: &str = "v1";

/// Standardized API error envelope.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorEnvelope {
    pub version: String,
    pub code: ErrorCode,
    pub message: String,
    pub request_id: Option<String>,
    pub details: BTreeMap<String, String>,
    pub retry_after_ms: Option<u64>,
}

impl ErrorEnvelope {
    pub fn from_error(err: &PouchlyError, request_id: Option<String>) -> Self {
        Self {
            version: API_VERSION.to_string(),
            code: err.code,
            message: err.message.clone(),
            request_id,
            details: err.details.clone(),
            retry_after_ms: err.retry_after_ms,
        }
    }
}

/// Cursor- or offset-based pagination query parameters.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageQuery {
    pub limit: u32,
    pub cursor: Option<String>,
}

impl Default for PageQuery {
    fn default() -> Self {
        Self { limit: 25, cursor: None }
    }
}

impl PageQuery {
    pub fn normalized_limit(&self, max: u32) -> u32 {
        self.limit.clamp(1, max)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PagedResponse<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
    pub api_version: String,
    pub checks: BTreeMap<String, String>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
    pub device_name: String,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
    pub device_name: String,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthTokenResponse {
    pub user_id: String,
    pub session_id: String,
    pub device_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshTokenRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateConversationRequest {
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub provider_id: String,
    pub model_id: String,
    pub system_prompt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationDto {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub provider_id: String,
    pub model_id: String,
    pub active_branch_id: Option<String>,
    pub archived: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendMessageRequest {
    pub role: String,
    pub content: String,
    pub parent_message_id: Option<String>,
    pub attachment_ids: Vec<String>,
    pub stream: bool,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageDto {
    pub id: String,
    pub conversation_id: String,
    pub parent_message_id: Option<String>,
    pub role: String,
    pub content: String,
    pub model_id: Option<String>,
    pub provider_id: Option<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEventDto {
    Started {
        request_id: String,
        conversation_id: String,
        provider_id: String,
        model_id: String,
    },
    Delta {
        text: String,
    },
    ToolCallRequested {
        approval_id: String,
        server_id: String,
        tool_name: String,
        arguments: serde_json::Value,
    },
    Usage {
        input_tokens: u64,
        output_tokens: u64,
        estimated_cost_usd: f64,
    },
    Completed {
        message_id: String,
        finish_reason: String,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDto {
    pub id: String,
    pub kind: String,
    pub display_name: String,
    pub base_url: Option<String>,
    pub enabled: bool,
    pub has_credentials: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDto {
    pub id: String,
    pub provider_id: String,
    pub display_name: String,
    pub context_window: u32,
    pub supports_streaming: bool,
    pub supports_tools: bool,
    pub supports_vision: bool,
    pub input_cost_per_1m_usd: f64,
    pub output_cost_per_1m_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterMcpServerRequest {
    pub workspace_id: String,
    pub name: String,
    pub transport: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolApprovalDecisionRequest {
    pub approved: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPushRequest {
    pub device_id: String,
    pub last_cursor: u64,
    pub changes: Vec<SyncChangeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncChangeDto {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub version: u64,
    pub payload: serde_json::Value,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPullResponse {
    pub cursor: u64,
    pub applied: usize,
    pub conflicts: Vec<SyncConflictDto>,
    pub changes: Vec<SyncChangeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConflictDto {
    pub entity_type: String,
    pub entity_id: String,
    pub local_version: u64,
    pub remote_version: u64,
    pub resolution: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_envelope_roundtrips_json() {
        let err = PouchlyError::forbidden("tool execution denied");
        let env = ErrorEnvelope::from_error(&err, Some("req-42".into()));
        let json = serde_json::to_string(&env).unwrap();
        let decoded: ErrorEnvelope = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.code, ErrorCode::Forbidden);
        assert_eq!(decoded.request_id.as_deref(), Some("req-42"));
    }

    #[test]
    fn page_query_clamps_limit() {
        assert_eq!(PageQuery { limit: 0, cursor: None }.normalized_limit(100), 1);
        assert_eq!(PageQuery { limit: 500, cursor: None }.normalized_limit(100), 100);
    }
}
