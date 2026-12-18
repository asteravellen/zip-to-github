use axum::{
    extract::{
        ws::{Message as WsMessage, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use pouchly_ai::{
    custom_adapter, openai_adapter, openrouter_adapter, AiGateway, AnthropicAdapter, GeminiAdapter,
    ModelCatalog,
};
use pouchly_application::{
    AttachmentRepository, ConversationRepository, McpRepository, ObjectStoragePort, PolicyEngine,
    SessionRepository, SyncRepository, UsageRepository, UserRepository, WorkspaceRepository,
};
use pouchly_chat::ChatEngine;
use pouchly_config::{AppConfig, DatabaseBackend, Environment};
use pouchly_contracts::{
    AuthTokenResponse, ConversationDto, CreateConversationRequest, ErrorEnvelope, HealthResponse,
    LoginRequest, MessageDto, ModelDto, ProviderDto, RefreshTokenRequest, RegisterRequest,
    SendMessageRequest, SyncChangeDto, SyncPullResponse, SyncPushRequest,
    ToolApprovalDecisionRequest, API_VERSION,
};
use pouchly_domain::{new_id, Conversation, Message, MessageRole, SyncChange, SyncOperation};
use pouchly_error::{ErrorCode, PouchlyError};
use pouchly_event_bus::EventBus;
use pouchly_files::{FileService, FileValidationPolicy};
use pouchly_identity::{AccessTokenClaims, AuthService, TokenService};
use pouchly_mcp::McpRegistry;
use pouchly_network::NetworkPolicy;
use pouchly_observability::{aggregate_health, init_tracing, MetricsRegistry};
use pouchly_security::{RateLimiter, SecretString};
use pouchly_storage::{
    connect_postgres, connect_sqlite, postgres_repo::PostgresStore, run_postgres_migrations,
    run_sqlite_migrations, sqlite_repo::SqliteStore, LocalObjectStorage,
};
use pouchly_sync::SyncService;
use pouchly_tool_executor::{ExecutionSandbox, ToolExecutionService};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppRepos {
    pub users: Arc<dyn UserRepository>,
    pub sessions: Arc<dyn SessionRepository>,
    pub workspaces: Arc<dyn WorkspaceRepository>,
    pub conversations: Arc<dyn ConversationRepository>,
    pub attachments: Arc<dyn AttachmentRepository>,
    pub mcp: Arc<dyn McpRepository>,
    pub usage: Arc<dyn UsageRepository>,
    pub sync: Arc<dyn SyncRepository>,
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub repos: AppRepos,
    pub gateway: Arc<AiGateway>,
    pub chat: Arc<ChatEngine>,
    pub mcp_registry: Arc<RwLock<McpRegistry>>,
    pub tool_executor: Arc<ToolExecutionService>,
    pub files: Arc<FileService>,
    pub sync_service: Arc<SyncService>,
    pub events: EventBus,
    pub metrics: Arc<MetricsRegistry>,
    pub auth: Arc<AuthService>,
    pub tokens: Arc<TokenService>,
    pub rate_limiter: Arc<RateLimiter>,
}

pub struct ApiError(pub PouchlyError);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.0.http_status())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let body = ErrorEnvelope::from_error(&self.0, None);
        (status, Json(body)).into_response()
    }
}

impl From<PouchlyError> for ApiError {
    fn from(value: PouchlyError) -> Self {
        Self(value)
    }
}

fn check_rate_limit(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let key = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("local");
    if !state.rate_limiter.allow(key) {
        return Err(ApiError(PouchlyError::rate_limited(
            state.rate_limiter.retry_after().as_millis() as u64,
        )));
    }
    Ok(())
}


fn require_auth(state: &AppState, headers: &HeaderMap) -> Result<AccessTokenClaims, ApiError> {
    let raw = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or_else(|| ApiError(PouchlyError::unauthorized("missing Bearer access token")))?;
    state.tokens.verify_access_token(raw).map_err(ApiError)
}

async fn health_handler(State(state): State<AppState>) -> Json<HealthResponse> {
    let mut checks = BTreeMap::new();
    checks.insert("config".to_string(), "ok".to_string());
    checks.insert(
        "database_backend".to_string(),
        format!("{:?}", state.config.database.backend).to_lowercase(),
    );
    checks.insert(
        "providers_registered".to_string(),
        state.gateway.list_provider_ids().len().to_string(),
    );
    let status = aggregate_health(&BTreeMap::from([("config".to_string(), "ok".to_string())]));
    Json(HealthResponse {
        status: status.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        api_version: API_VERSION.to_string(),
        checks,
        timestamp: Utc::now(),
    })
}

