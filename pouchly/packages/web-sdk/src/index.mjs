import { PouchlyApiClient } from "../../api-client/src/index.mjs";

export function estimateCostUsd(model, inputTokens, outputTokens) {
  const input = (inputTokens / 1_000_000) * model.input_cost_per_1m_usd;
  const output = (outputTokens / 1_000_000) * model.output_cost_per_1m_usd;
  return Math.round((input + output) * 1_000_000) / 1_000_000;
}

export function createPouchlySdk(config) {
  const api = new PouchlyApiClient(config);
  return {
    api,
    estimateCostUsd,
  };
}
