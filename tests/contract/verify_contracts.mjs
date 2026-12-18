import assert from "node:assert/strict";
import { PouchlyApiClient, PouchlyApiError, API_VERSION } from "../../packages/api-client/src/index.mjs";
import { createPouchlySdk, estimateCostUsd } from "../../packages/web-sdk/src/index.mjs";

assert.equal(API_VERSION, "v1");

const mockFetch = async (url, init) => {
  if (url.endsWith("/health")) {
    return new Response(JSON.stringify({ status: "ok", api_version: "v1" }), { status: 200 });
  }
  if (url.endsWith("/providers")) {
    return new Response(JSON.stringify([{ id: "openai" }, { id: "anthropic" }, { id: "gemini" }, { id: "openrouter" }]), { status: 200 });
  }
  if (url.endsWith("/models")) {
    assert.equal(init.headers.authorization, "Bearer tok_123");
    return new Response(JSON.stringify([{ id: "gemini-2.5-flash", input_cost_per_1m_usd: 0.3, output_cost_per_1m_usd: 2.5 }]), { status: 200 });
  }
  if (url.includes("/sync/pull")) {
    return new Response(JSON.stringify({ cursor: 2, applied: 0, conflicts: [], changes: [] }), { status: 200 });
  }
  if (url.endsWith("/conversations") && init.method === "POST") {
    return new Response(JSON.stringify({ id: "conv_new" }), { status: 201 });
  }
  return new Response(JSON.stringify({ code: "NOT_FOUND", message: "missing" }), { status: 404 });
};

const client = new PouchlyApiClient({
  baseUrl: "http://localhost:8080/api/v1/",
  fetchImpl: mockFetch,
  getAccessToken: () => "tok_123",
});

assert.equal((await client.health()).status, "ok");
assert.equal((await client.listProviders()).length, 4);
const models = await client.listModels();
assert.equal(models[0].id, "gemini-2.5-flash");
assert.equal((await client.createConversation({ title: "Hi" })).id, "conv_new");
assert.equal((await client.syncPull("ws_demo", 0)).cursor, 2);

await assert.rejects(
  () => client.request("/does-not-exist"),
  (err) => err instanceof PouchlyApiError && err.status === 404 && err.code === "NOT_FOUND"
);

const sdk = createPouchlySdk({ baseUrl: "http://localhost:8080/api/v1", fetchImpl: mockFetch });
assert.equal(sdk.estimateCostUsd(models[0], 1_000_000, 1_000_000), 2.8);
assert.equal(estimateCostUsd({ input_cost_per_1m_usd: 2.5, output_cost_per_1m_usd: 10 }, 1_000_000, 500_000), 7.5);

console.log("OK: @pouchly/api-client and @pouchly/web-sdk contract tests passed.");