async fn metrics_handler(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<pouchly_observability::MetricsSnapshot>, ApiError> {
    require_auth(&state, &headers)?;
    Ok(Json(state.metrics.snapshot()))
}

async fn providers_handler(State(state): State<AppState>) -> Json<Vec<ProviderDto>> {
    let registered = state.gateway.list_provider_ids();
    let has = |id: &str| registered.iter().any(|p| p == id);
    Json(vec![
        ProviderDto { id: "openai".into(), kind: "open_ai".into(), display_name: "OpenAI".into(), base_url: Some("https://api.openai.com/v1".into()), enabled: true, has_credentials: has("openai") },
        ProviderDto { id: "anthropic".into(), kind: "anthropic".into(), display_name: "Anthropic".into(), base_url: Some("https://api.anthropic.com/v1".into()), enabled: true, has_credentials: has("anthropic") },
        ProviderDto { id: "gemini".into(), kind: "gemini".into(), display_name: "Google Gemini".into(), base_url: Some("https://generativelanguage.googleapis.com/v1beta".into()), enabled: true, has_credentials: has("gemini") },
        ProviderDto { id: "openrouter".into(), kind: "open_router".into(), display_name: "OpenRouter".into(), base_url: Some("https://openrouter.ai/api/v1".into()), enabled: true, has_credentials: has("openrouter") },
        ProviderDto { id: "custom".into(), kind: "custom".into(), display_name: "Custom OpenAI-Compatible".into(), base_url: std::env::var("CUSTOM_AI_BASE_URL").ok(), enabled: has("custom"), has_credentials: has("custom") },
    ])
}

async fn models_handler(State(state): State<AppState>) -> Json<Vec<ModelDto>> {
    Json(
        state
            .gateway
            .catalog
            .list()
            .into_iter()
            .map(|m| ModelDto {
                id: m.id,
                provider_id: m.provider_id,
                display_name: m.display_name,
                context_window: m.context_window,
                supports_streaming: m.capabilities.streaming,
                supports_tools: m.capabilities.tools,
                supports_vision: m.capabilities.vision,
                input_cost_per_1m_usd: m.input_cost_per_1m_usd,
                output_cost_per_1m_usd: m.output_cost_per_1m_usd,
            })
            .collect(),
    )
}

async fn register_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthTokenResponse>), ApiError> {
    state.metrics.http_requests_total.fetch_add(1, Ordering::Relaxed);
    check_rate_limit(&state, &headers)?;
    let issued = state
        .auth
        .register(&req.email, &req.display_name, &req.password, &req.device_name, &req.platform)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(AuthTokenResponse {
            user_id: issued.user.id,
            session_id: issued.session.id,
            device_id: issued.device.id,
            access_token: issued.access_token,
            refresh_token: issued.refresh_token,
            expires_in_secs: issued.expires_in_secs,
        }),
    ))
}

async fn login_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Json<AuthTokenResponse>, ApiError> {
    state.metrics.http_requests_total.fetch_add(1, Ordering::Relaxed);
    check_rate_limit(&state, &headers)?;
    let issued = state
        .auth
        .login(&req.email, &req.password, &req.device_name, &req.platform)
        .await?;
    Ok(Json(AuthTokenResponse {
        user_id: issued.user.id,
        session_id: issued.session.id,
        device_id: issued.device.id,
        access_token: issued.access_token,
        refresh_token: issued.refresh_token,
        expires_in_secs: issued.expires_in_secs,
    }))
}

async fn refresh_handler(
    State(state): State<AppState>,
    Json(req): Json<RefreshTokenRequest>,
) -> Result<Json<AuthTokenResponse>, ApiError> {
    let issued = state.auth.refresh(&req.refresh_token).await?;
    Ok(Json(AuthTokenResponse {
        user_id: issued.user.id,
        session_id: issued.session.id,
        device_id: issued.device.id,
        access_token: issued.access_token,
        refresh_token: issued.refresh_token,
        expires_in_secs: issued.expires_in_secs,
    }))
}

