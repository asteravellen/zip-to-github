"use client";

import { useEffect, useState } from "react";
import type { ModelDto } from "@pouchly/api-client";
import { apiClient } from "../../services/api";

export function ChatShell({ initialModels }: { initialModels: ModelDto[] }) {
  const [models, setModels] = useState<ModelDto[]>(initialModels);
  const [selectedModel, setSelectedModel] = useState(initialModels[0]?.id ?? "gemini-2.5-flash");
  const [conversationId, setConversationId] = useState<string | null>(null);
  const [darkMode, setDarkMode] = useState(true);
  const [input, setInput] = useState("");
  const [lastPrompt, setLastPrompt] = useState<string | null>(null);
  const [status, setStatus] = useState<string>("Synced");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [messages, setMessages] = useState<Array<{ role: string; content: string }>>([]);

  useEffect(() => {
    document.body.classList.toggle("light", !darkMode);
  }, [darkMode]);

  useEffect(() => {
    let active = true;
    apiClient
      .listModels()
      .then((remote) => {
        if (active && Array.isArray(remote) && remote.length > 0) {
          setModels(remote);
          setSelectedModel(remote[0].id);
        }
      })
      .catch(() => {
        if (active) setStatus("Offline cache");
      });
    return () => {
      active = false;
    };
  }, []);

  const activeModel = models.find((m) => m.id === selectedModel);
  const statusDot = error ? "var(--pouchly-danger)" : status === "Offline cache" ? "var(--pouchly-warn)" : "var(--pouchly-ok)";

  async function dispatchMessage(text: string) {
    setBusy(true);
    setError(null);
    setLastPrompt(text);

    try {
      let convId = conversationId;
      if (!convId) {
        const created = await apiClient.createConversation({
          workspace_id: "ws_demo",
          project_id: null,
          title: text.slice(0, 48),
          provider_id: activeModel?.provider_id ?? "gemini",
          model_id: selectedModel,
          system_prompt: null,
        });
        convId = created.id;
        setConversationId(convId);
      }

      await apiClient.sendMessage(convId, {
        role: "user",
        content: text,
        parent_message_id: null,
        attachment_ids: [],
        stream: false,
        idempotency_key: null,
      });
      setStatus("Synced");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to reach backend API");
      setStatus("Sync error");
    } finally {
      setBusy(false);
    }
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = input.trim();
    if (!trimmed || busy) return;
    setInput("");
    setMessages((prev) => [...prev, { role: "User", content: trimmed }]);
    await dispatchMessage(trimmed);
  }

  return (
    <main
      style={{
        display: "grid",
        gridTemplateColumns: "258px 1fr",
        minHeight: "100vh",
        background: "var(--pouchly-bg)",
        color: "var(--pouchly-text)",
      }}
    >
      <aside
        aria-label="Workspace navigation"
        style={{
          background: "var(--pouchly-sidebar)",
          borderRight: "1px solid var(--pouchly-border)",
          padding: "12px 10px",
          display: "flex",
          flexDirection: "column",
          gap: 10,
        }}
      >
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", padding: "0 4px" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 9, fontWeight: 600, fontSize: 15, letterSpacing: "-0.02em" }}>
            <span
              aria-hidden="true"
              style={{
                width: 28,
                height: 28,
                borderRadius: 8,
                background: "var(--pouchly-surface)",
                border: "1px solid var(--pouchly-border-strong)",
                boxShadow: "var(--pouchly-highlight-top)",
                display: "grid",
                placeItems: "center",
                fontSize: 13,
                fontWeight: 600,
              }}
            >
              P
            </span>
            <span>Pouchly</span>
          </div>
          <button
            type="button"
            onClick={() => setDarkMode((prev) => !prev)}
            aria-label={darkMode ? "Switch to light theme" : "Switch to dark theme"}
            style={{
              minHeight: 44,
              minWidth: 44,
              background: "transparent",
              color: "var(--pouchly-muted)",
              border: "1px solid var(--pouchly-border)",
              borderRadius: 8,
              padding: "0 10px",
              fontSize: 12,
            }}
          >
            {darkMode ? "Light" : "Dark"}
          </button>
        </div>

        <button
          type="button"
          onClick={() => {
            setConversationId(null);
            setMessages([]);
            setError(null);
            setLastPrompt(null);
          }}
          style={{
            minHeight: 44,
            borderRadius: 10,
            border: "1px solid var(--pouchly-accent)",
            background: "var(--pouchly-accent)",
            color: "var(--pouchly-accent-ink)",
            fontSize: 13,
            fontWeight: 500,
          }}
        >
          + New chat
        </button>

        <div
          role="status"
          aria-live="polite"
          style={{
            marginTop: "auto",
            display: "flex",
            alignItems: "center",
            gap: 8,
            padding: "10px 12px",
            borderRadius: 8,
            background: "var(--pouchly-surface)",
            border: "1px solid var(--pouchly-border)",
            fontSize: 12,
            color: "var(--pouchly-muted)",
          }}
        >
          <span aria-hidden="true" style={{ width: 6, height: 6, borderRadius: 99, background: statusDot, flex: "none" }} />
          <span>{status}</span>
        </div>
      </aside>

      <section style={{ display: "flex", flexDirection: "column", minHeight: "100vh" }}>
        <header
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
            minHeight: 54,
            padding: "0 20px",
            borderBottom: "1px solid var(--pouchly-border)",
            background: "var(--pouchly-bg)",
          }}
        >
          <h1 style={{ margin: 0, fontSize: 14, fontWeight: 600 }}>
            {conversationId ? "Active conversation" : "New chat"}
          </h1>
          <span
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 6,
              fontSize: 12,
              padding: "4px 10px",
              borderRadius: 999,
              border: "1px solid var(--pouchly-border)",
              color: "var(--pouchly-muted)",
            }}
          >
            <span aria-hidden="true" style={{ width: 6, height: 6, borderRadius: 99, background: statusDot }} />
            {status}
          </span>
        </header>

        <div
          style={{
            flex: 1,
            padding: "24px 20px",
            maxWidth: 740,
            width: "100%",
            margin: "0 auto",
            display: "flex",
            flexDirection: "column",
            gap: 18,
          }}
        >
          {messages.length === 0 ? (
            <div
              style={{
                flex: 1,
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                justifyContent: "center",
                textAlign: "center",
                gap: 8,
                padding: "48px 16px",
              }}
            >
              <p style={{ margin: 0, fontSize: 18, fontWeight: 600, color: "var(--pouchly-text)" }}>
                Start a conversation
              </p>
              <p style={{ margin: 0, fontSize: 13.5, color: "var(--pouchly-muted)", maxWidth: 420 }}>
                Send a message below to create a thread and persist turns to your configured backend database.
              </p>
            </div>
          ) : null}

          {messages.map((m, idx) => (
            <article
              key={idx}
              className="pouchly-animate-in"
              style={{
                padding: m.role === "User" ? "11px 16px" : "4px 0",
                borderRadius: m.role === "User" ? "16px 16px 4px 16px" : 0,
                background: m.role === "User" ? "var(--pouchly-surface)" : "transparent",
                border: m.role === "User" ? "1px solid var(--pouchly-border-strong)" : "none",
                alignSelf: m.role === "User" ? "flex-end" : "stretch",
                maxWidth: m.role === "User" ? "80%" : "100%",
              }}
            >
              {m.role !== "User" ? (
                <strong style={{ fontSize: 12, color: "var(--pouchly-text)", display: "block", marginBottom: 4 }}>
                  Pouchly
                </strong>
              ) : null}
              <p style={{ margin: 0, lineHeight: 1.6, fontSize: 14, color: m.role === "User" ? "var(--pouchly-text)" : "var(--pouchly-text-soft)" }}>
                {m.content}
              </p>
            </article>
          ))}

          {busy ? (
            <div role="status" aria-live="polite" style={{ fontSize: 13, color: "var(--pouchly-muted)" }}>
              Sending message to backend...
            </div>
          ) : null}

          {error ? (
            <div
              role="alert"
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                padding: "12px 14px",
                borderRadius: 10,
                background: "var(--pouchly-surface)",
                border: "1px solid var(--pouchly-danger)",
                fontSize: 13,
                color: "var(--pouchly-text)",
              }}
            >
              <span>{error}</span>
              {lastPrompt ? (
                <button
                  type="button"
                  onClick={() => dispatchMessage(lastPrompt)}
                  style={{
                    minHeight: 44,
                    padding: "0 14px",
                    borderRadius: 8,
                    border: "1px solid var(--pouchly-border-strong)",
                    background: "var(--pouchly-surface-elev)",
                    color: "var(--pouchly-text)",
                    fontSize: 12.5,
                    fontWeight: 500,
                  }}
                >
                  Retry
                </button>
              ) : null}
            </div>
          ) : null}
        </div>

        <div style={{ width: "100%", maxWidth: 740, margin: "0 auto", padding: "6px 20px 18px" }}>
          <form
            onSubmit={handleSubmit}
            className="pouchly-composer"
            style={{
              display: "flex",
              alignItems: "center",
              gap: 6,
              background: "var(--pouchly-surface)",
              borderRadius: 16,
              padding: "4px 6px 4px 14px",
              boxShadow: "var(--pouchly-shadow-composer)",
            }}
          >
            <input
              value={input}
              onChange={(e) => setInput(e.target.value)}
              disabled={busy}
              aria-label="Message Pouchly"
              placeholder="Message Pouchly..."
              style={{
                flex: 1,
                minWidth: 0,
                minHeight: 44,
                background: "transparent",
                border: "none",
                color: "var(--pouchly-text)",
                fontSize: 14,
                padding: "6px 0",
              }}
            />
            <select
              value={selectedModel}
              onChange={(e) => setSelectedModel(e.target.value)}
              aria-label="Active model"
              style={{
                minHeight: 44,
                background: "transparent",
                color: "var(--pouchly-muted)",
                border: "1px solid transparent",
                borderRadius: 8,
                padding: "0 8px",
                fontSize: 12,
              }}
            >
              {models.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.display_name}
                </option>
              ))}
            </select>
            <button
              type="submit"
              disabled={busy}
              aria-label="Send message"
              style={{
                minWidth: 44,
                minHeight: 44,
                flex: "none",
                borderRadius: 10,
                background: "var(--pouchly-accent)",
                color: "var(--pouchly-accent-ink)",
                border: "none",
                fontWeight: 600,
                fontSize: 15,
                display: "grid",
                placeItems: "center",
              }}
            >
              {busy ? "..." : "↑"}
            </button>
          </form>
        </div>
      </section>
    </main>
  );
}
