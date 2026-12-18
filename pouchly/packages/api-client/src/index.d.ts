export const API_VERSION: "v1";

export interface ErrorEnvelope {
  version: string;
  code: string;
  message: string;
  request_id?: string | null;
  details: Record<string, string>;
  retry_after_ms?: number | null;
}

export interface ProviderDto {
  id: string;
  kind: string;
  display_name: string;
  base_url: string | null;
  enabled: boolean;
  has_credentials: boolean;
}

export interface ModelDto {
  id: string;
  provider_id: string;
  display_name: string;
  context_window: number;
  supports_streaming: boolean;
  supports_tools: boolean;
  supports_vision: boolean;
  input_cost_per_1m_usd: number;
  output_cost_per_1m_usd: number;
}

export interface AuthTokenResponse {
  user_id: string;
  session_id: string;
  device_id: string;
  access_token: string;
  refresh_token: string;
  expires_in_secs: number;
}

export interface RegisterRequest {
  email: string;
  display_name: string;
  password: string;
  device_name: string;
  platform: string;
}

export interface LoginRequest {
  email: string;
  password: string;
  device_name: string;
  platform: string;
}

export interface CreateConversationRequest {
  workspace_id: string;
  project_id: string | null;
  title: string;
  provider_id: string;
  model_id: string;
  system_prompt: string | null;
}

export interface ConversationDto {
  id: string;
  workspace_id: string;
  project_id: string | null;
  title: string;
  provider_id: string;
  model_id: string;
  active_branch_id: string | null;
  archived: boolean;
  created_at: string;
  updated_at: string;
}

export interface SendMessageRequest {
  role: string;
  content: string;
  parent_message_id: string | null;
  attachment_ids: string[];
  stream: boolean;
  idempotency_key: string | null;
}

export interface MessageDto {
  id: string;
  conversation_id: string;
  parent_message_id: string | null;
  role: string;
  content: string;
  model_id: string | null;
  provider_id: string | null;
  input_tokens: number;
  output_tokens: number;
  created_at: string;
}

export interface SyncChangeDto {
  id: string;
  entity_type: string;
  entity_id: string;
  operation: string;
  version: number;
  payload: unknown;
  updated_at: string;
}

export interface SyncPushRequest {
  device_id: string;
  last_cursor: number;
  changes: SyncChangeDto[];
}

export interface SyncPullResponse {
  cursor: number;
  applied: number;
  conflicts: Array<{
    entity_type: string;
    entity_id: string;
    local_version: number;
    remote_version: number;
    resolution: string;
  }>;
  changes: SyncChangeDto[];
}

export class PouchlyApiError extends Error {
  status: number;
  code: string;
  details: Record<string, string>;
  retryAfterMs: number | null;
}

export class PouchlyApiClient {
  constructor(opts: {
    baseUrl: string;
    fetchImpl?: typeof fetch;
    getAccessToken?: (() => Promise<string | null> | string | null) | null;
  });
  health(): Promise<{
    status: string;
    version: string;
    api_version: string;
    checks: Record<string, string>;
    timestamp: string;
  }>;
  metrics(): Promise<Record<string, number>>;
  listProviders(): Promise<ProviderDto[]>;
  listModels(): Promise<ModelDto[]>;
  register(payload: RegisterRequest): Promise<AuthTokenResponse>;
  login(payload: LoginRequest): Promise<AuthTokenResponse>;
  refresh(refresh_token: string): Promise<AuthTokenResponse>;
  createConversation(payload: CreateConversationRequest): Promise<ConversationDto>;
  listConversations(workspaceId: string): Promise<ConversationDto[]>;
  listMessages(conversationId: string): Promise<MessageDto[]>;
  sendMessage(conversationId: string, payload: SendMessageRequest): Promise<MessageDto>;
  syncPush(payload: SyncPushRequest): Promise<SyncPullResponse>;
  syncPull(workspaceId: string, cursor?: number, limit?: number): Promise<SyncPullResponse>;
}
