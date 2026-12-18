use chrono::{DateTime, Utc};
use pouchly_error::{PouchlyError, PouchlyResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use uuid::Uuid;

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", Uuid::new_v4().simple())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Admin,
    Member,
    Viewer,
}

impl Role {
    pub fn can_write(self) -> bool {
        matches!(self, Self::Owner | Self::Admin | Self::Member)
    }

    pub fn can_manage_workspace(self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }

    pub fn can_approve_tools(self) -> bool {
        matches!(self, Self::Owner | Self::Admin | Self::Member)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct User {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub password_hash: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl User {
    pub fn new(email: impl Into<String>, display_name: impl Into<String>, password_hash: impl Into<String>) -> PouchlyResult<Self> {
        let email = email.into().trim().to_ascii_lowercase();
        let display_name = display_name.into().trim().to_string();
        if !email.contains('@') || email.len() < 5 {
            return Err(PouchlyError::validation("invalid email address"));
        }
        if display_name.is_empty() {
            return Err(PouchlyError::validation("display_name cannot be empty"));
        }
        let now = Utc::now();
        Ok(Self {
            id: new_id("usr"),
            email,
            display_name,
            password_hash: password_hash.into(),
            is_active: true,
            created_at: now,
            updated_at: now,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkedAccount {
    pub id: String,
    pub user_id: String,
    pub provider: String,
    pub external_subject: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub platform: String,
    pub last_seen_at: DateTime<Utc>,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub user_id: String,
    pub device_id: String,
    pub refresh_token_hash: String,
    pub expires_at: DateTime<Utc>,
    pub revoked: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub owner_id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Workspace {
    pub fn new(name: impl Into<String>, owner_id: impl Into<String>) -> PouchlyResult<Self> {
        let name = name.into().trim().to_string();
        if name.is_empty() || name.len() > 120 {
            return Err(PouchlyError::validation("workspace name must be 1..=120 chars"));
        }
        let now = Utc::now();
        Ok(Self {
            id: new_id("ws"),
            name,
            owner_id: owner_id.into(),
            created_at: now,
            updated_at: now,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub description: Option<String>,
    pub default_system_prompt: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
    OpenRouter,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub display_name: String,
    pub base_url: Option<String>,
    pub enabled: bool,
    pub secret_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelCapabilities {
    pub streaming: bool,
    pub tools: bool,
    pub vision: bool,
    pub json_mode: bool,
    pub reasoning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelDescriptor {
    pub id: String,
    pub provider_id: String,
    pub display_name: String,
    pub context_window: u32,
    pub max_output_tokens: u32,
    pub capabilities: ModelCapabilities,
    pub input_cost_per_1m_usd: f64,
    pub output_cost_per_1m_usd: f64,
}

impl ModelDescriptor {
    pub fn estimate_cost_usd(&self, input_tokens: u64, output_tokens: u64) -> f64 {
        let input = (input_tokens as f64 / 1_000_000.0) * self.input_cost_per_1m_usd;
        let output = (output_tokens as f64 / 1_000_000.0) * self.output_cost_per_1m_usd;
        ((input + output) * 1_000_000.0).round() / 1_000_000.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub provider_id: String,
    pub model_id: String,
    pub system_prompt: Option<String>,
    pub active_branch_id: Option<String>,
    pub archived: bool,
    pub version: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Conversation {
    pub fn new(
        workspace_id: impl Into<String>,
        project_id: Option<String>,
        title: impl Into<String>,
        provider_id: impl Into<String>,
        model_id: impl Into<String>,
        system_prompt: Option<String>,
    ) -> PouchlyResult<Self> {
        let title = title.into().trim().to_string();
        if title.is_empty() || title.len() > 200 {
            return Err(PouchlyError::validation("conversation title must be 1..=200 chars"));
        }
        let now = Utc::now();
        Ok(Self {
            id: new_id("conv"),
            workspace_id: workspace_id.into(),
            project_id,
            title,
            provider_id: provider_id.into(),
            model_id: model_id.into(),
            system_prompt,
            active_branch_id: None,
            archived: false,
            version: 1,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn rename(&mut self, title: impl Into<String>) -> PouchlyResult<()> {
        let title = title.into().trim().to_string();
        if title.is_empty() || title.len() > 200 {
            return Err(PouchlyError::validation("conversation title must be 1..=200 chars"));
        }
        self.title = title;
        self.version += 1;
        self.updated_at = Utc::now();
        Ok(())
    }

    pub fn archive(&mut self) {
        self.archived = true;
        self.version += 1;
        self.updated_at = Utc::now();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub parent_message_id: Option<String>,
    pub branch_id: String,
    pub role: MessageRole,
    pub content: String,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub attachment_ids: Vec<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub version: u64,
    pub created_at: DateTime<Utc>,
}

impl Message {
    pub fn new(
        conversation_id: impl Into<String>,
        parent_message_id: Option<String>,
        branch_id: impl Into<String>,
        role: MessageRole,
        content: impl Into<String>,
    ) -> PouchlyResult<Self> {
        let content = content.into();
        if content.trim().is_empty() && role != MessageRole::Tool {
            return Err(PouchlyError::validation("message content cannot be empty"));
        }
        Ok(Self {
            id: new_id("msg"),
            conversation_id: conversation_id.into(),
            parent_message_id,
            branch_id: branch_id.into(),
            role,
            content,
            provider_id: None,
            model_id: None,
            attachment_ids: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            version: 1,
            created_at: Utc::now(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MessageBranch {
    pub id: String,
    pub conversation_id: String,
    pub root_message_id: Option<String>,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransportKind {
    Stdio,
    HttpSse,
    StreamableHttp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpServerStatus {
    Registered,
    Connecting,
    Connected,
    Degraded,
    Disconnected,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpServer {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub transport: McpTransportKind,
    pub endpoint: String,
    pub status: McpServerStatus,
    pub allowed_tools: BTreeSet<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolRiskLevel {
    ReadOnly,
    WriteLocal,
    Network,
    Privileged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolDefinition {
    pub server_id: String,
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub risk_level: ToolRiskLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Denied,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolApprovalRequest {
    pub id: String,
    pub workspace_id: String,
    pub conversation_id: String,
    pub requested_by_user_id: String,
    pub server_id: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub risk_level: ToolRiskLevel,
    pub status: ApprovalStatus,
    pub decided_by_user_id: Option<String>,
    pub decision_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolAuditRecord {
    pub id: String,
    pub workspace_id: String,
    pub user_id: String,
    pub server_id: String,
    pub tool_name: String,
    pub approval_id: Option<String>,
    pub allowed: bool,
    pub succeeded: bool,
    pub duration_ms: u64,
    pub summary: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub workspace_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub storage_key: String,
    pub indexed: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageRecord {
    pub id: String,
    pub workspace_id: String,
    pub user_id: String,
    pub conversation_id: String,
    pub provider_id: String,
    pub model_id: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOperation {
    Upsert,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncChange {
    pub id: String,
    pub workspace_id: String,
    pub device_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: SyncOperation,
    pub version: u64,
    pub payload: serde_json::Value,
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_enforces_title_invariants() {
        assert!(Conversation::new("ws_1", None, "   ", "openai", "gpt-4o", None).is_err());
        let mut conv = Conversation::new("ws_1", None, "Architecture", "openai", "gpt-4o", None).unwrap();
        assert_eq!(conv.version, 1);
        conv.rename("Architecture v2").unwrap();
        assert_eq!(conv.version, 2);
        conv.archive();
        assert!(conv.archived);
        assert_eq!(conv.version, 3);
    }

    #[test]
    fn cost_estimation_is_accurate() {
        let model = ModelDescriptor {
            id: "test-model".into(),
            provider_id: "openai".into(),
            display_name: "Test".into(),
            context_window: 128_000,
            max_output_tokens: 4_096,
            capabilities: ModelCapabilities {
                streaming: true,
                tools: true,
                vision: false,
                json_mode: true,
                reasoning: false,
            },
            input_cost_per_1m_usd: 2.5,
            output_cost_per_1m_usd: 10.0,
        };
        assert_eq!(model.estimate_cost_usd(1_000_000, 500_000), 7.5);
    }
}
