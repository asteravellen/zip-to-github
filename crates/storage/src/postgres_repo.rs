//! PostgreSQL repository adapter implementing core `pouchly-application` ports via `sqlx` (Modules 75, 77).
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
use sqlx::{PgPool, Row};
use std::collections::BTreeSet;

#[derive(Clone)]
pub struct PostgresStore {
    pool: PgPool,
}

impl PostgresStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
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

#[async_trait]
impl UserRepository for PostgresStore {
    async fn insert(&self, user: &User) -> PouchlyResult<()> {
        sqlx::query(
            "INSERT INTO users (id, email, display_name, password_hash, is_active, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(&user.id).bind(&user.email).bind(&user.display_name).bind(&user.password_hash)
        .bind(user.is_active).bind(user.created_at).bind(user.updated_at)
        .execute(&self.pool).await
        .map_err(|e| PouchlyError::storage(format!("pg insert user failed: {e}")))?;
        Ok(())
    }

    async fn find_by_id(&self, id: &str) -> PouchlyResult<Option<User>> {
        let row = sqlx::query("SELECT id, email, display_name, password_hash, is_active, created_at, updated_at FROM users WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find_by_id user failed: {e}")))?;
        Ok(row.map(|r| User {
            id: r.get("id"), email: r.get("email"), display_name: r.get("display_name"),
            password_hash: r.get("password_hash"), is_active: r.get("is_active"),
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }))
    }

    async fn find_by_email(&self, email: &str) -> PouchlyResult<Option<User>> {
        let row = sqlx::query("SELECT id, email, display_name, password_hash, is_active, created_at, updated_at FROM users WHERE email = $1")
            .bind(email).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find_by_email user failed: {e}")))?;
        Ok(row.map(|r| User {
            id: r.get("id"), email: r.get("email"), display_name: r.get("display_name"),
            password_hash: r.get("password_hash"), is_active: r.get("is_active"),
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }))
    }
}

