#!/usr/bin/env python3
"""Executes SQLite migrations, seeds, FK checks, CRUD, and sync_log ordering live via sqlite3."""
import sqlite3
import sys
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

    # Verify seed integrity
    conv_count = conn.execute("SELECT COUNT(*) FROM conversations").fetchone()[0]
    assert conv_count == 1, f"expected 1 seeded conversation, got {conv_count}"

    # Verify foreign key enforcement blocks orphan message
    fk_blocked = False
    try:
        conn.execute(
            "INSERT INTO messages (id, conversation_id, branch_id, role, content, created_at) "
            "VALUES ('msg_bad', 'conv_missing', 'main', 'user', 'orphan', '2026-12-18T00:00:00Z')"
        )
    except sqlite3.IntegrityError:
        fk_blocked = True
    assert fk_blocked, "foreign key constraint did not block orphan message!"

    # Verify sync_log monotonic sequence
    conn.execute(
        "INSERT INTO sync_log (id, workspace_id, device_id, entity_type, entity_id, operation, version, payload_json, updated_at) "
        "VALUES ('chg_1', 'ws_demo', 'dev_1', 'conversation', 'conv_demo', 'upsert', 1, '{}', '2026-12-18T00:00:01Z')"
    )
    conn.execute(
        "INSERT INTO sync_log (id, workspace_id, device_id, entity_type, entity_id, operation, version, payload_json, updated_at) "
        "VALUES ('chg_2', 'ws_demo', 'dev_1', 'conversation', 'conv_demo', 'upsert', 2, '{}', '2026-12-18T00:00:02Z')"
    )
    seqs = [r[0] for r in conn.execute("SELECT seq FROM sync_log ORDER BY seq ASC").fetchall()]
    assert seqs == [1, 2], f"unexpected sync_log seqs: {seqs}"

    print("OK: SQLite migrations, seed, FK enforcement, and sync_log sequence tests passed.")
finally:
    conn.close()
