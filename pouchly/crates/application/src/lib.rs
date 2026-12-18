use async_trait::async_trait;
use pouchly_domain::{
    Attachment, Conversation, Device, McpServer, Message, MessageBranch, ModelDescriptor, Project,
    ProviderConfig, Role, Session, SyncChange, ToolApprovalRequest, ToolAuditRecord,
    ToolRiskLevel, UsageRecord, User, Workspace,
};
use pouchly_error::{ErrorCode, PouchlyError, PouchlyResult};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// ---------------- REPOSITORY PORTS ----------------

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn insert(&self, user: &User) -> PouchlyResult<()>;
    async fn find_by_id(&self, id: &str) -> PouchlyResult<Option<User>>;
    async fn find_by_email(&self, email: &str) -> PouchlyResult<Option<User>>;
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn insert_device(&self, device: &Device) -> PouchlyResult<()>;
    async fn insert_session(&self, session: &Session) -> PouchlyResult<()>;
    async fn find_by_refresh_hash(&self, hash: &str) -> PouchlyResult<Option<Session>>;
    async fn revoke_session(&self, session_id: &str) -> PouchlyResult<()>;
}

#[async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn insert_workspace(&self, ws: &Workspace) -> PouchlyResult<()>;
    async fn find_workspace(&self, id: &str) -> PouchlyResult<Option<Workspace>>;
    async fn list_for_user(&self, user_id: &str) -> PouchlyResult<Vec<Workspace>>;
    async fn get_member_role(&self, workspace_id: &str, user_id: &str) -> PouchlyResult<Option<Role>>;
    async fn add_member(&self, workspace_id: &str, user_id: &str, role: Role) -> PouchlyResult<()>;
    async fn insert_project(&self, project: &Project) -> PouchlyResult<()>;
    async fn list_projects(&self, workspace_id: &str) -> PouchlyResult<Vec<Project>>;
}

#[async_trait]
pub trait ConversationRepository: Send + Sync {
    async fn save_conversation(&self, conv: &Conversation) -> PouchlyResult<()>;
    async fn find_conversation(&self, id: &str) -> PouchlyResult<Option<Conversation>>;
    async fn list_conversations(&self, workspace_id: &str, include_archived: bool) -> PouchlyResult<Vec<Conversation>>;
    async fn save_message(&self, msg: &Message) -> PouchlyResult<()>;
    async fn list_messages(&self, conversation_id: &str, branch_id: Option<&str>) -> PouchlyResult<Vec<Message>>;
    async fn search_messages(&self, workspace_id: &str, query: &str, limit: usize) -> PouchlyResult<Vec<Message>>;
    async fn save_branch(&self, branch: &MessageBranch) -> PouchlyResult<()>;
}

#[async_trait]
pub trait AttachmentRepository: Send + Sync {
    async fn save(&self, attachment: &Attachment) -> PouchlyResult<()>;
    async fn find(&self, id: &str) -> PouchlyResult<Option<Attachment>>;
    async fn list_for_workspace(&self, workspace_id: &str) -> PouchlyResult<Vec<Attachment>>;
}

#[async_trait]
pub trait McpRepository: Send + Sync {
    async fn save_server(&self, server: &McpServer) -> PouchlyResult<()>;
    async fn list_servers(&self, workspace_id: &str) -> PouchlyResult<Vec<McpServer>>;
    async fn save_approval(&self, req: &ToolApprovalRequest) -> PouchlyResult<()>;
    async fn find_approval(&self, id: &str) -> PouchlyResult<Option<ToolApprovalRequest>>;
    async fn record_audit(&self, record: &ToolAuditRecord) -> PouchlyResult<()>;
}

#[async_trait]
pub trait UsageRepository: Send + Sync {
    async fn record(&self, usage: &UsageRecord) -> PouchlyResult<()>;
    async fn total_cost_for_workspace(&self, workspace_id: &str) -> PouchlyResult<f64>;
}

#[async_trait]
pub trait SyncRepository: Send + Sync {
    async fn append_change(&self, change: &SyncChange) -> PouchlyResult<u64>;
    async fn pull_since(&self, workspace_id: &str, cursor: u64, limit: usize) -> PouchlyResult<(u64, Vec<SyncChange>)>;
}

#[async_trait]
pub trait ObjectStoragePort: Send + Sync {
    async fn put_object(&self, key: &str, bytes: &[u8]) -> PouchlyResult<()>;
    async fn get_object(&self, key: &str) -> PouchlyResult<Vec<u8>>;
    async fn delete_object(&self, key: &str) -> PouchlyResult<()>;
}

// ---------------- POLICY ENGINE (Module 23) ----------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PolicyDecision {
    Allow,
    RequireApproval,
    Deny,
}

#[derive(Debug, Default, Clone)]
pub struct PolicyEngine;

impl PolicyEngine {
    pub fn evaluate_workspace_access(&self, role: Option<Role>, write: bool) -> PouchlyResult<()> {
        let role = role.ok_or_else(|| PouchlyError::forbidden("not a member of this workspace"))?;
        if write && !role.can_write() {
            return Err(PouchlyError::forbidden("read-only workspace role"));
        }
        Ok(())
    }

