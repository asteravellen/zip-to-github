//! Full SQLite repository adapter implementing all `pouchly-application` ports via `sqlx` (Modules 76, 77).
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pouchly_application::{
    AttachmentRepository, ConversationRepository, McpRepository, SessionRepository,
    SyncRepository, UsageRepository, UserRepository, WorkspaceRepository,
};
use pouchly_domain::{
    ApprovalStatus, Attachment, Conversation, Device, McpServer, McpServerStatus, McpTransportKind,
    Message, MessageBranch, MessageRole, Project, Role, Session, SyncChange, SyncOperation,
    ToolApprovalRequest, ToolAuditRecord, ToolRiskLevel, UsageRecord, User, Workspace,
};
use pouchly_error::{PouchlyError, PouchlyResult};
use sqlx::{Row, SqlitePool};
use std::collections::BTreeSet;

#[derive(Clone)]
pub struct SqliteStore {
    pool: SqlitePool,
}

impl SqliteStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

/// Backward-compatible alias referenced in earlier docs.
pub type SqliteConversationRepo = SqliteStore;

fn parse_dt(raw: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn role_str(r: Role) -> &'static str {
    match r {
        Role::Owner => "owner",
        Role::Admin => "admin",
        Role::Member => "member",
        Role::Viewer => "viewer",
    }
}

fn parse_workspace_role(raw: &str) -> Role {
    match raw {
        "owner" => Role::Owner,
        "admin" => Role::Admin,
        "viewer" => Role::Viewer,
        _ => Role::Member,
    }
}

fn msg_role_str(role: MessageRole) -> &'static str {
    match role {
        MessageRole::System => "system",
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::Tool => "tool",
    }
}

fn parse_msg_role(raw: &str) -> MessageRole {
    match raw {
        "system" => MessageRole::System,
        "assistant" => MessageRole::Assistant,
        "tool" => MessageRole::Tool,
        _ => MessageRole::User,
    }
}

fn parse_transport(raw: &str) -> McpTransportKind {
    match raw {
        "stdio" => McpTransportKind::Stdio,
        "http_sse" => McpTransportKind::HttpSse,
        _ => McpTransportKind::StreamableHttp,
    }
}

fn transport_str(t: McpTransportKind) -> &'static str {
    match t {
        McpTransportKind::Stdio => "stdio",
        McpTransportKind::HttpSse => "http_sse",
        McpTransportKind::StreamableHttp => "streamable_http",
    }
}

fn risk_str(r: ToolRiskLevel) -> &'static str {
    match r {
        ToolRiskLevel::ReadOnly => "read_only",
        ToolRiskLevel::WriteLocal => "write_local",
        ToolRiskLevel::Network => "network",
        ToolRiskLevel::Privileged => "privileged",
    }
}

fn parse_risk(raw: &str) -> ToolRiskLevel {
    match raw {
        "write_local" => ToolRiskLevel::WriteLocal,
        "network" => ToolRiskLevel::Network,
        "privileged" => ToolRiskLevel::Privileged,
        _ => ToolRiskLevel::ReadOnly,
    }
}

fn approval_str(s: ApprovalStatus) -> &'static str {
    match s {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Denied => "denied",
        ApprovalStatus::Expired => "expired",
    }
}

fn parse_approval(raw: &str) -> ApprovalStatus {
    match raw {
        "approved" => ApprovalStatus::Approved,
        "denied" => ApprovalStatus::Denied,
        "expired" => ApprovalStatus::Expired,
        _ => ApprovalStatus::Pending,
    }
}

