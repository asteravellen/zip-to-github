use futures::StreamExt;
pub mod streaming;

use async_trait::async_trait;
use chrono::Utc;
use pouchly_domain::{
    new_id, Message, MessageRole, ModelCapabilities, ModelDescriptor, ProviderKind, UsageRecord,
};
use pouchly_error::{ErrorCode, PouchlyError, PouchlyResult};
use pouchly_network::{build_http_client, exponential_backoff_ms, validate_request_target, NetworkPolicy};
use pouchly_security::SecretString;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiMessage {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRequest {
    pub provider_id: String,
    pub model_id: String,
    pub system_prompt: Option<String>,
    pub messages: Vec<AiMessage>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    pub require_tools: bool,
    pub require_vision: bool,
    pub stream: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiResponse {
    pub provider_id: String,
    pub model_id: String,
    pub content: String,
    pub finish_reason: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone)]
pub enum StreamChunk {
    Delta(String),
    Completed { finish_reason: String, input_tokens: u64, output_tokens: u64 },
    Error(PouchlyError),
}

/// Unified provider contract implemented by every AI adapter (Modules 29–33).
#[async_trait]
pub trait AiProviderAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn kind(&self) -> ProviderKind;
    fn display_name(&self) -> &str;
    async fn complete(&self, req: &AiRequest) -> PouchlyResult<AiResponse>;
    async fn stream(&self, req: &AiRequest, tx: mpsc::Sender<StreamChunk>) -> PouchlyResult<()> {
        let resp = self.complete(req).await?;
        let _ = tx.send(StreamChunk::Delta(resp.content)).await;
        let _ = tx
            .send(StreamChunk::Completed {
                finish_reason: resp.finish_reason,
                input_tokens: resp.input_tokens,
                output_tokens: resp.output_tokens,
            })
            .await;
        Ok(())
    }
}

/// Model catalog holding descriptors and capability flags (Modules 27, 34).
#[derive(Default, Clone)]
pub struct ModelCatalog {
    models: HashMap<String, ModelDescriptor>,
}

impl ModelCatalog {
    pub fn with_defaults() -> Self {
        let mut catalog = Self::default();
        catalog.register(ModelDescriptor {
            id: "gpt-4o-mini".into(),
            provider_id: "openai".into(),
            display_name: "GPT-4o mini".into(),
            context_window: 128_000,
            max_output_tokens: 16_384,
            capabilities: ModelCapabilities {
                streaming: true,
                tools: true,
                vision: true,
                json_mode: true,
                reasoning: false,
            },
            input_cost_per_1m_usd: 0.15,
            output_cost_per_1m_usd: 0.60,
        });
        catalog.register(ModelDescriptor {
            id: "claude-3-5-sonnet-latest".into(),
            provider_id: "anthropic".into(),
            display_name: "Claude 3.5 Sonnet".into(),
            context_window: 200_000,
            max_output_tokens: 8_192,
            capabilities: ModelCapabilities {
                streaming: true,
                tools: true,
                vision: true,
                json_mode: true,
                reasoning: false,
            },
            input_cost_per_1m_usd: 3.0,
            output_cost_per_1m_usd: 15.0,
        });
        catalog.register(ModelDescriptor {
            id: "gemini-2.5-flash".into(),
            provider_id: "gemini".into(),
            display_name: "Gemini 2.5 Flash".into(),
            context_window: 1_000_000,
            max_output_tokens: 8_192,
            capabilities: ModelCapabilities {
                streaming: true,
                tools: true,
                vision: true,
                json_mode: true,
                reasoning: true,
            },
            input_cost_per_1m_usd: 0.30,
            output_cost_per_1m_usd: 2.50,
        });
        catalog
    }

    pub fn register(&mut self, model: ModelDescriptor) {
        self.models.insert(model.id.clone(), model);
    }

    pub fn get(&self, model_id: &str) -> Option<&ModelDescriptor> {
        self.models.get(model_id)
    }

    pub fn list(&self) -> Vec<ModelDescriptor> {
        let mut items: Vec<_> = self.models.values().cloned().collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items
    }
}

/// Capability-aware model router (Module 28).
pub struct ModelRouter;

impl ModelRouter {
    pub fn ensure_compatible(model: &ModelDescriptor, req: &AiRequest) -> PouchlyResult<()> {
        if req.require_tools && !model.capabilities.tools {
            return Err(PouchlyError::validation(format!(
                "model {} does not support tool calling",
                model.id
            )));
        }
        if req.require_vision && !model.capabilities.vision {
            return Err(PouchlyError::validation(format!(
                "model {} does not support vision inputs",
                model.id
            )));
        }
        if req.stream && !model.capabilities.streaming {
            return Err(PouchlyError::validation(format!(
                "model {} does not support streaming",
                model.id
            )));
        }
        Ok(())
    }
}

