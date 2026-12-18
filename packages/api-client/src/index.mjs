export const API_VERSION = "v1";

export class PouchlyApiError extends Error {
  constructor(status, envelope) {
    super(envelope?.message || `HTTP ${status}`);
    this.name = "PouchlyApiError";
    this.status = status;
    this.code = envelope?.code || "INTERNAL_ERROR";
    this.details = envelope?.details || {};
    this.retryAfterMs = envelope?.retry_after_ms ?? null;
  }
}

export function normalizeBaseUrl(url) {
  if (!url || typeof url !== "string") {
    throw new Error("baseUrl must be a non-empty string");
  }
  return url.replace(/\/+$/, "");
}

export class PouchlyApiClient {
  constructor({ baseUrl, fetchImpl = globalThis.fetch, getAccessToken = null }) {
    this.baseUrl = normalizeBaseUrl(baseUrl);
    this.fetchImpl = fetchImpl;
    this.getAccessToken = getAccessToken;
  }

  async request(path, options = {}) {
    const headers = { "content-type": "application/json", ...(options.headers || {}) };
    if (this.getAccessToken) {
      const token = await this.getAccessToken();
      if (token) headers.authorization = `Bearer ${token}`;
    }
    const res = await this.fetchImpl(`${this.baseUrl}${path}`, { ...options, headers });
    const text = await res.text();
    const data = text ? JSON.parse(text) : null;
    if (!res.ok) {
      throw new PouchlyApiError(res.status, data);
    }
    return data;
  }

  health() { return this.request("/health", { method: "GET" }); }
  metrics() { return this.request("/metrics", { method: "GET" }); }
  listProviders() { return this.request("/providers", { method: "GET" }); }
  listModels() { return this.request("/models", { method: "GET" }); }
  register(payload) { return this.request("/auth/register", { method: "POST", body: JSON.stringify(payload) }); }
  login(payload) { return this.request("/auth/login", { method: "POST", body: JSON.stringify(payload) }); }
  refresh(refresh_token) { return this.request("/auth/refresh", { method: "POST", body: JSON.stringify({ refresh_token }) }); }
  createConversation(payload) { return this.request("/conversations", { method: "POST", body: JSON.stringify(payload) }); }
  listConversations(workspaceId) { return this.request(`/workspaces/${encodeURIComponent(workspaceId)}/conversations`, { method: "GET" }); }
  listMessages(conversationId) { return this.request(`/conversations/${encodeURIComponent(conversationId)}/messages`, { method: "GET" }); }
  sendMessage(conversationId, payload) { return this.request(`/conversations/${encodeURIComponent(conversationId)}/messages`, { method: "POST", body: JSON.stringify(payload) }); }
  syncPush(payload) { return this.request("/sync/push", { method: "POST", body: JSON.stringify(payload) }); }
  syncPull(workspaceId, cursor = 0, limit = 100) {
    return this.request(`/sync/pull?workspace_id=${encodeURIComponent(workspaceId)}&cursor=${cursor}&limit=${limit}`, { method: "GET" });
  }
}