#[async_trait]
impl SessionRepository for PostgresStore {
    async fn insert_device(&self, d: &Device) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO devices (id, user_id, name, platform, last_seen_at, revoked) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(&d.id).bind(&d.user_id).bind(&d.name).bind(&d.platform).bind(d.last_seen_at).bind(d.revoked)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg insert_device failed: {e}")))?;
        Ok(())
    }

    async fn insert_session(&self, s: &Session) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO sessions (id, user_id, device_id, refresh_token_hash, expires_at, revoked, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(&s.id).bind(&s.user_id).bind(&s.device_id).bind(&s.refresh_token_hash).bind(s.expires_at).bind(s.revoked).bind(s.created_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg insert_session failed: {e}")))?;
        Ok(())
    }

    async fn find_by_refresh_hash(&self, hash: &str) -> PouchlyResult<Option<Session>> {
        let row = sqlx::query("SELECT id, user_id, device_id, refresh_token_hash, expires_at, revoked, created_at FROM sessions WHERE refresh_token_hash = $1")
            .bind(hash).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find_by_refresh_hash failed: {e}")))?;
        Ok(row.map(|r| Session {
            id: r.get("id"), user_id: r.get("user_id"), device_id: r.get("device_id"),
            refresh_token_hash: r.get("refresh_token_hash"), expires_at: r.get("expires_at"),
            revoked: r.get("revoked"), created_at: r.get("created_at"),
        }))
    }

    async fn revoke_session(&self, session_id: &str) -> PouchlyResult<()> {
        sqlx::query("UPDATE sessions SET revoked = TRUE WHERE id = $1")
            .bind(session_id).execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg revoke_session failed: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl WorkspaceRepository for PostgresStore {
    async fn insert_workspace(&self, ws: &Workspace) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO workspaces (id, name, owner_id, created_at, updated_at) VALUES ($1, $2, $3, $4, $5)")
            .bind(&ws.id).bind(&ws.name).bind(&ws.owner_id).bind(ws.created_at).bind(ws.updated_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg insert_workspace failed: {e}")))?;
        Ok(())
    }

    async fn find_workspace(&self, id: &str) -> PouchlyResult<Option<Workspace>> {
        let row = sqlx::query("SELECT id, name, owner_id, created_at, updated_at FROM workspaces WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find_workspace failed: {e}")))?;
        Ok(row.map(|r| Workspace {
            id: r.get("id"), name: r.get("name"), owner_id: r.get("owner_id"),
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }))
    }

    async fn list_for_user(&self, user_id: &str) -> PouchlyResult<Vec<Workspace>> {
        let rows = sqlx::query("SELECT w.id, w.name, w.owner_id, w.created_at, w.updated_at FROM workspaces w INNER JOIN workspace_members m ON m.workspace_id = w.id WHERE m.user_id = $1 ORDER BY w.updated_at DESC")
            .bind(user_id).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg list_for_user failed: {e}")))?;
        Ok(rows.into_iter().map(|r| Workspace {
            id: r.get("id"), name: r.get("name"), owner_id: r.get("owner_id"),
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }).collect())
    }

    async fn get_member_role(&self, workspace_id: &str, user_id: &str) -> PouchlyResult<Option<Role>> {
        let row = sqlx::query("SELECT role FROM workspace_members WHERE workspace_id = $1 AND user_id = $2")
            .bind(workspace_id).bind(user_id).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg get_member_role failed: {e}")))?;
        Ok(row.map(|r| match r.get::<String, _>("role").as_str() {
            "owner" => Role::Owner, "admin" => Role::Admin, "viewer" => Role::Viewer, _ => Role::Member,
        }))
    }

    async fn add_member(&self, workspace_id: &str, user_id: &str, role: Role) -> PouchlyResult<()> {
        let role_name = match role { Role::Owner => "owner", Role::Admin => "admin", Role::Member => "member", Role::Viewer => "viewer" };
        sqlx::query("INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, $3) ON CONFLICT (workspace_id, user_id) DO UPDATE SET role = EXCLUDED.role")
            .bind(workspace_id).bind(user_id).bind(role_name).execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg add_member failed: {e}")))?;
        Ok(())
    }

    async fn insert_project(&self, p: &Project) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO projects (id, workspace_id, name, description, default_system_prompt, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(&p.id).bind(&p.workspace_id).bind(&p.name).bind(&p.description).bind(&p.default_system_prompt)
            .bind(p.created_at).bind(p.updated_at).execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg insert_project failed: {e}")))?;
        Ok(())
    }

    async fn list_projects(&self, workspace_id: &str) -> PouchlyResult<Vec<Project>> {
        let rows = sqlx::query("SELECT id, workspace_id, name, description, default_system_prompt, created_at, updated_at FROM projects WHERE workspace_id = $1 ORDER BY updated_at DESC")
            .bind(workspace_id).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg list_projects failed: {e}")))?;
        Ok(rows.into_iter().map(|r| Project {
            id: r.get("id"), workspace_id: r.get("workspace_id"), name: r.get("name"),
            description: r.get("description"), default_system_prompt: r.get("default_system_prompt"),
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }).collect())
    }
}

#[async_trait]
impl ConversationRepository for PostgresStore {
    async fn save_conversation(&self, c: &Conversation) -> PouchlyResult<()> {
        sqlx::query(
            r#"INSERT INTO conversations (id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
               ON CONFLICT (id) DO UPDATE SET title=EXCLUDED.title, provider_id=EXCLUDED.provider_id, model_id=EXCLUDED.model_id,
                 system_prompt=EXCLUDED.system_prompt, active_branch_id=EXCLUDED.active_branch_id, archived=EXCLUDED.archived,
                 version=EXCLUDED.version, updated_at=EXCLUDED.updated_at"#,
        )
        .bind(&c.id).bind(&c.workspace_id).bind(&c.project_id).bind(&c.title).bind(&c.provider_id).bind(&c.model_id)
        .bind(&c.system_prompt).bind(&c.active_branch_id).bind(c.archived).bind(c.version as i64)
        .bind(c.created_at).bind(c.updated_at).execute(&self.pool).await
        .map_err(|e| PouchlyError::storage(format!("pg save_conversation failed: {e}")))?;
        Ok(())
    }