/// Prompt & context window builder (Modules 39, 40).
pub struct ContextEngine;

impl ContextEngine {
    /// Trims oldest conversation turns to stay within an approximate character budget (~4 chars/token).
    pub fn build_messages(
        history: &[Message],
        max_context_tokens: u32,
        reserve_output_tokens: u32,
    ) -> Vec<AiMessage> {
        let budget_tokens = max_context_tokens.saturating_sub(reserve_output_tokens).max(256);
        let budget_chars = (budget_tokens as usize) * 4;
        let mut selected = Vec::new();
        let mut used_chars = 0usize;

        for msg in history.iter().rev() {
            let cost = msg.content.len() + 16;
            if used_chars + cost > budget_chars && !selected.is_empty() {
                break;
            }
            used_chars += cost;
            selected.push(AiMessage {
                role: msg.role,
                content: msg.content.clone(),
            });
        }
        selected.reverse();
        selected
    }
}

/// Registry + Gateway orchestrating routing, retries, and usage accounting (Modules 25, 26, 36, 37, 38).
pub struct AiGateway {
    providers: HashMap<String, Arc<dyn AiProviderAdapter>>,
    pub catalog: ModelCatalog,
    pub max_retries: u32,
    pub base_backoff_ms: u64,
}

impl AiGateway {
    pub fn new(catalog: ModelCatalog, max_retries: u32, base_backoff_ms: u64) -> Self {
        Self {
            providers: HashMap::new(),
            catalog,
            max_retries,
            base_backoff_ms,
        }
    }

    pub fn register_provider(&mut self, adapter: Arc<dyn AiProviderAdapter>) {
        self.providers.insert(adapter.id().to_string(), adapter);
    }

    pub fn list_provider_ids(&self) -> Vec<String> {
        let mut ids: Vec<_> = self.providers.keys().cloned().collect();
        ids.sort();
        ids
    }

