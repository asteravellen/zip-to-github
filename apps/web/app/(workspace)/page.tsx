import { ChatShell } from "../../components/chat/ChatShell";
import type { ModelDto } from "@pouchly/api-client";

const defaultModels: ModelDto[] = [
  {
    id: "gemini-2.5-flash",
    provider_id: "gemini",
    display_name: "Gemini 2.5 Flash",
    context_window: 1000000,
    supports_streaming: true,
    supports_tools: true,
    supports_vision: true,
    input_cost_per_1m_usd: 0.3,
    output_cost_per_1m_usd: 2.5,
  },
  {
    id: "gpt-4o-mini",
    provider_id: "openai",
    display_name: "GPT-4o mini",
    context_window: 128000,
    supports_streaming: true,
    supports_tools: true,
    supports_vision: true,
    input_cost_per_1m_usd: 0.15,
    output_cost_per_1m_usd: 0.6,
  },
];

export default function WorkspacePage() {
  return <ChatShell initialModels={defaultModels} />;
}
