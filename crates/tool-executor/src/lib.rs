use chrono::Utc;
use pouchly_application::{McpRepository, PolicyDecision, PolicyEngine};
use pouchly_domain::{
    new_id, ApprovalStatus, Role, ToolApprovalRequest, ToolAuditRecord,
};
use pouchly_error::{ErrorCode, PouchlyError, PouchlyResult};
use pouchly_mcp::McpRegistry;
use std::sync::Arc;
use std::time::Instant;

/// Strict sandbox argument validator (Module 57).
pub struct ExecutionSandbox {
    pub max_arg_bytes: usize,
}

impl Default for ExecutionSandbox {
    fn default() -> Self {
        Self { max_arg_bytes: 32 * 1024 }
    }
}

impl ExecutionSandbox {
    pub fn validate_arguments(&self, args: &serde_json::Value) -> PouchlyResult<()> {
        let encoded = serde_json::to_vec(args)
            .map_err(|e| PouchlyError::validation(format!("invalid tool args json: {e}")))?;
        if encoded.len() > self.max_arg_bytes {
            return Err(PouchlyError::validation("tool arguments exceed sandbox size limit"));
        }
        Ok(())
    }
}

pub struct ToolExecutionService {
    policy: PolicyEngine,
    sandbox: ExecutionSandbox,
    repo: Arc<dyn McpRepository>,
}

impl ToolExecutionService {
    pub fn new(policy: PolicyEngine, sandbox: ExecutionSandbox, repo: Arc<dyn McpRepository>) -> Self {
        Self { policy, sandbox, repo }
    }

    /// Evaluates policy, sandbox, approval, executes tool via MCP, and writes an immutable audit log.
    pub async fn execute_tool(
        &self,
        registry: &McpRegistry,
        workspace_id: &str,
        conversation_id: &str,
        user_id: &str,
        role: Role,
        server_id: &str,
        tool_name: &str,
        arguments: serde_json::Value,
        approval_id: Option<&str>,
    ) -> PouchlyResult<serde_json::Value> {
        let started = Instant::now();
        let server = registry
            .get_server(server_id)
            .ok_or_else(|| PouchlyError::not_found("mcp_server", server_id))?;
        let tool = registry
            .get_tool(server_id, tool_name)
            .ok_or_else(|| PouchlyError::not_found("mcp_tool", tool_name))?;

        let server_allows = server.allowed_tools.contains(tool_name);
        let decision = self
            .policy
            .evaluate_tool_execution(role, server_allows, tool.risk_level);

        if decision == PolicyDecision::Deny {
            self.write_audit(workspace_id, user_id, server_id, tool_name, approval_id, false, false, started, "denied by policy").await?;
            return Err(PouchlyError::new(ErrorCode::ToolDenied, format!("tool denied: {tool_name}")));
        }

        if let Err(err) = self.sandbox.validate_arguments(&arguments) {
            self.write_audit(workspace_id, user_id, server_id, tool_name, approval_id, false, false, started, &err.message).await?;
            return Err(err);
        }

        if decision == PolicyDecision::RequireApproval {
            match approval_id {
                Some(id) => {
                    let req = self
                        .repo
                        .find_approval(id)
                        .await?
                        .ok_or_else(|| PouchlyError::not_found("tool_approval", id))?;
                    if req.status != ApprovalStatus::Approved || req.tool_name != tool_name || req.server_id != server_id {
                        self.write_audit(workspace_id, user_id, server_id, tool_name, Some(id), false, false, started, "approval not granted").await?;
                        return Err(PouchlyError::new(ErrorCode::ToolDenied, "tool approval not granted"));
                    }
                }
                None => {
                    let req = ToolApprovalRequest {
                        id: new_id("apr"),
                        workspace_id: workspace_id.to_string(),
                        conversation_id: conversation_id.to_string(),
                        requested_by_user_id: user_id.to_string(),
                        server_id: server_id.to_string(),
                        tool_name: tool_name.to_string(),
                        arguments,
                        risk_level: tool.risk_level,
                        status: ApprovalStatus::Pending,
                        decided_by_user_id: None,
                        decision_reason: None,
                        created_at: Utc::now(),
                        decided_at: None,
                    };
                    self.repo.save_approval(&req).await?;
                    self.write_audit(workspace_id, user_id, server_id, tool_name, Some(&req.id), false, false, started, "approval requested").await?;
                    return Err(PouchlyError::new(
                        ErrorCode::ToolApprovalRequired,
                        format!("approval required: {}", req.id),
                    ).with_detail("approval_id", req.id));
                }
            }
        }

        let transport = registry
            .get_transport(server_id)
            .ok_or_else(|| PouchlyError::not_found("mcp_transport", server_id))?;

        let params = serde_json::json!({ "name": tool_name, "arguments": arguments });
        match transport.call("tools/call", params).await {
            Ok(out) => {
                self.write_audit(workspace_id, user_id, server_id, tool_name, approval_id, true, true, started, "executed").await?;
                Ok(out)
            }
            Err(err) => {
                self.write_audit(workspace_id, user_id, server_id, tool_name, approval_id, true, false, started, &err.message).await?;
                Err(err)
            }
        }
    }