    pub async fn complete_with_retry(
        &self,
        req: &AiRequest,
    ) -> PouchlyResult<(AiResponse, f64)> {
        let provider = self
            .providers
            .get(&req.provider_id)
            .ok_or_else(|| PouchlyError::new(ErrorCode::ProviderUnavailable, format!("provider not registered: {}", req.provider_id)))?;

        if let Some(model) = self.catalog.get(&req.model_id) {
            ModelRouter::ensure_compatible(model, req)?;
        }

        let mut last_err = None;
        for attempt in 0..=self.max_retries {
            match provider.complete(req).await {
                Ok(resp) => {
                    let cost = self
                        .catalog
                        .get(&req.model_id)
                        .map(|m| m.estimate_cost_usd(resp.input_tokens, resp.output_tokens))
                        .unwrap_or(0.0);
                    return Ok((resp, cost));
                }
                Err(err) if err.is_retryable() && attempt < self.max_retries => {
                    let delay = err
                        .retry_after_ms
                        .unwrap_or_else(|| exponential_backoff_ms(self.base_backoff_ms, attempt, 5_000));
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                    last_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_err.unwrap_or_else(|| PouchlyError::provider("request failed after retries")))
    }

    pub fn build_usage_record(
        workspace_id: &str,
        user_id: &str,
        conversation_id: &str,
        resp: &AiResponse,
        cost_usd: f64,
    ) -> UsageRecord {
        UsageRecord {
            id: new_id("usg"),
            workspace_id: workspace_id.to_string(),
            user_id: user_id.to_string(),
            conversation_id: conversation_id.to_string(),
            provider_id: resp.provider_id.clone(),
            model_id: resp.model_id.clone(),
            input_tokens: resp.input_tokens,
            output_tokens: resp.output_tokens,
            cost_usd,
            created_at: Utc::now(),
        }
    }
}

/// Reusable OpenAI-compatible HTTP provider covering OpenAI, OpenRouter, and Custom endpoints (Modules 29, 32, 33).
pub struct OpenAiCompatibleAdapter {
    id: String,
    kind: ProviderKind,
    display_name: String,
    base_url: String,
    api_key: SecretString,
    client: reqwest::Client,
}

impl OpenAiCompatibleAdapter {
    pub fn new(
        id: impl Into<String>,
        kind: ProviderKind,
        display_name: impl Into<String>,
        base_url: &str,
        api_key: SecretString,
        policy: &NetworkPolicy,
    ) -> PouchlyResult<Self> {
        let validated = validate_request_target(base_url, policy)?;
        let client = build_http_client(policy)?;
        Ok(Self {
            id: id.into(),
            kind,
            display_name: display_name.into(),
            base_url: validated.trim_end_matches('/').to_string(),
            api_key,
            client,
        })
    }
}

#[async_trait]
impl AiProviderAdapter for OpenAiCompatibleAdapter {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> ProviderKind { self.kind }
    fn display_name(&self) -> &str { &self.display_name }

    async fn stream(&self, req: &AiRequest, tx: mpsc::Sender<StreamChunk>) -> PouchlyResult<()> {
        let mut messages = Vec::new();
        if let Some(sys) = &req.system_prompt {
            messages.push(serde_json::json!({ "role": "system", "content": sys }));
        }
        for m in &req.messages {
            messages.push(serde_json::json!({ "role": m.role, "content": m.content }));
        }
        let body = serde_json::json!({
            "model": req.model_id,
            "messages": messages,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens,
            "stream": true,
        });
        let url = format!("{}/chat/completions", self.base_url);
        let resp = self.client.post(&url).bearer_auth(self.api_key.expose()).json(&body).send().await
            .map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
        if !resp.status().is_success() {
            return Err(PouchlyError::provider(format!("openai stream HTTP {}", resp.status())));
        }
        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(idx) = buf.find('\n') {
                let line = buf.drain(..=idx).collect::<String>();
                if let Some(data) = streaming::parse_sse_data_line(&line) {
                    if data == "[DONE]" {
                        let _ = tx.send(StreamChunk::Completed { finish_reason: "stop".into(), input_tokens: 0, output_tokens: 0 }).await;
                        return Ok(());
                    }
                    if let Some(delta) = streaming::extract_openai_delta(data) {
                        let _ = tx.send(StreamChunk::Delta(delta)).await;
                    }
                }
            }
        }
        let _ = tx.send(StreamChunk::Completed { finish_reason: "stop".into(), input_tokens: 0, output_tokens: 0 }).await;
        Ok(())
    }

    async fn complete(&self, req: &AiRequest) -> PouchlyResult<AiResponse> {
        let mut messages = Vec::new();
        if let Some(sys) = &req.system_prompt {
            messages.push(serde_json::json!({ "role": "system", "content": sys }));
        }
        for m in &req.messages {
            messages.push(serde_json::json!({ "role": m.role, "content": m.content }));
        }
        let body = serde_json::json!({
            "model": req.model_id,
            "messages": messages,
            "temperature": req.temperature,
            "max_tokens": req.max_tokens,
            "stream": false,
        });
        let url = format!("{}/chat/completions", self.base_url);
        let resp = self
            .client
            .post(&url)
            .bearer_auth(self.api_key.expose())
            .json(&body)
            .send()
            .await
            .map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;

        let status = resp.status();
        if status.as_u16() == 429 {
            return Err(PouchlyError::rate_limited(1_000));
        }
        if status.is_server_error() {
            return Err(PouchlyError::new(
                ErrorCode::ProviderUnavailable,
                format!("provider returned HTTP {status}"),
            ));
        }
        if !status.is_success() {
            return Err(PouchlyError::provider(format!("provider returned HTTP {status}")));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| PouchlyError::provider(format!("invalid provider json: {e}")))?;

        let content = json["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let finish_reason = json["choices"][0]["finish_reason"]
            .as_str()
            .unwrap_or("stop")
            .to_string();
        let input_tokens = json["usage"]["prompt_tokens"].as_u64().unwrap_or(0);
        let output_tokens = json["usage"]["completion_tokens"].as_u64().unwrap_or(0);

        Ok(AiResponse {
            provider_id: self.id.clone(),
            model_id: req.model_id.clone(),
            content,
            finish_reason,
            input_tokens,
            output_tokens,
        })
    }
}

/// Anthropic Messages API adapter (Module 30).
pub struct AnthropicAdapter {
    api_key: SecretString,
    client: reqwest::Client,
}

impl AnthropicAdapter {
    pub fn new(api_key: SecretString, policy: &NetworkPolicy) -> PouchlyResult<Self> {
        Ok(Self {
            api_key,
            client: build_http_client(policy)?,
        })
    }
}

#[async_trait]
impl AiProviderAdapter for AnthropicAdapter {
    fn id(&self) -> &str { "anthropic" }
    fn kind(&self) -> ProviderKind { ProviderKind::Anthropic }
    fn display_name(&self) -> &str { "Anthropic" }

    async fn stream(&self, req: &AiRequest, tx: mpsc::Sender<StreamChunk>) -> PouchlyResult<()> {
        let messages: Vec<_> = req.messages.iter().filter(|m| m.role != MessageRole::System)
            .map(|m| serde_json::json!({ "role": if m.role == MessageRole::Assistant { "assistant" } else { "user" }, "content": m.content }))
            .collect();
        let body = serde_json::json!({
            "model": req.model_id,
            "max_tokens": req.max_tokens.unwrap_or(4096),
            "system": req.system_prompt,
            "messages": messages,
            "stream": true,
        });
        let resp = self.client.post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", self.api_key.expose())
            .header("anthropic-version", "2023-06-01")
            .json(&body).send().await
            .map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
        if !resp.status().is_success() {
            return Err(PouchlyError::provider(format!("anthropic stream HTTP {}", resp.status())));
        }
        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(idx) = buf.find('\n') {
                let line = buf.drain(..=idx).collect::<String>();
                if let Some(data) = streaming::parse_sse_data_line(&line) {
                    if let Some(delta) = streaming::extract_anthropic_delta(data) {
                        let _ = tx.send(StreamChunk::Delta(delta)).await;
                    }
                }
            }
        }
        let _ = tx.send(StreamChunk::Completed { finish_reason: "end_turn".into(), input_tokens: 0, output_tokens: 0 }).await;
        Ok(())
    }

    async fn complete(&self, req: &AiRequest) -> PouchlyResult<AiResponse> {
        let messages: Vec<_> = req
            .messages
            .iter()
            .filter(|m| m.role != MessageRole::System)
            .map(|m| {
                let role = if m.role == MessageRole::Assistant { "assistant" } else { "user" };
                serde_json::json!({ "role": role, "content": m.content })
            })
            .collect();
        let body = serde_json::json!({
            "model": req.model_id,
            "max_tokens": req.max_tokens.unwrap_or(4096),
            "system": req.system_prompt,
            "messages": messages,
        });
        let resp = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", self.api_key.expose())
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
        if !resp.status().is_success() {
            return Err(PouchlyError::provider(format!("anthropic HTTP {}", resp.status())));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| PouchlyError::provider(format!("invalid anthropic json: {e}")))?;
        let content = json["content"][0]["text"].as_str().unwrap_or_default().to_string();
        Ok(AiResponse {
            provider_id: "anthropic".into(),
            model_id: req.model_id.clone(),
            content,
            finish_reason: json["stop_reason"].as_str().unwrap_or("end_turn").to_string(),
            input_tokens: json["usage"]["input_tokens"].as_u64().unwrap_or(0),
            output_tokens: json["usage"]["output_tokens"].as_u64().unwrap_or(0),
        })
    }
}

/// Google Gemini GenerateContent API adapter (Module 31).
pub struct GeminiAdapter {
    api_key: SecretString,
    client: reqwest::Client,
}

impl GeminiAdapter {
    pub fn new(api_key: SecretString, policy: &NetworkPolicy) -> PouchlyResult<Self> {
        Ok(Self {
            api_key,
            client: build_http_client(policy)?,
        })
    }
}

#[async_trait]
impl AiProviderAdapter for GeminiAdapter {
    fn id(&self) -> &str { "gemini" }
    fn kind(&self) -> ProviderKind { ProviderKind::Gemini }
    fn display_name(&self) -> &str { "Google Gemini" }

