CREATE INDEX IF NOT EXISTS idx_conversations_workspace_updated ON conversations(workspace_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_messages_conversation_branch ON messages(conversation_id, branch_id, created_at ASC);
CREATE INDEX IF NOT EXISTS idx_attachments_workspace ON attachments(workspace_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_mcp_servers_workspace ON mcp_servers(workspace_id);
CREATE INDEX IF NOT EXISTS idx_tool_approvals_status ON tool_approvals(workspace_id, status);
CREATE INDEX IF NOT EXISTS idx_tool_audit_workspace ON tool_audit_logs(workspace_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_usage_workspace ON usage_records(workspace_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_sync_log_workspace_seq ON sync_log(workspace_id, seq ASC);
