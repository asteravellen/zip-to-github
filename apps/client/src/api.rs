//! Blocking HTTP API client for the Slint Desktop & Android UI thread (Modules 01, 03).
use pouchly_contracts::{ConversationDto, CreateConversationRequest, MessageDto, SendMessageRequest};
use pouchly_error::{PouchlyError, PouchlyResult};
use std::time::Duration;

#[derive(Clone)]
pub struct ClientApi {
    base_url: String,
    http: reqwest::blocking::Client,
}

impl ClientApi {
    pub fn new(base_url: impl Into<String>) -> PouchlyResult<Self> {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| PouchlyError::internal(format!("client http init failed: {e}")))?;
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            http,
        })
    }

    pub fn create_conversation(&self, req: &CreateConversationRequest) -> PouchlyResult<ConversationDto> {
        let res = self.http.post(format!("{}/conversations", self.base_url)).json(req).send()
            .map_err(|e| PouchlyError::internal(format!("create_conversation failed: {e}")))?;
        if !res.status().is_success() {
            return Err(PouchlyError::internal(format!("API HTTP {}", res.status())));
        }
        res.json::<ConversationDto>()
            .map_err(|e| PouchlyError::internal(format!("invalid conversation json: {e}")))
    }

    pub fn send_message(&self, conversation_id: &str, req: &SendMessageRequest) -> PouchlyResult<MessageDto> {
        let res = self.http
            .post(format!("{}/conversations/{conversation_id}/messages", self.base_url))
            .json(req)
            .send()
            .map_err(|e| PouchlyError::internal(format!("send_message failed: {e}")))?;
        if !res.status().is_success() {
            return Err(PouchlyError::internal(format!("API HTTP {}", res.status())));
        }
        res.json::<MessageDto>()
            .map_err(|e| PouchlyError::internal(format!("invalid message json: {e}")))
    }
}