    async fn stream(&self, req: &AiRequest, tx: mpsc::Sender<StreamChunk>) -> PouchlyResult<()> {
        let contents: Vec<_> = req.messages.iter()
            .map(|m| serde_json::json!({ "role": if m.role == MessageRole::Assistant { "model" } else { "user" }, "parts": [{ "text": m.content }] }))
            .collect();
        let mut body = serde_json::json!({ "contents": contents });
        if let Some(sys) = &req.system_prompt {
            body["system_instruction"] = serde_json::json!({ "parts": [{ "text": sys }] });
        }
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse", req.model_id);
        let resp = self.client.post(&url).header("x-goog-api-key", self.api_key.expose()).json(&body).send().await
            .map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
        if !resp.status().is_success() {
            return Err(PouchlyError::provider(format!("gemini stream HTTP {}", resp.status())));
        }
        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(idx) = buf.find('\n') {
                let line = buf.drain(..=idx).collect::<String>();
                if let Some(data) = streaming::parse_sse_data_line(&line) {
                    if let Some(delta) = streaming::extract_gemini_delta(data) {
                        let _ = tx.send(StreamChunk::Delta(delta)).await;
                    }
                }
            }
        }
        let _ = tx.send(StreamChunk::Completed { finish_reason: "STOP".into(), input_tokens: 0, output_tokens: 0 }).await;
        Ok(())
    }

