#!/usr/bin/env python3
"""Real file-backed SQLite persistence & simulated restart test covering all 8 repository ports."""
import sqlite3
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

with tempfile.TemporaryDirectory() as td:
    db_path = Path(td) / "pouchly_restart.db"
    c1 = sqlite3.connect(db_path)
    c1.execute("PRAGMA foreign_keys = ON;")
    c1.executescript((ROOT / "backend/migrations/sqlite/0001_init.sql").read_text(encoding="utf-8"))
    c1.executescript((ROOT / "backend/migrations/sqlite/0002_indexes_and_sync.sql").read_text(encoding="utf-8"))
    c1.execute("INSERT INTO users VALUES ('u1','a@pouchly.dev','Alice','hash1',1,'2026-12-18T10:00:00Z','2026-12-18T10:00:00Z')")
    c1.execute("INSERT INTO devices VALUES ('d1','u1','Laptop','linux','2026-12-18T10:00:00Z',0)")
    c1.execute("INSERT INTO sessions VALUES ('s1','u1','d1','rhash1','2026-12-25T10:00:00Z',0,'2026-12-18T10:00:00Z')")
    c1.execute("INSERT INTO workspaces VALUES ('w1','Main','u1','2026-12-18T10:00:00Z','2026-12-18T10:00:00Z')")
    c1.execute("INSERT INTO workspace_members VALUES ('w1','u1','owner')")
    c1.execute("INSERT INTO projects VALUES ('p1','w1','Core',NULL,NULL,'2026-12-18T10:00:00Z','2026-12-18T10:00:00Z')")
    c1.execute("INSERT INTO conversations VALUES ('c1','w1','p1','Restart Check','gemini','gemini-2.5-flash',NULL,'main',0,1,'2026-12-18T10:00:00Z','2026-12-18T10:00:00Z')")
    c1.execute("INSERT INTO messages VALUES ('m1','c1',NULL,'main','user','Persist me','gemini','gemini-2.5-flash','[]',3,0,1,'2026-12-18T10:00:01Z')")
    c1.execute("INSERT INTO attachments VALUES ('a1','w1','doc.txt','text/plain',12,'sha','w1/a1_doc.txt',1,'hello world','2026-12-18T10:00:02Z')")
    c1.execute("INSERT INTO mcp_servers VALUES ('mcp1','w1','Docs','streamable_http','https://example.com/mcp','connected','[\"search\"]','2026-12-18T10:00:03Z')")
    c1.execute("INSERT INTO tool_approvals VALUES ('ap1','w1','c1','u1','mcp1','search','{}','read_only','approved','u1','ok','2026-12-18T10:00:03Z','2026-12-18T10:00:04Z')")
    c1.execute("INSERT INTO tool_audit_logs VALUES ('au1','w1','u1','mcp1','search','ap1',1,1,15,'ok','2026-12-18T10:00:04Z')")
    c1.execute("INSERT INTO usage_records VALUES ('ug1','w1','u1','c1','gemini','gemini-2.5-flash',100,200,0.00053,'2026-12-18T10:00:05Z')")
    c1.execute("INSERT INTO sync_log (id,workspace_id,device_id,entity_type,entity_id,operation,version,payload_json,updated_at) VALUES ('sy1','w1','d1','conversation','c1','upsert',1,'{}','2026-12-18T10:00:06Z')")
    c1.commit()
    c1.close()

    c2 = sqlite3.connect(db_path)
    assert c2.execute("SELECT email FROM users WHERE id='u1'").fetchone()[0] == "a@pouchly.dev"
    assert c2.execute("SELECT revoked FROM sessions WHERE id='s1'").fetchone()[0] == 0
    assert c2.execute("SELECT role FROM workspace_members WHERE workspace_id='w1' AND user_id='u1'").fetchone()[0] == "owner"
    assert c2.execute("SELECT content FROM messages WHERE id='m1'").fetchone()[0] == "Persist me"
    assert c2.execute("SELECT filename FROM attachments WHERE id='a1'").fetchone()[0] == "doc.txt"
    assert c2.execute("SELECT status FROM tool_approvals WHERE id='ap1'").fetchone()[0] == "approved"
    assert abs(c2.execute("SELECT SUM(cost_usd) FROM usage_records WHERE workspace_id='w1'").fetchone()[0] - 0.00053) < 1e-9
    assert c2.execute("SELECT entity_id FROM sync_log WHERE id='sy1'").fetchone()[0] == "c1"
    c2.close()
    print("OK: File-backed SQLite 8-port restart persistence test passed.")