    /// Default-safe policy for AI-requested tool execution.
    pub fn evaluate_tool_execution(
        &self,
        role: Role,
        server_allows_tool: bool,
        risk_level: ToolRiskLevel,
    ) -> PolicyDecision {
        if !server_allows_tool || !role.can_approve_tools() {
            return PolicyDecision::Deny;
        }
        match risk_level {
            ToolRiskLevel::ReadOnly => PolicyDecision::Allow,
            ToolRiskLevel::WriteLocal | ToolRiskLevel::Network | ToolRiskLevel::Privileged => {
                PolicyDecision::RequireApproval
            }
        }
    }
}

// ---------------- COMMAND & QUERY SYSTEM (Modules 21, 22) ----------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateConversationCommand {
    pub user_id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub provider_id: String,
    pub model_id: String,
    pub system_prompt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostUserMessageCommand {
    pub user_id: String,
    pub conversation_id: String,
    pub parent_message_id: Option<String>,
    pub branch_id: Option<String>,
    pub content: String,
    pub attachment_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListConversationsQuery {
    pub user_id: String,
    pub workspace_id: String,
    pub include_archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderModelSummary {
    pub provider: ProviderConfig,
    pub models: Vec<ModelDescriptor>,
}

// ---------------- SERVICE LAYER (Module 24) ----------------

pub struct WorkspaceService {
    workspaces: Arc<dyn WorkspaceRepository>,
    conversations: Arc<dyn ConversationRepository>,
    policy: PolicyEngine,
}

impl WorkspaceService {
    pub fn new(
        workspaces: Arc<dyn WorkspaceRepository>,
        conversations: Arc<dyn ConversationRepository>,
        policy: PolicyEngine,
    ) -> Self {
        Self { workspaces, conversations, policy }
    }

    pub async fn create_conversation(
        &self,
        cmd: CreateConversationCommand,
    ) -> PouchlyResult<Conversation> {
        let role = self
            .workspaces
            .get_member_role(&cmd.workspace_id, &cmd.user_id)
            .await?;
        self.policy.evaluate_workspace_access(role, true)?;

        let conv = Conversation::new(
            cmd.workspace_id,
            cmd.project_id,
            cmd.title,
            cmd.provider_id,
            cmd.model_id,
            cmd.system_prompt,
        )?;
        self.conversations.save_conversation(&conv).await?;
        Ok(conv)
    }

    pub async fn post_user_message(&self, cmd: PostUserMessageCommand) -> PouchlyResult<Message> {
        let conv = self
            .conversations
            .find_conversation(&cmd.conversation_id)
            .await?
            .ok_or_else(|| PouchlyError::not_found("conversation", &cmd.conversation_id))?;
        let role = self
            .workspaces
            .get_member_role(&conv.workspace_id, &cmd.user_id)
            .await?;
        self.policy.evaluate_workspace_access(role, true)?;

        let branch_id = cmd
            .branch_id
            .or_else(|| conv.active_branch_id.clone())
            .unwrap_or_else(|| "main".to_string());

        let mut msg = Message::new(
            conv.id,
            cmd.parent_message_id,
            branch_id,
            pouchly_domain::MessageRole::User,
            cmd.content,
        )?;
        msg.attachment_ids = cmd.attachment_ids;
        self.conversations.save_message(&msg).await?;
        Ok(msg)
    }

    pub async fn list_conversations(
        &self,
        query: ListConversationsQuery,
    ) -> PouchlyResult<Vec<Conversation>> {
        let role = self
            .workspaces
            .get_member_role(&query.workspace_id, &query.user_id)
            .await?;
        self.policy.evaluate_workspace_access(role, false)?;
        self.conversations
            .list_conversations(&query.workspace_id, query.include_archived)
            .await
    }

    pub fn require_approval_error(approval_id: &str) -> PouchlyError {
        PouchlyError::new(
            ErrorCode::ToolApprovalRequired,
            format!("tool execution requires approval: {approval_id}"),
        )
        .with_detail("approval_id", approval_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_engine_enforces_roles_and_tool_risk() {
        let policy = PolicyEngine;
        assert!(policy.evaluate_workspace_access(Some(Role::Viewer), false).is_ok());
        assert!(policy.evaluate_workspace_access(Some(Role::Viewer), true).is_err());
        assert_eq!(
            policy.evaluate_tool_execution(Role::Member, true, ToolRiskLevel::ReadOnly),
            PolicyDecision::Allow
        );
        assert_eq!(
            policy.evaluate_tool_execution(Role::Member, true, ToolRiskLevel::Privileged),
            PolicyDecision::RequireApproval
        );
        assert_eq!(
            policy.evaluate_tool_execution(Role::Viewer, true, ToolRiskLevel::ReadOnly),
            PolicyDecision::Deny
        );
        assert_eq!(
            policy.evaluate_tool_execution(Role::Owner, false, ToolRiskLevel::ReadOnly),
            PolicyDecision::Deny
        );
    }
}