    async fn find_conversation(&self, id: &str) -> PouchlyResult<Option<Conversation>> {
        let row = sqlx::query("SELECT id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at FROM conversations WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find_conversation failed: {e}")))?;
        Ok(row.map(|r| Conversation {
            id: r.get("id"), workspace_id: r.get("workspace_id"), project_id: r.get("project_id"),
            title: r.get("title"), provider_id: r.get("provider_id"), model_id: r.get("model_id"),
            system_prompt: r.get("system_prompt"), active_branch_id: r.get("active_branch_id"),
            archived: r.get("archived"), version: r.get::<i64, _>("version").max(0) as u64,
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }))
    }

    async fn list_conversations(&self, workspace_id: &str, include_archived: bool) -> PouchlyResult<Vec<Conversation>> {
        let sql = if include_archived {
            "SELECT id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at FROM conversations WHERE workspace_id = $1 ORDER BY updated_at DESC"
        } else {
            "SELECT id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at FROM conversations WHERE workspace_id = $1 AND archived = FALSE ORDER BY updated_at DESC"
        };
        let rows = sqlx::query(sql).bind(workspace_id).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg list_conversations failed: {e}")))?;
        Ok(rows.into_iter().map(|r| Conversation {
            id: r.get("id"), workspace_id: r.get("workspace_id"), project_id: r.get("project_id"),
            title: r.get("title"), provider_id: r.get("provider_id"), model_id: r.get("model_id"),
            system_prompt: r.get("system_prompt"), active_branch_id: r.get("active_branch_id"),
            archived: r.get("archived"), version: r.get::<i64, _>("version").max(0) as u64,
            created_at: r.get("created_at"), updated_at: r.get("updated_at"),
        }).collect())
    }

    async fn save_message(&self, m: &Message) -> PouchlyResult<()> {
        let att_json = serde_json::to_string(&m.attachment_ids)
            .map_err(|e| PouchlyError::internal(format!("attachments json failed: {e}")))?;
        sqlx::query(
            "INSERT INTO messages (id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(&m.id).bind(&m.conversation_id).bind(&m.parent_message_id).bind(&m.branch_id).bind(msg_role_str(m.role))
        .bind(&m.content).bind(&m.provider_id).bind(&m.model_id).bind(att_json)
        .bind(m.input_tokens as i64).bind(m.output_tokens as i64).bind(m.version as i64).bind(m.created_at)
        .execute(&self.pool).await
        .map_err(|e| PouchlyError::storage(format!("pg save_message failed: {e}")))?;
        Ok(())
    }

    async fn list_messages(&self, conversation_id: &str, branch_id: Option<&str>) -> PouchlyResult<Vec<Message>> {
        let rows = match branch_id {
            Some(b) => sqlx::query("SELECT id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at FROM messages WHERE conversation_id = $1 AND branch_id = $2 ORDER BY created_at ASC").bind(conversation_id).bind(b).fetch_all(&self.pool).await,
            None => sqlx::query("SELECT id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at FROM messages WHERE conversation_id = $1 ORDER BY created_at ASC").bind(conversation_id).fetch_all(&self.pool).await,
        }.map_err(|e| PouchlyError::storage(format!("pg list_messages failed: {e}")))?;
        Ok(rows.into_iter().map(|r| {
            let raw_att: String = r.get("attachment_ids_json");
            Message {
                id: r.get("id"), conversation_id: r.get("conversation_id"), parent_message_id: r.get("parent_message_id"),
                branch_id: r.get("branch_id"), role: parse_msg_role(&r.get::<String, _>("role")),
                content: r.get("content"), provider_id: r.get("provider_id"), model_id: r.get("model_id"),
                attachment_ids: serde_json::from_str(&raw_att).unwrap_or_default(),
                input_tokens: r.get::<i64, _>("input_tokens").max(0) as u64,
                output_tokens: r.get::<i64, _>("output_tokens").max(0) as u64,
                version: r.get::<i64, _>("version").max(0) as u64,
                created_at: r.get("created_at"),
            }
        }).collect())
    }

    async fn search_messages(&self, workspace_id: &str, query: &str, limit: usize) -> PouchlyResult<Vec<Message>> {
        let pattern = format!("%{query}%");
        let rows = sqlx::query(
            "SELECT m.id, m.conversation_id, m.parent_message_id, m.branch_id, m.role, m.content, m.provider_id, m.model_id, m.attachment_ids_json, m.input_tokens, m.output_tokens, m.version, m.created_at FROM messages m INNER JOIN conversations c ON c.id = m.conversation_id WHERE c.workspace_id = $1 AND m.content ILIKE $2 ORDER BY m.created_at DESC LIMIT $3",
        ).bind(workspace_id).bind(pattern).bind(limit.clamp(1, 200) as i64).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg search_messages failed: {e}")))?;
        Ok(rows.into_iter().map(|r| {
            let raw_att: String = r.get("attachment_ids_json");
            Message {
                id: r.get("id"), conversation_id: r.get("conversation_id"), parent_message_id: r.get("parent_message_id"),
                branch_id: r.get("branch_id"), role: parse_msg_role(&r.get::<String, _>("role")),
                content: r.get("content"), provider_id: r.get("provider_id"), model_id: r.get("model_id"),
                attachment_ids: serde_json::from_str(&raw_att).unwrap_or_default(),
                input_tokens: r.get::<i64, _>("input_tokens").max(0) as u64,
                output_tokens: r.get::<i64, _>("output_tokens").max(0) as u64,
                version: r.get::<i64, _>("version").max(0) as u64,
                created_at: r.get("created_at"),
            }
        }).collect())
    }

    async fn save_branch(&self, b: &MessageBranch) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO message_branches (id, conversation_id, root_message_id, name, created_at) VALUES ($1,$2,$3,$4,$5)")
            .bind(&b.id).bind(&b.conversation_id).bind(&b.root_message_id).bind(&b.name).bind(b.created_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg save_branch failed: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl AttachmentRepository for PostgresStore {
    async fn save(&self, att: &Attachment) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO attachments (id, workspace_id, filename, mime_type, size_bytes, sha256, storage_key, indexed, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
            .bind(&att.id).bind(&att.workspace_id).bind(&att.filename).bind(&att.mime_type)
            .bind(att.size_bytes as i64).bind(&att.sha256).bind(&att.storage_key).bind(att.indexed).bind(att.created_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg save attachment failed: {e}")))?;
        Ok(())
    }

    async fn find(&self, id: &str) -> PouchlyResult<Option<Attachment>> {
        let row = sqlx::query("SELECT id, workspace_id, filename, mime_type, size_bytes, sha256, storage_key, indexed, created_at FROM attachments WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find attachment failed: {e}")))?;
        Ok(row.map(|r| Attachment {
            id: r.get("id"), workspace_id: r.get("workspace_id"), filename: r.get("filename"),
            mime_type: r.get("mime_type"), size_bytes: r.get::<i64, _>("size_bytes").max(0) as u64,
            sha256: r.get("sha256"), storage_key: r.get("storage_key"), indexed: r.get("indexed"),
            created_at: r.get("created_at"),
        }))
    }

    async fn list_for_workspace(&self, workspace_id: &str) -> PouchlyResult<Vec<Attachment>> {
        let rows = sqlx::query("SELECT id, workspace_id, filename, mime_type, size_bytes, sha256, storage_key, indexed, created_at FROM attachments WHERE workspace_id = $1 ORDER BY created_at DESC")
            .bind(workspace_id).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg list attachments failed: {e}")))?;
        Ok(rows.into_iter().map(|r| Attachment {
            id: r.get("id"), workspace_id: r.get("workspace_id"), filename: r.get("filename"),
            mime_type: r.get("mime_type"), size_bytes: r.get::<i64, _>("size_bytes").max(0) as u64,
            sha256: r.get("sha256"), storage_key: r.get("storage_key"), indexed: r.get("indexed"),
            created_at: r.get("created_at"),
        }).collect())
    }
}

#[async_trait]
impl McpRepository for PostgresStore {
    async fn save_server(&self, s: &McpServer) -> PouchlyResult<()> {
        let tools_json = serde_json::to_string(&s.allowed_tools).map_err(|e| PouchlyError::internal(e.to_string()))?;
        let transport = match s.transport { McpTransportKind::Stdio => "stdio", McpTransportKind::HttpSse => "http_sse", McpTransportKind::StreamableHttp => "streamable_http" };
        sqlx::query("INSERT INTO mcp_servers (id, workspace_id, name, transport, endpoint, status, allowed_tools_json, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT (id) DO UPDATE SET name=EXCLUDED.name, endpoint=EXCLUDED.endpoint, status=EXCLUDED.status, allowed_tools_json=EXCLUDED.allowed_tools_json")
            .bind(&s.id).bind(&s.workspace_id).bind(&s.name).bind(transport).bind(&s.endpoint)
            .bind(format!("{:?}", s.status).to_lowercase()).bind(tools_json).bind(s.created_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg save_server failed: {e}")))?;
        Ok(())
    }

    async fn list_servers(&self, workspace_id: &str) -> PouchlyResult<Vec<McpServer>> {
        let rows = sqlx::query("SELECT id, workspace_id, name, transport, endpoint, status, allowed_tools_json, created_at FROM mcp_servers WHERE workspace_id = $1")
            .bind(workspace_id).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg list_servers failed: {e}")))?;
        Ok(rows.into_iter().map(|r| {
            let raw_tools: String = r.get("allowed_tools_json");
            let allowed_tools: BTreeSet<String> = serde_json::from_str(&raw_tools).unwrap_or_default();
            let transport = match r.get::<String, _>("transport").as_str() { "stdio" => McpTransportKind::Stdio, "http_sse" => McpTransportKind::HttpSse, _ => McpTransportKind::StreamableHttp };
            let status = match r.get::<String, _>("status").as_str() { "connected" => McpServerStatus::Connected, "connecting" => McpServerStatus::Connecting, "degraded" => McpServerStatus::Degraded, "disconnected" => McpServerStatus::Disconnected, _ => McpServerStatus::Registered };
            McpServer { id: r.get("id"), workspace_id: r.get("workspace_id"), name: r.get("name"), transport, endpoint: r.get("endpoint"), status, allowed_tools, created_at: r.get("created_at") }
        }).collect())
    }

    async fn save_approval(&self, req: &ToolApprovalRequest) -> PouchlyResult<()> {
        let args_json = serde_json::to_string(&req.arguments).map_err(|e| PouchlyError::internal(e.to_string()))?;
        let risk = match req.risk_level { ToolRiskLevel::ReadOnly => "read_only", ToolRiskLevel::WriteLocal => "write_local", ToolRiskLevel::Network => "network", ToolRiskLevel::Privileged => "privileged" };
        let status = match req.status { ApprovalStatus::Pending => "pending", ApprovalStatus::Approved => "approved", ApprovalStatus::Denied => "denied", ApprovalStatus::Expired => "expired" };
        sqlx::query("INSERT INTO tool_approvals (id, workspace_id, conversation_id, requested_by_user_id, server_id, tool_name, arguments_json, risk_level, status, decided_by_user_id, decision_reason, created_at, decided_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) ON CONFLICT (id) DO UPDATE SET status=EXCLUDED.status, decided_by_user_id=EXCLUDED.decided_by_user_id, decision_reason=EXCLUDED.decision_reason, decided_at=EXCLUDED.decided_at")
            .bind(&req.id).bind(&req.workspace_id).bind(&req.conversation_id).bind(&req.requested_by_user_id).bind(&req.server_id).bind(&req.tool_name)
            .bind(args_json).bind(risk).bind(status).bind(&req.decided_by_user_id).bind(&req.decision_reason).bind(req.created_at).bind(req.decided_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg save_approval failed: {e}")))?;
        Ok(())
    }

    async fn find_approval(&self, id: &str) -> PouchlyResult<Option<ToolApprovalRequest>> {
        let row = sqlx::query("SELECT id, workspace_id, conversation_id, requested_by_user_id, server_id, tool_name, arguments_json, risk_level, status, decided_by_user_id, decision_reason, created_at, decided_at FROM tool_approvals WHERE id = $1")
            .bind(id).fetch_optional(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg find_approval failed: {e}")))?;
        Ok(row.map(|r| {
            let raw_args: String = r.get("arguments_json");
            let risk_level = match r.get::<String, _>("risk_level").as_str() { "write_local" => ToolRiskLevel::WriteLocal, "network" => ToolRiskLevel::Network, "privileged" => ToolRiskLevel::Privileged, _ => ToolRiskLevel::ReadOnly };
            let status = match r.get::<String, _>("status").as_str() { "approved" => ApprovalStatus::Approved, "denied" => ApprovalStatus::Denied, "expired" => ApprovalStatus::Expired, _ => ApprovalStatus::Pending };
            let decided_at: Option<DateTime<Utc>> = r.get("decided_at");
            ToolApprovalRequest {
                id: r.get("id"), workspace_id: r.get("workspace_id"), conversation_id: r.get("conversation_id"),
                requested_by_user_id: r.get("requested_by_user_id"), server_id: r.get("server_id"), tool_name: r.get("tool_name"),
                arguments: serde_json::from_str(&raw_args).unwrap_or(serde_json::Value::Null), risk_level, status,
                decided_by_user_id: r.get("decided_by_user_id"), decision_reason: r.get("decision_reason"),
                created_at: r.get("created_at"), decided_at,
            }
        }))
    }

    async fn record_audit(&self, rec: &ToolAuditRecord) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO tool_audit_logs (id, workspace_id, user_id, server_id, tool_name, approval_id, allowed, succeeded, duration_ms, summary, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)")
            .bind(&rec.id).bind(&rec.workspace_id).bind(&rec.user_id).bind(&rec.server_id).bind(&rec.tool_name)
            .bind(&rec.approval_id).bind(rec.allowed).bind(rec.succeeded).bind(rec.duration_ms as i64).bind(&rec.summary).bind(rec.created_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg record_audit failed: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl UsageRepository for PostgresStore {
    async fn record(&self, u: &UsageRecord) -> PouchlyResult<()> {
        sqlx::query("INSERT INTO usage_records (id, workspace_id, user_id, conversation_id, provider_id, model_id, input_tokens, output_tokens, cost_usd, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(&u.id).bind(&u.workspace_id).bind(&u.user_id).bind(&u.conversation_id).bind(&u.provider_id).bind(&u.model_id)
            .bind(u.input_tokens as i64).bind(u.output_tokens as i64).bind(u.cost_usd).bind(u.created_at)
            .execute(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg record usage failed: {e}")))?;
        Ok(())
    }

    async fn total_cost_for_workspace(&self, workspace_id: &str) -> PouchlyResult<f64> {
        let row = sqlx::query("SELECT COALESCE(SUM(cost_usd), 0.0)::DOUBLE PRECISION AS total FROM usage_records WHERE workspace_id = $1")
            .bind(workspace_id).fetch_one(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg total_cost failed: {e}")))?;
        Ok(row.get("total"))
    }
}

#[async_trait]
impl SyncRepository for PostgresStore {
    async fn append_change(&self, c: &SyncChange) -> PouchlyResult<u64> {
        let payload_json = serde_json::to_string(&c.payload).map_err(|e| PouchlyError::internal(e.to_string()))?;
        let op = match c.operation { SyncOperation::Upsert => "upsert", SyncOperation::Delete => "delete" };
        let row = sqlx::query("INSERT INTO sync_log (id, workspace_id, device_id, entity_type, entity_id, operation, version, payload_json, updated_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING seq")
            .bind(&c.id).bind(&c.workspace_id).bind(&c.device_id).bind(&c.entity_type).bind(&c.entity_id)
            .bind(op).bind(c.version as i64).bind(payload_json).bind(c.updated_at)
            .fetch_one(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg append_change failed: {e}")))?;
        Ok(row.get::<i64, _>("seq").max(0) as u64)
    }

    async fn pull_since(&self, workspace_id: &str, cursor: u64, limit: usize) -> PouchlyResult<(u64, Vec<SyncChange>)> {
        let rows = sqlx::query("SELECT seq, id, workspace_id, device_id, entity_type, entity_id, operation, version, payload_json, updated_at FROM sync_log WHERE workspace_id = $1 AND seq > $2 ORDER BY seq ASC LIMIT $3")
            .bind(workspace_id).bind(cursor as i64).bind(limit.clamp(1, 500) as i64).fetch_all(&self.pool).await
            .map_err(|e| PouchlyError::storage(format!("pg pull_since failed: {e}")))?;
        let mut next_cursor = cursor;
        let items = rows.into_iter().map(|r| {
            let seq = r.get::<i64, _>("seq").max(0) as u64;
            if seq > next_cursor { next_cursor = seq; }
            let op = if r.get::<String, _>("operation") == "delete" { SyncOperation::Delete } else { SyncOperation::Upsert };
            let raw_payload: String = r.get("payload_json");
            SyncChange {
                id: r.get("id"), workspace_id: r.get("workspace_id"), device_id: r.get("device_id"),
                entity_type: r.get("entity_type"), entity_id: r.get("entity_id"), operation: op,
                version: r.get::<i64, _>("version").max(0) as u64,
                payload: serde_json::from_str(&raw_payload).unwrap_or(serde_json::Value::Null),
                updated_at: r.get("updated_at"),
            }
        }).collect();
        Ok((next_cursor, items))
    }
}
