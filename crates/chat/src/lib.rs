use chrono::Utc;
use pouchly_ai::{AiGateway, AiRequest, ContextEngine};
use pouchly_application::{ConversationRepository, UsageRepository};
use pouchly_domain::{new_id, Message, MessageBranch, MessageRole};
use pouchly_error::{PouchlyError, PouchlyResult};
use pouchly_event_bus::{DomainEventEnvelope, EventBus};
use std::sync::Arc;

pub struct ChatEngine {
    conversations: Arc<dyn ConversationRepository>,
    usage: Arc<dyn UsageRepository>,
    gateway: Arc<AiGateway>,
    events: EventBus,
}

impl ChatEngine {
    pub fn new(
        conversations: Arc<dyn ConversationRepository>,
        usage: Arc<dyn UsageRepository>,
        gateway: Arc<AiGateway>,
        events: EventBus,
    ) -> Self {
        Self { conversations, usage, gateway, events }
    }

    /// Creates a new branch from a message ID (Module 45).
    pub async fn create_branch(
        &self,
        conversation_id: &str,
        root_message_id: Option<String>,
        name: impl Into<String>,
    ) -> PouchlyResult<MessageBranch> {
        let mut conv = self
            .conversations
            .find_conversation(conversation_id)
            .await?
            .ok_or_else(|| PouchlyError::not_found("conversation", conversation_id))?;
        let branch = MessageBranch {
            id: new_id("br"),
            conversation_id: conv.id.clone(),
            root_message_id,
            name: name.into(),
            created_at: Utc::now(),
        };
        self.conversations.save_branch(&branch).await?;
        conv.active_branch_id = Some(branch.id.clone());
        conv.version += 1;
        conv.updated_at = Utc::now();
        self.conversations.save_conversation(&conv).await?;
        Ok(branch)
    }

    /// Runs AI generation for a conversation, stores assistant message, records usage, and emits chat event (Modules 46, 48).
    pub async fn generate_reply(
        &self,
        user_id: &str,
        conversation_id: &str,
        branch_id: &str,
    ) -> PouchlyResult<Message> {
        let conv = self
            .conversations
            .find_conversation(conversation_id)
            .await?
            .ok_or_else(|| PouchlyError::not_found("conversation", conversation_id))?;
        let history = self
            .conversations
            .list_messages(conversation_id, Some(branch_id))
            .await?;
        let max_ctx = self
            .gateway
            .catalog
            .get(&conv.model_id)
            .map(|m| m.context_window)
            .unwrap_or(16_384);
        let ai_messages = ContextEngine::build_messages(&history, max_ctx, 2_048);

        let req = AiRequest {
            provider_id: conv.provider_id.clone(),
            model_id: conv.model_id.clone(),
            system_prompt: conv.system_prompt.clone(),
            messages: ai_messages,
            max_tokens: Some(2_048),
            temperature: Some(0.4),
            require_tools: false,
            require_vision: false,
            stream: false,
        };
        let (resp, cost) = self.gateway.complete_with_retry(&req).await?;

        let parent_id = history.last().map(|m| m.id.clone());
        let mut assistant = Message::new(
            &conv.id,
            parent_id,
            branch_id,
            MessageRole::Assistant,
            resp.content.clone(),
        )?;
        assistant.provider_id = Some(resp.provider_id.clone());
        assistant.model_id = Some(resp.model_id.clone());
        assistant.input_tokens = resp.input_tokens;
        assistant.output_tokens = resp.output_tokens;
        self.conversations.save_message(&assistant).await?;

        let usage = AiGateway::build_usage_record(&conv.workspace_id, user_id, &conv.id, &resp, cost);
        self.usage.record(&usage).await?;

        self.events.publish(DomainEventEnvelope::new(
            "chat.message.generated",
            &conv.workspace_id,
            serde_json::json!({
                "conversation_id": conv.id,
                "message_id": assistant.id,
                "branch_id": branch_id,
                "model_id": resp.model_id,
            }),
        ));
        Ok(assistant)
    }

    /// Regenerates an alternative reply on a new branch (Module 47).
    pub async fn regenerate_on_branch(
        &self,
        user_id: &str,
        conversation_id: &str,
        root_message_id: Option<String>,
        branch_name: &str,
    ) -> PouchlyResult<(MessageBranch, Message)> {
        let branch = self
            .create_branch(conversation_id, root_message_id, branch_name)
            .await?;
        let reply = self.generate_reply(user_id, conversation_id, &branch.id).await?;
        Ok((branch, reply))
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use pouchly_ai::{AiProviderAdapter, AiResponse, ModelCatalog};
    use pouchly_domain::{Conversation, ProviderKind};
    use pouchly_test_support::InMemoryStore;

    struct StubAdapter;
    #[async_trait]
    impl AiProviderAdapter for StubAdapter {
        fn id(&self) -> &str { "openai" }
        fn kind(&self) -> ProviderKind { ProviderKind::OpenAi }
        fn display_name(&self) -> &str { "Stub" }
        async fn complete(&self, req: &AiRequest) -> PouchlyResult<AiResponse> {
            Ok(AiResponse {
                provider_id: "openai".into(),
                model_id: req.model_id.clone(),
                content: "Generated reply".into(),
                finish_reason: "stop".into(),
                input_tokens: 12,
                output_tokens: 6,
            })
        }
    }

    #[tokio::test]
    async fn generates_reply_branches_and_records_usage() {
        let store = Arc::new(InMemoryStore::default());
        let conv = Conversation::new("ws_1", None, "Chat", "openai", "gpt-4o-mini", None).unwrap();
        store.save_conversation(&conv).await.unwrap();
        let user_msg = Message::new(&conv.id, None, "main", MessageRole::User, "Hello").unwrap();
        store.save_message(&user_msg).await.unwrap();

        let mut gw = AiGateway::new(ModelCatalog::with_defaults(), 1, 1);
        gw.register_provider(Arc::new(StubAdapter));
        let bus = EventBus::new(16);
        let mut rx = bus.subscribe();

        let engine = ChatEngine::new(store.clone(), store.clone(), Arc::new(gw), bus);
        let reply = engine.generate_reply("usr_1", &conv.id, "main").await.unwrap();
        assert_eq!(reply.content, "Generated reply");
        assert_eq!(store.usages.lock().unwrap().len(), 1);
        assert_eq!(rx.recv().await.unwrap().event_type, "chat.message.generated");

        let (branch, regen) = engine.regenerate_on_branch("usr_1", &conv.id, Some(user_msg.id), "alt-1").await.unwrap();
        assert_eq!(branch.name, "alt-1");
        assert_eq!(regen.branch_id, branch.id);
    }
}
