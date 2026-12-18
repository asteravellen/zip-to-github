use async_trait::async_trait;
use pouchly_application::{
    ConversationRepository, McpRepository, ObjectStoragePort, SessionRepository, SyncRepository,
    UsageRepository, UserRepository, WorkspaceRepository,
};
use pouchly_domain::{
    Conversation, Device, McpServer, Message, MessageBranch, Project, Role, Session, SyncChange,
    ToolApprovalRequest, ToolAuditRecord, UsageRecord, User, Workspace,
};
use pouchly_error::{PouchlyError, PouchlyResult};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct InMemoryStore {
    pub users: Mutex<HashMap<String, User>>,
    pub devices: Mutex<HashMap<String, Device>>,
    pub sessions: Mutex<HashMap<String, Session>>,
    pub workspaces: Mutex<HashMap<String, Workspace>>,
    pub members: Mutex<HashMap<(String, String), Role>>,
    pub projects: Mutex<HashMap<String, Project>>,
    pub conversations: Mutex<HashMap<String, Conversation>>,
    pub messages: Mutex<HashMap<String, Message>>,
    pub branches: Mutex<HashMap<String, MessageBranch>>,
    pub mcp_servers: Mutex<HashMap<String, McpServer>>,
    pub approvals: Mutex<HashMap<String, ToolApprovalRequest>>,
    pub audits: Mutex<Vec<ToolAuditRecord>>,
    pub usages: Mutex<Vec<UsageRecord>>,
    pub sync_changes: Mutex<Vec<SyncChange>>,
    pub objects: Mutex<HashMap<String, Vec<u8>>>,
}

#[async_trait]
impl UserRepository for InMemoryStore {
    async fn insert(&self, user: &User) -> PouchlyResult<()> {
        self.users.lock().unwrap().insert(user.id.clone(), user.clone());
        Ok(())
    }
    async fn find_by_id(&self, id: &str) -> PouchlyResult<Option<User>> {
        Ok(self.users.lock().unwrap().get(id).cloned())
    }
    async fn find_by_email(&self, email: &str) -> PouchlyResult<Option<User>> {
        Ok(self.users.lock().unwrap().values().find(|u| u.email == email).cloned())
    }
}

#[async_trait]
impl SessionRepository for InMemoryStore {
    async fn insert_device(&self, device: &Device) -> PouchlyResult<()> {
        self.devices.lock().unwrap().insert(device.id.clone(), device.clone());
        Ok(())
    }
    async fn insert_session(&self, session: &Session) -> PouchlyResult<()> {
        self.sessions.lock().unwrap().insert(session.id.clone(), session.clone());
        Ok(())
    }
    async fn find_by_refresh_hash(&self, hash: &str) -> PouchlyResult<Option<Session>> {
        Ok(self.sessions.lock().unwrap().values().find(|s| s.refresh_token_hash == hash).cloned())
    }
    async fn revoke_session(&self, session_id: &str) -> PouchlyResult<()> {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(session_id) {
            s.revoked = true;
        }
        Ok(())
    }
}

#[async_trait]
impl WorkspaceRepository for InMemoryStore {
    async fn insert_workspace(&self, ws: &Workspace) -> PouchlyResult<()> {
        self.workspaces.lock().unwrap().insert(ws.id.clone(), ws.clone());
        Ok(())
    }
    async fn find_workspace(&self, id: &str) -> PouchlyResult<Option<Workspace>> {
        Ok(self.workspaces.lock().unwrap().get(id).cloned())
    }
    async fn list_for_user(&self, user_id: &str) -> PouchlyResult<Vec<Workspace>> {
        let members = self.members.lock().unwrap();
        let ws = self.workspaces.lock().unwrap();
        Ok(members
            .iter()
            .filter(|((_, uid), _)| uid == user_id)
            .filter_map(|((wid, _), _)| ws.get(wid).cloned())
            .collect())
    }
    async fn get_member_role(&self, workspace_id: &str, user_id: &str) -> PouchlyResult<Option<Role>> {
        Ok(self.members.lock().unwrap().get(&(workspace_id.to_string(), user_id.to_string())).copied())
    }
    async fn add_member(&self, workspace_id: &str, user_id: &str, role: Role) -> PouchlyResult<()> {
        self.members.lock().unwrap().insert((workspace_id.to_string(), user_id.to_string()), role);
        Ok(())
    }
    async fn insert_project(&self, project: &Project) -> PouchlyResult<()> {
        self.projects.lock().unwrap().insert(project.id.clone(), project.clone());
        Ok(())
    }
    async fn list_projects(&self, workspace_id: &str) -> PouchlyResult<Vec<Project>> {
        Ok(self.projects.lock().unwrap().values().filter(|p| p.workspace_id == workspace_id).cloned().collect())
    }
}