#[async_trait]
impl UserRepository for SqliteStore {
    async fn insert(&self, user: &User) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO users (id, email, display_name, password_hash, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&user.id)
        .bind(&user.email)
        .bind(&user.display_name)
        .bind(&user.password_hash)
        .bind(if user.is_active { 1i64 } else { 0i64 })
        .bind(user.created_at.to_rfc3339())
        .bind(user.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("user insert failed: {e}")))?;
        Ok(())
    }

    async fn find_by_id(&self, id: &str) -> PouchlyResult<Option<User>> {
        let row = sqlx::query("SELECT id, email, display_name, password_hash, is_active, created_at, updated_at FROM users WHERE id = ?1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("user find_by_id failed: {e}")))?;
        Ok(row.map(|r| User {
            id: r.get("id"),
            email: r.get("email"),
            display_name: r.get("display_name"),
            password_hash: r.get("password_hash"),
            is_active: r.get::<i64, _>("is_active") != 0,
            created_at: parse_dt(r.get("created_at")),
            updated_at: parse_dt(r.get("updated_at")),
        }))
    }

    async fn find_by_email(&self, email: &str) -> PouchlyResult<Option<User>> {
        let row = sqlx::query("SELECT id, email, display_name, password_hash, is_active, created_at, updated_at FROM users WHERE email = ?1")
            .bind(email)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("user find_by_email failed: {e}")))?;
        Ok(row.map(|r| User {
            id: r.get("id"),
            email: r.get("email"),
            display_name: r.get("display_name"),
            password_hash: r.get("password_hash"),
            is_active: r.get::<i64, _>("is_active") != 0,
            created_at: parse_dt(r.get("created_at")),
            updated_at: parse_dt(r.get("updated_at")),
        }))
    }
}

#[async_trait]
impl SessionRepository for SqliteStore {
    async fn insert_device(&self, device: &Device) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO devices (id, user_id, name, platform, last_seen_at, revoked) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .bind(&device.id)
        .bind(&device.user_id)
        .bind(&device.name)
        .bind(&device.platform)
        .bind(device.last_seen_at.to_rfc3339())
        .bind(if device.revoked { 1i64 } else { 0i64 })
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("insert_device failed: {e}")))?;
        Ok(())
    }

    async fn insert_session(&self, session: &Session) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO sessions (id, user_id, device_id, refresh_token_hash, expires_at, revoked, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&session.id)
        .bind(&session.user_id)
        .bind(&session.device_id)
        .bind(&session.refresh_token_hash)
        .bind(session.expires_at.to_rfc3339())
        .bind(if session.revoked { 1i64 } else { 0i64 })
        .bind(session.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("insert_session failed: {e}")))?;
        Ok(())
    }

    async fn find_by_refresh_hash(&self, hash: &str) -> PouchlyResult<Option<Session>> {
        let row = sqlx::query("SELECT id, user_id, device_id, refresh_token_hash, expires_at, revoked, created_at FROM sessions WHERE refresh_token_hash = ?1")
            .bind(hash)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("find_by_refresh_hash failed: {e}")))?;
        Ok(row.map(|r| Session {
            id: r.get("id"),
            user_id: r.get("user_id"),
            device_id: r.get("device_id"),
            refresh_token_hash: r.get("refresh_token_hash"),
            expires_at: parse_dt(r.get("expires_at")),
            revoked: r.get::<i64, _>("revoked") != 0,
            created_at: parse_dt(r.get("created_at")),
        }))
    }

    async fn revoke_session(&self, session_id: &str) -> PouchlyResult<()> {
        sqlx::query("UPDATE sessions SET revoked = 1 WHERE id = ?1")
            .bind(session_id)
            .execute(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("revoke_session failed: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl WorkspaceRepository for SqliteStore {
    async fn insert_workspace(&self, ws: &Workspace) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO workspaces (id, name, owner_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)")
            .bind(&ws.id)
            .bind(&ws.name)
            .bind(&ws.owner_id)
            .bind(ws.created_at.to_rfc3339())
            .bind(ws.updated_at.to_rfc3339())
            .execute(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("insert_workspace failed: {e}")))?;
        Ok(())
    }

    async fn find_workspace(&self, id: &str) -> PouchlyResult<Option<Workspace>> {
        let row = sqlx::query("SELECT id, name, owner_id, created_at, updated_at FROM workspaces WHERE id = ?1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("find_workspace failed: {e}")))?;
        Ok(row.map(|r| Workspace {
            id: r.get("id"),
            name: r.get("name"),
            owner_id: r.get("owner_id"),
            created_at: parse_dt(r.get("created_at")),
            updated_at: parse_dt(r.get("updated_at")),
        }))
    }

    async fn list_for_user(&self, user_id: &str) -> PouchlyResult<Vec<Workspace>> {
        let rows = sqlx::query(
            "SELECT w.id, w.name, w.owner_id, w.created_at, w.updated_at FROM workspaces w INNER JOIN workspace_members m ON m.workspace_id = w.id WHERE m.user_id = ?1 ORDER BY w.updated_at DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("list_for_user failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| Workspace {
                id: r.get("id"),
                name: r.get("name"),
                owner_id: r.get("owner_id"),
                created_at: parse_dt(r.get("created_at")),
                updated_at: parse_dt(r.get("updated_at")),
            })
            .collect())
    }

    async fn get_member_role(&self, workspace_id: &str, user_id: &str) -> PouchlyResult<Option<Role>> {
        let row = sqlx::query("SELECT role FROM workspace_members WHERE workspace_id = ?1 AND user_id = ?2")
            .bind(workspace_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("get_member_role failed: {e}")))?;
        Ok(row.map(|r| parse_workspace_role(&r.get::<String, _>("role"))))
    }

    async fn add_member(&self, workspace_id: &str, user_id: &str, role: Role) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES (?1, ?2, ?3) ON CONFLICT(workspace_id, user_id) DO UPDATE SET role = excluded.role",
        )
        .bind(workspace_id)
        .bind(user_id)
        .bind(role_str(role))
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("add_member failed: {e}")))?;
        Ok(())
    }

    async fn insert_project(&self, project: &Project) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO projects (id, workspace_id, name, description, default_system_prompt, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&project.id)
        .bind(&project.workspace_id)
        .bind(&project.name)
        .bind(&project.description)
        .bind(&project.default_system_prompt)
        .bind(project.created_at.to_rfc3339())
        .bind(project.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("insert_project failed: {e}")))?;
        Ok(())
    }

    async fn list_projects(&self, workspace_id: &str) -> PouchlyResult<Vec<Project>> {
        let rows = sqlx::query(
            "SELECT id, workspace_id, name, description, default_system_prompt, created_at, updated_at FROM projects WHERE workspace_id = ?1 ORDER BY updated_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("list_projects failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| Project {
                id: r.get("id"),
                workspace_id: r.get("workspace_id"),
                name: r.get("name"),
                description: r.get("description"),
                default_system_prompt: r.get("default_system_prompt"),
                created_at: parse_dt(r.get("created_at")),
                updated_at: parse_dt(r.get("updated_at")),
            })
            .collect())
    }
}