    pub async fn decide_approval(
        &self,
        approval_id: &str,
        approver_id: &str,
        role: Role,
        approved: bool,
        reason: Option<String>,
    ) -> PouchlyResult<ToolApprovalRequest> {
        if !role.can_approve_tools() {
            return Err(PouchlyError::forbidden("role cannot decide tool approvals"));
        }
        let mut req = self
            .repo
            .find_approval(approval_id)
            .await?
            .ok_or_else(|| PouchlyError::not_found("tool_approval", approval_id))?;
        req.status = if approved { ApprovalStatus::Approved } else { ApprovalStatus::Denied };
        req.decided_by_user_id = Some(approver_id.to_string());
        req.decision_reason = reason;
        req.decided_at = Some(Utc::now());
        self.repo.save_approval(&req).await?;
        Ok(req)
    }

    #[allow(clippy::too_many_arguments)]
    async fn write_audit(
        &self,
        workspace_id: &str,
        user_id: &str,
        server_id: &str,
        tool_name: &str,
        approval_id: Option<&str>,
        allowed: bool,
        succeeded: bool,
        started: Instant,
        summary: &str,
    ) -> PouchlyResult<()> {
        let record = ToolAuditRecord {
            id: new_id("aud"),
            workspace_id: workspace_id.to_string(),
            user_id: user_id.to_string(),
            server_id: server_id.to_string(),
            tool_name: tool_name.to_string(),
            approval_id: approval_id.map(str::to_string),
            allowed,
            succeeded,
            duration_ms: started.elapsed().as_millis() as u64,
            summary: summary.to_string(),
            created_at: Utc::now(),
        };
        self.repo.record_audit(&record).await
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use pouchly_domain::{McpServer, McpServerStatus, McpTransportKind};
    use pouchly_mcp::McpTransport;
    use pouchly_test_support::InMemoryStore;
    use std::collections::BTreeSet;

    struct EchoTransport;
    #[async_trait]
    impl McpTransport for EchoTransport {
        async fn call(&self, method: &str, params: serde_json::Value) -> PouchlyResult<serde_json::Value> {
            match method {
                "tools/list" => Ok(serde_json::json!({
                    "tools": [
                        { "name": "read_note", "description": "Read", "riskLevel": "read_only" },
                        { "name": "delete_file", "description": "Delete", "riskLevel": "privileged" }
                    ]
                })),
                "tools/call" => Ok(serde_json::json!({ "ok": true, "echo": params })),
                _ => Err(PouchlyError::mcp("unsupported")),
            }
        }
    }

    #[tokio::test]
    async fn enforces_approval_and_records_audit() {
        let store = Arc::new(InMemoryStore::default());
        let svc = ToolExecutionService::new(PolicyEngine, ExecutionSandbox::default(), store.clone());
        let mut reg = McpRegistry::default();
        reg.register_server(
            McpServer {
                id: "mcp_1".into(),
                workspace_id: "ws_1".into(),
                name: "Local".into(),
                transport: McpTransportKind::StreamableHttp,
                endpoint: "https://example.com/mcp".into(),
                status: McpServerStatus::Registered,
                allowed_tools: BTreeSet::from(["read_note".into(), "delete_file".into()]),
                created_at: Utc::now(),
            },
            Arc::new(EchoTransport),
        );
        reg.connect_and_discover("mcp_1").await.unwrap();

        // Read-only executes directly and audits
        let ok = svc.execute_tool(&reg, "ws_1", "conv_1", "usr_1", Role::Member, "mcp_1", "read_note", serde_json::json!({}), None).await;
        assert!(ok.is_ok());

        // Privileged requires approval first
        let err = svc.execute_tool(&reg, "ws_1", "conv_1", "usr_1", Role::Member, "mcp_1", "delete_file", serde_json::json!({}), None).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::ToolApprovalRequired);
        let approval_id = err.details.get("approval_id").cloned().unwrap();

        // Approve then execute
        svc.decide_approval(&approval_id, "usr_admin", Role::Admin, true, Some("verified".into())).await.unwrap();
        let after = svc.execute_tool(&reg, "ws_1", "conv_1", "usr_1", Role::Member, "mcp_1", "delete_file", serde_json::json!({}), Some(&approval_id)).await;
        assert!(after.is_ok());
        assert_eq!(store.audits.lock().unwrap().len(), 3);
    }
}
