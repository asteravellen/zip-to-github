#!/usr/bin/env python3
"""End-to-end SQLite integration test covering all tables, constraints, branching, MCP approvals, usage SUM, and sync."""
import sqlite3
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
conn = sqlite3.connect(":memory:")
conn.execute("PRAGMA foreign_keys = ON;")

try:
    for sql_file in [
        ROOT / "backend/migrations/sqlite/0001_init.sql",
        ROOT / "backend/migrations/sqlite/0002_indexes_and_sync.sql",
        ROOT / "backend/migrations/seeds/dev_seed.sql",
    ]:
        conn.executescript(sql_file.read_text(encoding="utf-8"))

    # Verify all 17 expected tables exist
    tables = {r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchall()}
    expected = {
        "users", "linked_accounts", "devices", "sessions", "workspaces", "workspace_members",
        "projects", "provider_configs", "conversations", "message_branches", "messages",
        "attachments", "mcp_servers", "tool_approvals", "tool_audit_logs", "usage_records", "sync_log",
    }
    missing = expected - tables
    assert not missing, f"Missing tables: {missing}"

    # Verify demo seed account is strictly disabled (!DISABLED_SEED_ACCOUNT!)
    active = conn.execute("SELECT is_active, password_hash FROM users WHERE id='usr_demo'").fetchone()
    assert active[0] == 0 and active[1] == "!DISABLED_SEED_ACCOUNT!", "seed account must not be login-enabled"

    # Branching + assistant reply + usage SUM
    conn.execute("INSERT INTO message_branches VALUES ('br_alt', 'conv_demo', 'msg_demo_1', 'Alternative', '2026-12-18T00:01:00Z')")
    conn.execute(
        "INSERT INTO messages (id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at) "
        "VALUES ('msg_alt_1', 'conv_demo', 'msg_demo_1', 'br_alt', 'assistant', 'Alt response', 'gemini', 'gemini-2.5-flash', '[]', 100, 200, 1, '2026-12-18T00:01:01Z')"
    )
    conn.execute("INSERT INTO usage_records VALUES ('usg_1', 'ws_demo', 'usr_demo', 'conv_demo', 'gemini', 'gemini-2.5-flash', 1000, 500, 0.00155, '2026-12-18T00:01:02Z')")
    conn.execute("INSERT INTO usage_records VALUES ('usg_2', 'ws_demo', 'usr_demo', 'conv_demo', 'openai', 'gpt-4o-mini', 1000, 1000, 0.00075, '2026-12-18T00:01:03Z')")
    total_cost = conn.execute("SELECT ROUND(SUM(cost_usd), 5) FROM usage_records WHERE workspace_id='ws_demo'").fetchone()[0]
    assert total_cost == 0.0023, f"unexpected total cost: {total_cost}"

    # MCP server + approval + audit log
    conn.execute("INSERT INTO mcp_servers VALUES ('mcp_1', 'ws_demo', 'Docs', 'streamable_http', 'https://example.com/mcp', 'connected', '[\"search\"]', '2026-12-18T00:02:00Z')")
    conn.execute(
        "INSERT INTO tool_approvals VALUES ('apr_1', 'ws_demo', 'conv_demo', 'usr_demo', 'mcp_1', 'delete_doc', '{}', 'privileged', 'approved', 'usr_demo', 'ok', '2026-12-18T00:02:01Z', '2026-12-18T00:02:05Z')"
    )
    conn.execute("INSERT INTO tool_audit_logs VALUES ('aud_1', 'ws_demo', 'usr_demo', 'mcp_1', 'delete_doc', 'apr_1', 1, 1, 42, 'executed', '2026-12-18T00:02:06Z')")

    # Cascade delete workspace removes conversations, messages, branches, approvals, usage
    conn.execute("DELETE FROM workspaces WHERE id='ws_demo'")
    for tbl in ["conversations", "messages", "message_branches", "mcp_servers", "tool_approvals", "tool_audit_logs", "usage_records"]:
        cnt = conn.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
        assert cnt == 0, f"cascade delete left {cnt} rows in {tbl}"

    print(f"OK: SQLite E2E passed across {len(expected)} tables (constraints, branching, usage SUM, MCP audit, cascade delete).")
finally:
    conn.close()