#[async_trait]
impl ConversationRepository for SqliteStore {
    async fn save_conversation(&self, conv: &Conversation) -> PouchlyResult<()> {
        sqlx::query(
            r#"INSERT INTO conversations
               (id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
               ON CONFLICT(id) DO UPDATE SET
                 title = excluded.title,
                 provider_id = excluded.provider_id,
                 model_id = excluded.model_id,
                 system_prompt = excluded.system_prompt,
                 active_branch_id = excluded.active_branch_id,
                 archived = excluded.archived,
                 version = excluded.version,
                 updated_at = excluded.updated_at"#,
        )
        .bind(&conv.id)
        .bind(&conv.workspace_id)
        .bind(&conv.project_id)
        .bind(&conv.title)
        .bind(&conv.provider_id)
        .bind(&conv.model_id)
        .bind(&conv.system_prompt)
        .bind(&conv.active_branch_id)
        .bind(if conv.archived { 1i64 } else { 0i64 })
        .bind(conv.version as i64)
        .bind(conv.created_at.to_rfc3339())
        .bind(conv.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("save_conversation failed: {e}")))?;
        Ok(())
    }

    async fn find_conversation(&self, id: &str) -> PouchlyResult<Option<Conversation>> {
        let row = sqlx::query(
            "SELECT id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at FROM conversations WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("find_conversation failed: {e}")))?;
        Ok(row.map(|r| Conversation {
            id: r.get("id"),
            workspace_id: r.get("workspace_id"),
            project_id: r.get("project_id"),
            title: r.get("title"),
            provider_id: r.get("provider_id"),
            model_id: r.get("model_id"),
            system_prompt: r.get("system_prompt"),
            active_branch_id: r.get("active_branch_id"),
            archived: r.get::<i64, _>("archived") != 0,
            version: r.get::<i64, _>("version").max(0) as u64,
            created_at: parse_dt(r.get("created_at")),
            updated_at: parse_dt(r.get("updated_at")),
        }))
    }

    async fn list_conversations(&self, workspace_id: &str, include_archived: bool) -> PouchlyResult<Vec<Conversation>> {
        let sql = if include_archived {
            "SELECT id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at FROM conversations WHERE workspace_id = ?1 ORDER BY updated_at DESC"
        } else {
            "SELECT id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at FROM conversations WHERE workspace_id = ?1 AND archived = 0 ORDER BY updated_at DESC"
        };
        let rows = sqlx::query(sql)
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("list_conversations failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| Conversation {
                id: r.get("id"),
                workspace_id: r.get("workspace_id"),
                project_id: r.get("project_id"),
                title: r.get("title"),
                provider_id: r.get("provider_id"),
                model_id: r.get("model_id"),
                system_prompt: r.get("system_prompt"),
                active_branch_id: r.get("active_branch_id"),
                archived: r.get::<i64, _>("archived") != 0,
                version: r.get::<i64, _>("version").max(0) as u64,
                created_at: parse_dt(r.get("created_at")),
                updated_at: parse_dt(r.get("updated_at")),
            })
            .collect())
    }

    async fn save_message(&self, msg: &Message) -> PouchlyResult<()> {
        let attachments_json = serde_json::to_string(&msg.attachment_ids)
            .map_err(|e| PouchlyError::internal(format!("attachments json failed: {e}")))?;
        sqlx::query(
            r#"INSERT INTO messages
               (id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"#,
        )
        .bind(&msg.id)
        .bind(&msg.conversation_id)
        .bind(&msg.parent_message_id)
        .bind(&msg.branch_id)
        .bind(msg_role_str(msg.role))
        .bind(&msg.content)
        .bind(&msg.provider_id)
        .bind(&msg.model_id)
        .bind(attachments_json)
        .bind(msg.input_tokens as i64)
        .bind(msg.output_tokens as i64)
        .bind(msg.version as i64)
        .bind(msg.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("save_message failed: {e}")))?;
        Ok(())
    }

    async fn list_messages(&self, conversation_id: &str, branch_id: Option<&str>) -> PouchlyResult<Vec<Message>> {
        let rows = match branch_id {
            Some(b) => {
                sqlx::query("SELECT id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at FROM messages WHERE conversation_id = ?1 AND branch_id = ?2 ORDER BY created_at ASC")
                    .bind(conversation_id)
                    .bind(b)
                    .fetch_all(&self.pool)
                    .await
            }
            None => {
                sqlx::query("SELECT id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at FROM messages WHERE conversation_id = ?1 ORDER BY created_at ASC")
                    .bind(conversation_id)
                    .fetch_all(&self.pool)
                    .await
            }
        }
        .map_err(|e| PouchlyError::storage(format!("list_messages failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let raw_att: String = r.get("attachment_ids_json");
                Message {
                    id: r.get("id"),
                    conversation_id: r.get("conversation_id"),
                    parent_message_id: r.get("parent_message_id"),
                    branch_id: r.get("branch_id"),
                    role: parse_msg_role(&r.get::<String, _>("role")),
                    content: r.get("content"),
                    provider_id: r.get("provider_id"),
                    model_id: r.get("model_id"),
                    attachment_ids: serde_json::from_str(&raw_att).unwrap_or_default(),
                    input_tokens: r.get::<i64, _>("input_tokens").max(0) as u64,
                    output_tokens: r.get::<i64, _>("output_tokens").max(0) as u64,
                    version: r.get::<i64, _>("version").max(0) as u64,
                    created_at: parse_dt(r.get("created_at")),
                }
            })
            .collect())
    }

    async fn search_messages(&self, workspace_id: &str, query: &str, limit: usize) -> PouchlyResult<Vec<Message>> {
        let pattern = format!("%{query}%");
        let rows = sqlx::query(
            r#"SELECT m.id, m.conversation_id, m.parent_message_id, m.branch_id, m.role, m.content,
                      m.provider_id, m.model_id, m.attachment_ids_json, m.input_tokens, m.output_tokens, m.version, m.created_at
               FROM messages m
               INNER JOIN conversations c ON c.id = m.conversation_id
               WHERE c.workspace_id = ?1 AND m.content LIKE ?2
               ORDER BY m.created_at DESC
               LIMIT ?3"#,
        )
        .bind(workspace_id)
        .bind(pattern)
        .bind(limit.clamp(1, 200) as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("search_messages failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let raw_att: String = r.get("attachment_ids_json");
                Message {
                    id: r.get("id"),
                    conversation_id: r.get("conversation_id"),
                    parent_message_id: r.get("parent_message_id"),
                    branch_id: r.get("branch_id"),
                    role: parse_msg_role(&r.get::<String, _>("role")),
                    content: r.get("content"),
                    provider_id: r.get("provider_id"),
                    model_id: r.get("model_id"),
                    attachment_ids: serde_json::from_str(&raw_att).unwrap_or_default(),
                    input_tokens: r.get::<i64, _>("input_tokens").max(0) as u64,
                    output_tokens: r.get::<i64, _>("output_tokens").max(0) as u64,
                    version: r.get::<i64, _>("version").max(0) as u64,
                    created_at: parse_dt(r.get("created_at")),
                }
            })
            .collect())
    }

    async fn save_branch(&self, branch: &MessageBranch) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO message_branches (id, conversation_id, root_message_id, name, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(&branch.id)
        .bind(&branch.conversation_id)
        .bind(&branch.root_message_id)
        .bind(&branch.name)
        .bind(branch.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("save_branch failed: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl AttachmentRepository for SqliteStore {
    async fn save(&self, att: &Attachment) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO attachments (id, workspace_id, filename, mime_type, size_bytes, sha256, storage_key, indexed, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(&att.id)
        .bind(&att.workspace_id)
        .bind(&att.filename)
        .bind(&att.mime_type)
        .bind(att.size_bytes as i64)
        .bind(&att.sha256)
        .bind(&att.storage_key)
        .bind(if att.indexed { 1i64 } else { 0i64 })
        .bind(att.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("save attachment failed: {e}")))?;
        Ok(())
    }

    async fn find(&self, id: &str) -> PouchlyResult<Option<Attachment>> {
        let row = sqlx::query(
            "SELECT id, workspace_id, filename, mime_type, size_bytes, sha256, storage_key, indexed, created_at FROM attachments WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("find attachment failed: {e}")))?;
        Ok(row.map(|r| Attachment {
            id: r.get("id"),
            workspace_id: r.get("workspace_id"),
            filename: r.get("filename"),
            mime_type: r.get("mime_type"),
            size_bytes: r.get::<i64, _>("size_bytes").max(0) as u64,
            sha256: r.get("sha256"),
            storage_key: r.get("storage_key"),
            indexed: r.get::<i64, _>("indexed") != 0,
            created_at: parse_dt(r.get("created_at")),
        }))
    }

    async fn list_for_workspace(&self, workspace_id: &str) -> PouchlyResult<Vec<Attachment>> {
        let rows = sqlx::query(
            "SELECT id, workspace_id, filename, mime_type, size_bytes, sha256, storage_key, indexed, created_at FROM attachments WHERE workspace_id = ?1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("list attachments failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| Attachment {
                id: r.get("id"),
                workspace_id: r.get("workspace_id"),
                filename: r.get("filename"),
                mime_type: r.get("mime_type"),
                size_bytes: r.get::<i64, _>("size_bytes").max(0) as u64,
                sha256: r.get("sha256"),
                storage_key: r.get("storage_key"),
                indexed: r.get::<i64, _>("indexed") != 0,
                created_at: parse_dt(r.get("created_at")),
            })
            .collect())
    }
}

#[async_trait]
impl McpRepository for SqliteStore {
    async fn save_server(&self, server: &McpServer) -> PouchlyResult<()> {
        let tools_json = serde_json::to_string(&server.allowed_tools)
            .map_err(|e| PouchlyError::internal(format!("allowed_tools json failed: {e}")))?;
        sqlx::query(
            r#"INSERT INTO mcp_servers (id, workspace_id, name, transport, endpoint, status, allowed_tools_json, created_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, endpoint = excluded.endpoint, status = excluded.status, allowed_tools_json = excluded.allowed_tools_json"#,
        )
        .bind(&server.id)
        .bind(&server.workspace_id)
        .bind(&server.name)
        .bind(transport_str(server.transport))
        .bind(&server.endpoint)
        .bind(format!("{:?}", server.status).to_lowercase())
        .bind(tools_json)
        .bind(server.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("save_server failed: {e}")))?;
        Ok(())
    }

    async fn list_servers(&self, workspace_id: &str) -> PouchlyResult<Vec<McpServer>> {
        let rows = sqlx::query(
            "SELECT id, workspace_id, name, transport, endpoint, status, allowed_tools_json, created_at FROM mcp_servers WHERE workspace_id = ?1",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("list_servers failed: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let raw_tools: String = r.get("allowed_tools_json");
                let allowed_tools: BTreeSet<String> = serde_json::from_str(&raw_tools).unwrap_or_default();
                let status = match r.get::<String, _>("status").as_str() {
                    "connected" => McpServerStatus::Connected,
                    "connecting" => McpServerStatus::Connecting,
                    "degraded" => McpServerStatus::Degraded,
                    "disconnected" => McpServerStatus::Disconnected,
                    _ => McpServerStatus::Registered,
                };
                McpServer {
                    id: r.get("id"),
                    workspace_id: r.get("workspace_id"),
                    name: r.get("name"),
                    transport: parse_transport(&r.get::<String, _>("transport")),
                    endpoint: r.get("endpoint"),
                    status,
                    allowed_tools,
                    created_at: parse_dt(r.get("created_at")),
                }
            })
            .collect())
    }

    async fn save_approval(&self, req: &ToolApprovalRequest) -> PouchlyResult<()> {
        let args_json = serde_json::to_string(&req.arguments)
            .map_err(|e| PouchlyError::internal(format!("approval args json failed: {e}")))?;
        sqlx::query(
            r#"INSERT INTO tool_approvals
               (id, workspace_id, conversation_id, requested_by_user_id, server_id, tool_name, arguments_json, risk_level, status, decided_by_user_id, decision_reason, created_at, decided_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
               ON CONFLICT(id) DO UPDATE SET status = excluded.status, decided_by_user_id = excluded.decided_by_user_id, decision_reason = excluded.decision_reason, decided_at = excluded.decided_at"#,
        )
        .bind(&req.id)
        .bind(&req.workspace_id)
        .bind(&req.conversation_id)
        .bind(&req.requested_by_user_id)
        .bind(&req.server_id)
        .bind(&req.tool_name)
        .bind(args_json)
        .bind(risk_str(req.risk_level))
        .bind(approval_str(req.status))
        .bind(&req.decided_by_user_id)
        .bind(&req.decision_reason)
        .bind(req.created_at.to_rfc3339())
        .bind(req.decided_at.map(|d| d.to_rfc3339()))
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("save_approval failed: {e}")))?;
        Ok(())
    }

    async fn find_approval(&self, id: &str) -> PouchlyResult<Option<ToolApprovalRequest>> {
        let row = sqlx::query(
            "SELECT id, workspace_id, conversation_id, requested_by_user_id, server_id, tool_name, arguments_json, risk_level, status, decided_by_user_id, decision_reason, created_at, decided_at FROM tool_approvals WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("find_approval failed: {e}")))?;
        Ok(row.map(|r| {
            let raw_args: String = r.get("arguments_json");
            let decided_raw: Option<String> = r.get("decided_at");
            ToolApprovalRequest {
                id: r.get("id"),
                workspace_id: r.get("workspace_id"),
                conversation_id: r.get("conversation_id"),
                requested_by_user_id: r.get("requested_by_user_id"),
                server_id: r.get("server_id"),
                tool_name: r.get("tool_name"),
                arguments: serde_json::from_str(&raw_args).unwrap_or(serde_json::Value::Null),
                risk_level: parse_risk(&r.get::<String, _>("risk_level")),
                status: parse_approval(&r.get::<String, _>("status")),
                decided_by_user_id: r.get("decided_by_user_id"),
                decision_reason: r.get("decision_reason"),
                created_at: parse_dt(r.get("created_at")),
                decided_at: decided_raw.map(parse_dt),
            }
        }))
    }

    async fn record_audit(&self, record: &ToolAuditRecord) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO tool_audit_logs (id, workspace_id, user_id, server_id, tool_name, approval_id, allowed, succeeded, duration_ms, summary, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )
        .bind(&record.id)
        .bind(&record.workspace_id)
        .bind(&record.user_id)
        .bind(&record.server_id)
        .bind(&record.tool_name)
        .bind(&record.approval_id)
        .bind(if record.allowed { 1i64 } else { 0i64 })
        .bind(if record.succeeded { 1i64 } else { 0i64 })
        .bind(record.duration_ms as i64)
        .bind(&record.summary)
        .bind(record.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("record_audit failed: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl UsageRepository for SqliteStore {
    async fn record(&self, usage: &UsageRecord) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO usage_records (id, workspace_id, user_id, conversation_id, provider_id, model_id, input_tokens, output_tokens, cost_usd, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(&usage.id)
        .bind(&usage.workspace_id)
        .bind(&usage.user_id)
        .bind(&usage.conversation_id)
        .bind(&usage.provider_id)
        .bind(&usage.model_id)
        .bind(usage.input_tokens as i64)
        .bind(usage.output_tokens as i64)
        .bind(usage.cost_usd)
        .bind(usage.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("record usage failed: {e}")))?;
        Ok(())
    }

    async fn total_cost_for_workspace(&self, workspace_id: &str) -> PouchlyResult<f64> {
        let row = sqlx::query("SELECT COALESCE(SUM(cost_usd), 0.0) AS total FROM usage_records WHERE workspace_id = ?1")
            .bind(workspace_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| PouchlyError::storage(format!("total_cost failed: {e}")))?;
        Ok(row.get("total"))
    }
}

#[async_trait]
impl SyncRepository for SqliteStore {
    async fn append_change(&self, change: &SyncChange) -> PouchlyResult<u64> {
        let payload_json = serde_json::to_string(&change.payload)
            .map_err(|e| PouchlyError::internal(format!("sync payload json failed: {e}")))?;
        let op = match change.operation {
            SyncOperation::Upsert => "upsert",
            SyncOperation::Delete => "delete",
        };
        let res = sqlx::query(
            "INSERT INTO sync_log (id, workspace_id, device_id, entity_type, entity_id, operation, version, payload_json, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(&change.id)
        .bind(&change.workspace_id)
        .bind(&change.device_id)
        .bind(&change.entity_type)
        .bind(&change.entity_id)
        .bind(op)
        .bind(change.version as i64)
        .bind(payload_json)
        .bind(change.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("append_change failed: {e}")))?;
        Ok(res.last_insert_rowid().max(0) as u64)
    }

    async fn pull_since(&self, workspace_id: &str, cursor: u64, limit: usize) -> PouchlyResult<(u64, Vec<SyncChange>)> {
        let rows = sqlx::query(
            "SELECT seq, id, workspace_id, device_id, entity_type, entity_id, operation, version, payload_json, updated_at FROM sync_log WHERE workspace_id = ?1 AND seq > ?2 ORDER BY seq ASC LIMIT ?3",
        )
        .bind(workspace_id)
        .bind(cursor as i64)
        .bind(limit.clamp(1, 500) as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("pull_since failed: {e}")))?;
        let mut next_cursor = cursor;
        let items = rows
            .into_iter()
            .map(|r| {
                let seq = r.get::<i64, _>("seq").max(0) as u64;
                if seq > next_cursor {
                    next_cursor = seq;
                }
                let op = if r.get::<String, _>("operation") == "delete" {
                    SyncOperation::Delete
                } else {
                    SyncOperation::Upsert
                };
                let raw_payload: String = r.get("payload_json");
                SyncChange {
                    id: r.get("id"),
                    workspace_id: r.get("workspace_id"),
                    device_id: r.get("device_id"),
                    entity_type: r.get("entity_type"),
                    entity_id: r.get("entity_id"),
                    operation: op,
                    version: r.get::<i64, _>("version").max(0) as u64,
                    payload: serde_json::from_str(&raw_payload).unwrap_or(serde_json::Value::Null),
                    updated_at: parse_dt(r.get("updated_at")),
                }
            })
            .collect();
        Ok((next_cursor, items))
    }
}