#[async_trait]
impl ConversationRepository for InMemoryStore {
    async fn save_conversation(&self, conv: &Conversation) -> PouchlyResult<()> {
        self.conversations.lock().unwrap().insert(conv.id.clone(), conv.clone());
        Ok(())
    }
    async fn find_conversation(&self, id: &str) -> PouchlyResult<Option<Conversation>> {
        Ok(self.conversations.lock().unwrap().get(id).cloned())
    }
    async fn list_conversations(&self, workspace_id: &str, include_archived: bool) -> PouchlyResult<Vec<Conversation>> {
        Ok(self.conversations.lock().unwrap().values().filter(|c| {
            c.workspace_id == workspace_id && (include_archived || !c.archived)
        }).cloned().collect())
    }
    async fn save_message(&self, msg: &Message) -> PouchlyResult<()> {
        self.messages.lock().unwrap().insert(msg.id.clone(), msg.clone());
        Ok(())
    }
    async fn list_messages(&self, conversation_id: &str, branch_id: Option<&str>) -> PouchlyResult<Vec<Message>> {
        let mut out: Vec<Message> = self.messages.lock().unwrap().values().filter(|m| {
            m.conversation_id == conversation_id && branch_id.map_or(true, |b| m.branch_id == b)
        }).cloned().collect();
        out.sort_by_key(|m| m.created_at);
        Ok(out)
    }
    async fn search_messages(&self, workspace_id: &str, query: &str, limit: usize) -> PouchlyResult<Vec<Message>> {
        let q = query.to_ascii_lowercase();
        let conv_ids: Vec<String> = self.conversations.lock().unwrap().values()
            .filter(|c| c.workspace_id == workspace_id).map(|c| c.id.clone()).collect();
        Ok(self.messages.lock().unwrap().values()
            .filter(|m| conv_ids.contains(&m.conversation_id) && m.content.to_ascii_lowercase().contains(&q))
            .take(limit).cloned().collect())
    }
    async fn save_branch(&self, branch: &MessageBranch) -> PouchlyResult<()> {
        self.branches.lock().unwrap().insert(branch.id.clone(), branch.clone());
        Ok(())
    }
}

#[async_trait]
impl McpRepository for InMemoryStore {
    async fn save_server(&self, server: &McpServer) -> PouchlyResult<()> {
        self.mcp_servers.lock().unwrap().insert(server.id.clone(), server.clone());
        Ok(())
    }
    async fn list_servers(&self, workspace_id: &str) -> PouchlyResult<Vec<McpServer>> {
        Ok(self.mcp_servers.lock().unwrap().values().filter(|s| s.workspace_id == workspace_id).cloned().collect())
    }
    async fn save_approval(&self, req: &ToolApprovalRequest) -> PouchlyResult<()> {
        self.approvals.lock().unwrap().insert(req.id.clone(), req.clone());
        Ok(())
    }
    async fn find_approval(&self, id: &str) -> PouchlyResult<Option<ToolApprovalRequest>> {
        Ok(self.approvals.lock().unwrap().get(id).cloned())
    }
    async fn record_audit(&self, record: &ToolAuditRecord) -> PouchlyResult<()> {
        self.audits.lock().unwrap().push(record.clone());
        Ok(())
    }
}

#[async_trait]
impl UsageRepository for InMemoryStore {
    async fn record(&self, usage: &UsageRecord) -> PouchlyResult<()> {
        self.usages.lock().unwrap().push(usage.clone());
        Ok(())
    }
    async fn total_cost_for_workspace(&self, workspace_id: &str) -> PouchlyResult<f64> {
        Ok(self.usages.lock().unwrap().iter().filter(|u| u.workspace_id == workspace_id).map(|u| u.cost_usd).sum())
    }
}

#[async_trait]
impl SyncRepository for InMemoryStore {
    async fn append_change(&self, change: &SyncChange) -> PouchlyResult<u64> {
        let mut log = self.sync_changes.lock().unwrap();
        log.push(change.clone());
        Ok(log.len() as u64)
    }
    async fn pull_since(&self, workspace_id: &str, cursor: u64, limit: usize) -> PouchlyResult<(u64, Vec<SyncChange>)> {
        let log = self.sync_changes.lock().unwrap();
        let start = cursor as usize;
        let items: Vec<SyncChange> = log.iter().skip(start).filter(|c| c.workspace_id == workspace_id).take(limit).cloned().collect();
        let next = (start + items.len()).min(log.len()) as u64;
        Ok((next, items))
    }
}

#[async_trait]
impl ObjectStoragePort for InMemoryStore {
    async fn put_object(&self, key: &str, bytes: &[u8]) -> PouchlyResult<()> {
        self.objects.lock().unwrap().insert(key.to_string(), bytes.to_vec());
        Ok(())
    }
    async fn get_object(&self, key: &str) -> PouchlyResult<Vec<u8>> {
        self.objects.lock().unwrap().get(key).cloned().ok_or_else(|| PouchlyError::not_found("object", key))
    }
    async fn delete_object(&self, key: &str) -> PouchlyResult<()> {
        self.objects.lock().unwrap().remove(key);
        Ok(())
    }
}