async fn create_conversation_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateConversationRequest>,
) -> Result<(StatusCode, Json<ConversationDto>), ApiError> {
    let claims = require_auth(&state, &headers)?;
    let role = state.repos.workspaces.get_member_role(&req.workspace_id, &claims.sub).await?;
    PolicyEngine.evaluate_workspace_access(role, true)?;
    let conv = Conversation::new(
        req.workspace_id,
        req.project_id,
        req.title,
        req.provider_id,
        req.model_id,
        req.system_prompt,
    )?;
    state.repos.conversations.save_conversation(&conv).await?;
    Ok((
        StatusCode::CREATED,
        Json(ConversationDto {
            id: conv.id,
            workspace_id: conv.workspace_id,
            project_id: conv.project_id,
            title: conv.title,
            provider_id: conv.provider_id,
            model_id: conv.model_id,
            active_branch_id: conv.active_branch_id,
            archived: conv.archived,
            created_at: conv.created_at,
            updated_at: conv.updated_at,
        }),
    ))
}

async fn list_conversations_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(workspace_id): Path<String>,
) -> Result<Json<Vec<ConversationDto>>, ApiError> {
    let claims = require_auth(&state, &headers)?;
    let role = state.repos.workspaces.get_member_role(&workspace_id, &claims.sub).await?;
    PolicyEngine.evaluate_workspace_access(role, false)?;
    let items = state
        .repos
        .conversations
        .list_conversations(&workspace_id, false)
        .await?
        .into_iter()
        .map(|conv| ConversationDto {
            id: conv.id,
            workspace_id: conv.workspace_id,
            project_id: conv.project_id,
            title: conv.title,
            provider_id: conv.provider_id,
            model_id: conv.model_id,
            active_branch_id: conv.active_branch_id,
            archived: conv.archived,
            created_at: conv.created_at,
            updated_at: conv.updated_at,
        })
        .collect();
    Ok(Json(items))
}

async fn send_message_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<String>,
    Json(req): Json<SendMessageRequest>,
) -> Result<(StatusCode, Json<MessageDto>), ApiError> {
    let _claims = require_auth(&state, &headers)?;
    let role = match req.role.as_str() {
        "system" => MessageRole::System,
        "assistant" => MessageRole::Assistant,
        "tool" => MessageRole::Tool,
        "user" => MessageRole::User,
        other => return Err(ApiError(PouchlyError::new(ErrorCode::ValidationFailed, format!("invalid role: {other}")))),
    };
    let mut msg = Message::new(&conversation_id, req.parent_message_id, "main", role, req.content)?;
    msg.attachment_ids = req.attachment_ids;
    state.repos.conversations.save_message(&msg).await?;
    Ok((
        StatusCode::CREATED,
        Json(MessageDto {
            id: msg.id,
            conversation_id: msg.conversation_id,
            parent_message_id: msg.parent_message_id,
            role: req.role,
            content: msg.content,
            model_id: msg.model_id,
            provider_id: msg.provider_id,
            input_tokens: msg.input_tokens,
            output_tokens: msg.output_tokens,
            created_at: msg.created_at,
        }),
    ))
}

async fn list_messages_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<String>,
) -> Result<Json<Vec<MessageDto>>, ApiError> {
    let _claims = require_auth(&state, &headers)?;
    let items = state
        .repos
        .conversations
        .list_messages(&conversation_id, None)
        .await?
        .into_iter()
        .map(|m| MessageDto {
            id: m.id,
            conversation_id: m.conversation_id,
            parent_message_id: m.parent_message_id,
            role: format!("{:?}", m.role).to_lowercase(),
            content: m.content,
            model_id: m.model_id,
            provider_id: m.provider_id,
            input_tokens: m.input_tokens,
            output_tokens: m.output_tokens,
            created_at: m.created_at,
        })
        .collect();
    Ok(Json(items))
}

#[derive(Deserialize)]
struct GenerateRequest {
    branch_id: Option<String>,
}

async fn generate_reply_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<String>,
    Json(req): Json<GenerateRequest>,
) -> Result<Json<MessageDto>, ApiError> {
    let claims = require_auth(&state, &headers)?;
    state.metrics.ai_requests_total.fetch_add(1, Ordering::Relaxed);
    let branch = req.branch_id.as_deref().unwrap_or("main");
    let msg = state
        .chat
        .generate_reply(&claims.sub, &conversation_id, branch)
        .await
        .map_err(|e| {
            state.metrics.ai_errors_total.fetch_add(1, Ordering::Relaxed);
            ApiError(e)
        })?;
    Ok(Json(MessageDto {
        id: msg.id,
        conversation_id: msg.conversation_id,
        parent_message_id: msg.parent_message_id,
        role: "assistant".into(),
        content: msg.content,
        model_id: msg.model_id,
        provider_id: msg.provider_id,
        input_tokens: msg.input_tokens,
        output_tokens: msg.output_tokens,
        created_at: msg.created_at,
    }))
}