    async fn complete(&self, req: &AiRequest) -> PouchlyResult<AiResponse> {
        let contents: Vec<_> = req
            .messages
            .iter()
            .map(|m| {
                let role = if m.role == MessageRole::Assistant { "model" } else { "user" };
                serde_json::json!({ "role": role, "parts": [{ "text": m.content }] })
            })
            .collect();
        let mut body = serde_json::json!({ "contents": contents });
        if let Some(sys) = &req.system_prompt {
            body["system_instruction"] = serde_json::json!({ "parts": [{ "text": sys }] });
        }
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            req.model_id
        );
        let resp = self
            .client
            .post(&url)
            .header("x-goog-api-key", self.api_key.expose())
            .json(&body)
            .send()
            .await
            .map_err(|e| PouchlyError::new(ErrorCode::NetworkError, e.to_string()))?;
        if !resp.status().is_success() {
            return Err(PouchlyError::provider(format!("gemini HTTP {}", resp.status())));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| PouchlyError::provider(format!("invalid gemini json: {e}")))?;
        let content = json["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        Ok(AiResponse {
            provider_id: "gemini".into(),
            model_id: req.model_id.clone(),
            content,
            finish_reason: json["candidates"][0]["finishReason"]
                .as_str()
                .unwrap_or("STOP")
                .to_string(),
            input_tokens: json["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            output_tokens: json["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(0),
        })
    }
}


/// Convenience constructor for OpenRouter (Module 32).
pub fn openrouter_adapter(api_key: SecretString, policy: &NetworkPolicy) -> PouchlyResult<OpenAiCompatibleAdapter> {
    OpenAiCompatibleAdapter::new(
        "openrouter",
        ProviderKind::OpenRouter,
        "OpenRouter",
        "https://openrouter.ai/api/v1",
        api_key,
        policy,
    )
}

/// Convenience constructor for OpenAI (Module 29).
pub fn openai_adapter(api_key: SecretString, policy: &NetworkPolicy) -> PouchlyResult<OpenAiCompatibleAdapter> {
    OpenAiCompatibleAdapter::new(
        "openai",
        ProviderKind::OpenAi,
        "OpenAI",
        "https://api.openai.com/v1",
        api_key,
        policy,
    )
}

/// Convenience constructor for Custom OpenAI-compatible endpoints (Module 33).
pub fn custom_adapter(
    id: impl Into<String>,
    display_name: impl Into<String>,
    base_url: &str,
    api_key: SecretString,
    policy: &NetworkPolicy,
) -> PouchlyResult<OpenAiCompatibleAdapter> {
    OpenAiCompatibleAdapter::new(id, ProviderKind::Custom, display_name, base_url, api_key, policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockProvider {
        attempts: std::sync::Mutex<u32>,
    }

    #[async_trait]
    impl AiProviderAdapter for MockProvider {
        fn id(&self) -> &str { "mock" }
        fn kind(&self) -> ProviderKind { ProviderKind::Custom }
        fn display_name(&self) -> &str { "Mock" }
        async fn complete(&self, req: &AiRequest) -> PouchlyResult<AiResponse> {
            let mut n = self.attempts.lock().unwrap();
            *n += 1;
            if *n == 1 {
                return Err(PouchlyError::rate_limited(1));
            }
            Ok(AiResponse {
                provider_id: "mock".into(),
                model_id: req.model_id.clone(),
                content: "ok".into(),
                finish_reason: "stop".into(),
                input_tokens: 10,
                output_tokens: 5,
            })
        }
    }

    #[tokio::test]
    async fn gateway_retries_transient_error_and_succeeds() {
        let mut gw = AiGateway::new(ModelCatalog::with_defaults(), 2, 1);
        gw.register_provider(Arc::new(MockProvider {
            attempts: std::sync::Mutex::new(0),
        }));
        let req = AiRequest {
            provider_id: "mock".into(),
            model_id: "gpt-4o-mini".into(),
            system_prompt: None,
            messages: vec![AiMessage { role: MessageRole::User, content: "hi".into() }],
            max_tokens: None,
            temperature: None,
            require_tools: false,
            require_vision: false,
            stream: false,
        };
        let (resp, _cost) = gw.complete_with_retry(&req).await.unwrap();
        assert_eq!(resp.content, "ok");
    }
}
