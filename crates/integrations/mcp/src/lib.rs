use async_trait::async_trait;
use pouchly_domain::{McpServer, McpServerStatus, McpTransportKind, ToolDefinition, ToolRiskLevel};
use pouchly_error::{PouchlyError, PouchlyResult};
use pouchly_network::{build_http_client, validate_request_target, NetworkPolicy};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: u64,
    pub result: Option<serde_json::Value>,
    pub error: Option<serde_json::Value>,
}

/// MCP transport contract (Module 50).
#[async_trait]
pub trait McpTransport: Send + Sync {
    async fn call(&self, method: &str, params: serde_json::Value) -> PouchlyResult<serde_json::Value>;
}

/// Streamable HTTP JSON-RPC MCP transport with SSRF protection.
pub struct HttpMcpTransport {
    endpoint: String,
    client: reqwest::Client,
}

impl HttpMcpTransport {
    pub fn new(endpoint: &str, policy: &NetworkPolicy) -> PouchlyResult<Self> {
        let validated = validate_request_target(endpoint, policy)?;
        let client = build_http_client(policy)?;
        Ok(Self { endpoint: validated, client })
    }
}

#[async_trait]
impl McpTransport for HttpMcpTransport {
    async fn call(&self, method: &str, params: serde_json::Value) -> PouchlyResult<serde_json::Value> {
        let body = JsonRpcRequest {
            jsonrpc: "2.0".into(),
            id: 1,
            method: method.into(),
            params,
        };
        let resp = self
            .client
            .post(&self.endpoint)
            .json(&body)
            .send()
            .await
            .map_err(|e| PouchlyError::mcp(format!("transport request failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(PouchlyError::mcp(format!("mcp endpoint HTTP {}", resp.status())));
        }
        let rpc: JsonRpcResponse = resp
            .json()
            .await
            .map_err(|e| PouchlyError::mcp(format!("invalid json-rpc response: {e}")))?;
        if let Some(err) = rpc.error {
            return Err(PouchlyError::mcp(format!("mcp error: {err}")));
        }
        Ok(rpc.result.unwrap_or(serde_json::Value::Null))
    }
}

/// MCP Registry, Discovery, and Lifecycle Manager (Modules 49, 51, 52, 53).
#[derive(Default)]
pub struct McpRegistry {
    servers: HashMap<String, McpServer>,
    transports: HashMap<String, Arc<dyn McpTransport>>,
    tools: HashMap<(String, String), ToolDefinition>,
}

impl McpRegistry {
    pub fn register_server(&mut self, mut server: McpServer, transport: Arc<dyn McpTransport>) {
        server.status = McpServerStatus::Registered;
        let id = server.id.clone();
        self.servers.insert(id.clone(), server);
        self.transports.insert(id, transport);
    }

    pub async fn connect_and_discover(&mut self, server_id: &str) -> PouchlyResult<Vec<ToolDefinition>> {
        let transport = self
            .transports
            .get(server_id)
            .cloned()
            .ok_or_else(|| PouchlyError::not_found("mcp_server", server_id))?;

        if let Some(s) = self.servers.get_mut(server_id) {
            s.status = McpServerStatus::Connecting;
        }
        let result = transport
            .call("tools/list", serde_json::json!({}))
            .await;
        match result {
            Ok(val) => {
                let mut discovered = Vec::new();
                if let Some(arr) = val.get("tools").and_then(|t| t.as_array()) {
                    for item in arr {
                        let Some(name) = item.get("name").and_then(|n| n.as_str()) else {
                            continue;
                        };
                        let risk = match item.get("riskLevel").and_then(|r| r.as_str()) {
                            Some("write_local") => ToolRiskLevel::WriteLocal,
                            Some("network") => ToolRiskLevel::Network,
                            Some("privileged") => ToolRiskLevel::Privileged,
                            _ => ToolRiskLevel::ReadOnly,
                        };
                        let def = ToolDefinition {
                            server_id: server_id.to_string(),
                            name: name.to_string(),
                            description: item.get("description").and_then(|d| d.as_str()).unwrap_or("").to_string(),
                            input_schema: item.get("inputSchema").cloned().unwrap_or(serde_json::json!({})),
                            risk_level: risk,
                        };
                        self.tools.insert((server_id.to_string(), name.to_string()), def.clone());
                        discovered.push(def);
                    }
                }
                if let Some(s) = self.servers.get_mut(server_id) {
                    s.status = McpServerStatus::Connected;
                }
                Ok(discovered)
            }
            Err(err) => {
                if let Some(s) = self.servers.get_mut(server_id) {
                    s.status = McpServerStatus::Degraded;
                }
                Err(err)
            }
        }
    }

    pub fn get_server(&self, server_id: &str) -> Option<&McpServer> {
        self.servers.get(server_id)
    }

    pub fn get_tool(&self, server_id: &str, name: &str) -> Option<&ToolDefinition> {
        self.tools.get(&(server_id.to_string(), name.to_string()))
    }

    pub fn get_transport(&self, server_id: &str) -> Option<Arc<dyn McpTransport>> {
        self.transports.get(server_id).cloned()
    }

    pub fn validate_transport_allowed(transport: McpTransportKind, allow_stdio: bool) -> PouchlyResult<()> {
        if transport == McpTransportKind::Stdio && !allow_stdio {
            return Err(PouchlyError::forbidden("stdio MCP transport is disabled by policy"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::collections::BTreeSet;

    struct FakeTransport;
    #[async_trait]
    impl McpTransport for FakeTransport {
        async fn call(&self, method: &str, _params: serde_json::Value) -> PouchlyResult<serde_json::Value> {
            assert_eq!(method, "tools/list");
            Ok(serde_json::json!({
                "tools": [{"name": "search_docs", "description": "Search workspace docs", "riskLevel": "read_only"}]
            }))
        }
    }

    #[tokio::test]
    async fn discovers_tools_and_updates_lifecycle() {
        let mut reg = McpRegistry::default();
        let server = McpServer {
            id: "mcp_1".into(),
            workspace_id: "ws_1".into(),
            name: "Docs".into(),
            transport: McpTransportKind::StreamableHttp,
            endpoint: "https://example.com/mcp".into(),
            status: McpServerStatus::Registered,
            allowed_tools: BTreeSet::from(["search_docs".into()]),
            created_at: Utc::now(),
        };
        reg.register_server(server, Arc::new(FakeTransport));
        let tools = reg.connect_and_discover("mcp_1").await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(reg.get_server("mcp_1").unwrap().status, McpServerStatus::Connected);
    }
}