async fn decide_tool_approval_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(approval_id): Path<String>,
    Json(req): Json<ToolApprovalDecisionRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let claims = require_auth(&state, &headers)?;
    let existing = state
        .repos
        .mcp
        .find_approval(&approval_id)
        .await?
        .ok_or_else(|| ApiError(PouchlyError::not_found("tool_approval", &approval_id)))?;
    let role = state
        .repos
        .workspaces
        .get_member_role(&existing.workspace_id, &claims.sub)
        .await?
        .ok_or_else(|| ApiError(PouchlyError::forbidden("not a member of this workspace")))?;
    let decided = state
        .tool_executor
        .decide_approval(&approval_id, &claims.sub, role, req.approved, req.reason)
        .await?;
    Ok(Json(serde_json::json!({
        "id": decided.id,
        "status": format!("{:?}", decided.status).to_lowercase(),
    })))
}

#[derive(Deserialize)]
struct UploadFileRequest {
    workspace_id: String,
    filename: String,
    mime_type: String,
    content_utf8: String,
}

#[derive(Serialize)]
struct FileResponse {
    id: String,
    filename: String,
    size_bytes: u64,
    sha256: String,
}

async fn upload_file_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UploadFileRequest>,
) -> Result<(StatusCode, Json<FileResponse>), ApiError> {
    let claims = require_auth(&state, &headers)?;
    let role = state.repos.workspaces.get_member_role(&req.workspace_id, &claims.sub).await?;
    PolicyEngine.evaluate_workspace_access(role, true)?;
    let att = state
        .files
        .upload(&req.workspace_id, &req.filename, &req.mime_type, req.content_utf8.as_bytes())
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(FileResponse {
            id: att.id,
            filename: att.filename,
            size_bytes: att.size_bytes,
            sha256: att.sha256,
        }),
    ))
}

#[derive(Deserialize)]
struct SyncPullQuery {
    workspace_id: String,
    cursor: Option<u64>,
    limit: Option<usize>,
}

async fn sync_push_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SyncPushRequest>,
) -> Result<Json<SyncPullResponse>, ApiError> {
    let _claims = require_auth(&state, &headers)?;
    let domain_changes: Vec<SyncChange> = req
        .changes
        .into_iter()
        .map(|chg| SyncChange {
            id: if chg.id.is_empty() { new_id("chg") } else { chg.id },
            workspace_id: chg.payload["workspace_id"].as_str().unwrap_or("ws_demo").to_string(),
            device_id: req.device_id.clone(),
            entity_type: chg.entity_type,
            entity_id: chg.entity_id,
            operation: if chg.operation == "delete" { SyncOperation::Delete } else { SyncOperation::Upsert },
            version: chg.version,
            payload: chg.payload,
            updated_at: chg.updated_at,
        })
        .collect();
    let applied = domain_changes.len();
    let cursor = state.sync_service.push(domain_changes).await?;
    Ok(Json(SyncPullResponse {
        cursor,
        applied,
        conflicts: Vec::new(),
        changes: Vec::new(),
    }))
}

async fn sync_pull_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SyncPullQuery>,
) -> Result<Json<SyncPullResponse>, ApiError> {
    let claims = require_auth(&state, &headers)?;
    let role = state.repos.workspaces.get_member_role(&q.workspace_id, &claims.sub).await?;
    PolicyEngine.evaluate_workspace_access(role, false)?;
    let (cursor, changes) = state
        .sync_service
        .pull(&q.workspace_id, q.cursor.unwrap_or(0), q.limit.unwrap_or(100))
        .await?;
    let dto_changes = changes
        .into_iter()
        .map(|c| SyncChangeDto {
            id: c.id,
            entity_type: c.entity_type,
            entity_id: c.entity_id,
            operation: if c.operation == SyncOperation::Delete { "delete".into() } else { "upsert".into() },
            version: c.version,
            payload: c.payload,
            updated_at: c.updated_at,
        })
        .collect();
    Ok(Json(SyncPullResponse {
        cursor,
        applied: 0,
        conflicts: Vec::new(),
        changes: dto_changes,
    }))
}

/// Real-time WebSocket stream pushing live EventBus events to clients (Module 87).
async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws_client(socket, state.events))
}

async fn handle_ws_client(mut socket: WebSocket, bus: EventBus) {
    let mut rx = bus.subscribe();
    while let Ok(evt) = rx.recv().await {
        if let Ok(json) = serde_json::to_string(&evt) {
            if socket.send(WsMessage::Text(json)).await.is_err() {
                break;
            }
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/metrics", get(metrics_handler))
        .route("/api/v1/providers", get(providers_handler))
        .route("/api/v1/models", get(models_handler))
        .route("/api/v1/auth/register", post(register_handler))
        .route("/api/v1/auth/login", post(login_handler))
        .route("/api/v1/auth/refresh", post(refresh_handler))
        .route("/api/v1/conversations", post(create_conversation_handler))
        .route("/api/v1/workspaces/:workspace_id/conversations", get(list_conversations_handler))
        .route("/api/v1/conversations/:conversation_id/messages", get(list_messages_handler).post(send_message_handler))
        .route("/api/v1/conversations/:conversation_id/generate", post(generate_reply_handler))
        .route("/api/v1/mcp/approvals/:approval_id/decide", post(decide_tool_approval_handler))
        .route("/api/v1/files", post(upload_file_handler))
        .route("/api/v1/sync/push", post(sync_push_handler))
        .route("/api/v1/sync/pull", get(sync_pull_handler))
        .route("/api/v1/ws", get(ws_handler))
        .layer(TraceLayer::new_for_http())
        .layer({
            let origins: Vec<HeaderValue> = state
                .config
                .security
                .allowed_origins
                .iter()
                .filter_map(|o| HeaderValue::from_str(o).ok())
                .collect();
            CorsLayer::new().allow_origin(origins)
        })
        .with_state(state)
}

async fn init_repositories(config: &AppConfig) -> Result<AppRepos, Box<dyn std::error::Error>> {
    match config.database.backend {
        DatabaseBackend::Sqlite => {
            let pool = connect_sqlite(&config.database.sqlite_url, config.database.max_connections).await?;
            run_sqlite_migrations(&pool).await?;
            let store = Arc::new(SqliteStore::new(pool));
            Ok(AppRepos {
                users: store.clone(),
                sessions: store.clone(),
                workspaces: store.clone(),
                conversations: store.clone(),
                attachments: store.clone(),
                mcp: store.clone(),
                usage: store.clone(),
                sync: store,
            })
        }
        DatabaseBackend::Postgres => {
            let url = config.database.postgres_url.as_deref().ok_or("missing POUCHLY_POSTGRES_URL")?;
            let pool = connect_postgres(url, config.database.max_connections).await?;
            run_postgres_migrations(&pool).await?;
            let store = Arc::new(PostgresStore::new(pool));
            Ok(AppRepos {
                users: store.clone(),
                sessions: store.clone(),
                workspaces: store.clone(),
                conversations: store.clone(),
                attachments: store.clone(),
                mcp: store.clone(),
                usage: store.clone(),
                sync: store,
            })
        }
    }
}

fn init_ai_gateway(config: &AppConfig) -> Arc<AiGateway> {
    let mut gw = AiGateway::new(
        ModelCatalog::with_defaults(),
        config.ai.max_retries,
        config.ai.base_backoff_ms,
    );
    let net_policy = NetworkPolicy {
        timeout_ms: config.ai.default_timeout_ms,
        allow_local_urls: config.env != Environment::Production,
        user_agent: "Pouchly/0.1.0".into(),
    };
    if let Ok(key) = std::env::var("OPENAI_API_KEY").filter(|v| !v.is_empty()) {
        if let Ok(adapter) = openai_adapter(SecretString::new(key), &net_policy) {
            gw.register_provider(Arc::new(adapter));
        }
    }
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY").filter(|v| !v.is_empty()) {
        if let Ok(adapter) = AnthropicAdapter::new(SecretString::new(key), &net_policy) {
            gw.register_provider(Arc::new(adapter));
        }
    }
    if let Ok(key) = std::env::var("GEMINI_API_KEY").filter(|v| !v.is_empty()) {
        if let Ok(adapter) = GeminiAdapter::new(SecretString::new(key), &net_policy) {
            gw.register_provider(Arc::new(adapter));
        }
    }
    if let Ok(key) = std::env::var("OPENROUTER_API_KEY").filter(|v| !v.is_empty()) {
        if let Ok(adapter) = openrouter_adapter(SecretString::new(key), &net_policy) {
            gw.register_provider(Arc::new(adapter));
        }
    }
    if let (Ok(base_url), Ok(key)) = (
        std::env::var("CUSTOM_AI_BASE_URL").filter(|v| !v.is_empty()),
        std::env::var("CUSTOM_AI_API_KEY").filter(|v| !v.is_empty()),
    ) {
        if let Ok(adapter) = custom_adapter("custom", "Custom", &base_url, SecretString::new(key), &net_policy) {
            gw.register_provider(Arc::new(adapter));
        }
    }
    Arc::new(gw)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Arc::new(AppConfig::from_env()?);
    init_tracing(&config.log_level);

    let repos = init_repositories(&config).await?;
    let gateway = init_ai_gateway(&config);
    let events = EventBus::new(256);
    let chat = Arc::new(ChatEngine::new(
        repos.conversations.clone(),
        repos.usage.clone(),
        gateway.clone(),
        events.clone(),
    ));
    let mcp_registry = Arc::new(RwLock::new(McpRegistry::default()));
    let tool_executor = Arc::new(ToolExecutionService::new(
        PolicyEngine,
        ExecutionSandbox::default(),
        repos.mcp.clone(),
    ));
    let object_storage: Arc<dyn ObjectStoragePort> =
        Arc::new(LocalObjectStorage::new(&config.storage.object_storage_dir));
    let files = Arc::new(FileService::new(
        object_storage,
        repos.attachments.clone(),
        FileValidationPolicy { max_bytes: config.storage.max_upload_bytes },
    ));
    let sync_service = Arc::new(SyncService::new(repos.sync.clone()));
    let tokens = Arc::new(TokenService::new(
        config.security.jwt_secret.as_bytes().to_vec(),
        config.security.access_token_ttl_secs,
        config.security.refresh_token_ttl_secs,
    ));
    let auth = Arc::new(AuthService::new(
        repos.users.clone(),
        repos.sessions.clone(),
        (*tokens).clone(),
    ));
    let rate_limiter = Arc::new(RateLimiter::per_minute(config.security.rate_limit_per_minute));

    let bind_addr = config.bind_addr.clone();
    let state = AppState {
        config,
        repos,
        gateway,
        chat,
        mcp_registry,
        tool_executor,
        files,
        sync_service,
        events,
        metrics: Arc::new(MetricsRegistry::default()),
        auth,
        tokens,
        rate_limiter,
    };

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!(addr = %bind_addr, "pouchly-api listening");
    axum::serve(listener, build_router(state)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pouchly_test_support::InMemoryStore;

    #[tokio::test]
    async fn health_handler_reports_v1_ok() {
        let config = Arc::new(AppConfig::from_map(&Default::default()).unwrap());
        let mem = Arc::new(InMemoryStore::default());
        let repos = AppRepos {
            users: mem.clone(),
            sessions: mem.clone(),
            workspaces: mem.clone(),
            conversations: mem.clone(),
            attachments: mem.clone(),
            mcp: mem.clone(),
            usage: mem.clone(),
            sync: mem.clone(),
        };
        let gateway = Arc::new(AiGateway::new(ModelCatalog::with_defaults(), 1, 1));
        let events = EventBus::new(16);
        let chat = Arc::new(ChatEngine::new(repos.conversations.clone(), repos.usage.clone(), gateway.clone(), events.clone()));
        let tokens = Arc::new(TokenService::new(config.security.jwt_secret.as_bytes().to_vec(), 900, 3600));
        let auth = Arc::new(AuthService::new(repos.users.clone(), repos.sessions.clone(), (*tokens).clone()));
        let state = AppState {
            config,
            repos,
            gateway,
            chat,
            mcp_registry: Arc::new(RwLock::new(McpRegistry::default())),
            tool_executor: Arc::new(ToolExecutionService::new(PolicyEngine, ExecutionSandbox::default(), mem.clone())),
            files: Arc::new(FileService::new(mem.clone(), mem.clone(), FileValidationPolicy::default())),
            sync_service: Arc::new(SyncService::new(mem)),
            events,
            metrics: Arc::new(MetricsRegistry::default()),
            auth,
            tokens,
            rate_limiter: Arc::new(RateLimiter::per_minute(60)),
        };
        let Json(resp) = health_handler(State(state)).await;
        assert_eq!(resp.status, "ok");
        assert_eq!(resp.api_version, "v1");
    }
}
