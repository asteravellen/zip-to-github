#!/usr/bin/env python3
"""Verifies Pouchly Clean Architecture dependency rules, workspace integrity, and secret hygiene."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
errors = []

# 1. Domain layer must not depend on forbidden infrastructure crates.
domain_toml = (ROOT / "crates/domain/Cargo.toml").read_text(encoding="utf-8")
for forbidden in ["sqlx", "axum", "reqwest", "slint", "tokio"]:
    if re.search(rf"^\s*{forbidden}\b", domain_toml, re.MULTILINE):
        errors.append(f"HARD RULE VIOLATION: crates/domain depends on forbidden crate '{forbidden}'")

# 2. Application layer must not depend on UI or database driver crates.
app_toml = (ROOT / "crates/application/Cargo.toml").read_text(encoding="utf-8")
for forbidden in ["sqlx", "axum", "slint"]:
    if re.search(rf"^\s*{forbidden}\b", app_toml, re.MULTILINE):
        errors.append(f"HARD RULE VIOLATION: crates/application depends on forbidden crate '{forbidden}'")

# 3. Verify all workspace members listed in root Cargo.toml exist with Cargo.toml & README.md.
root_cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
members = re.findall(r'^\s*"([^"]+)",?\s*$', root_cargo.split("members = [")[1].split("]")[0], re.MULTILINE)
for member in members:
    p = ROOT / member
    if not (p / "Cargo.toml").is_file():
        errors.append(f"MISSING Cargo.toml for workspace member: {member}")
    if not (p / "README.md").is_file():
        errors.append(f"MISSING README.md for workspace member: {member}")

# 4. Scan for leaked API key prefixes or placeholder panic macros.
secret_re = re.compile(r"(sk-[A-Za-z0-9]{20,}|AIza[0-9A-Za-z\-_]{30,})")
bad_macro_re = re.compile(r"\b(todo|unimplemented)!\s*\(")

for path in ROOT.rglob("*"):
    if not path.is_file():
        continue
    if any(part in {".git", "target", "node_modules"} for part in path.parts):
        continue
    if path.suffix in {".rs", ".ts", ".tsx", ".mjs", ".sql", ".slint"}:
        txt = path.read_text(encoding="utf-8", errors="ignore")
        rel = path.relative_to(ROOT)
        if secret_re.search(txt):
            errors.append(f"POTENTIAL SECRET detected in {rel}")
        if bad_macro_re.search(txt):
            errors.append(f"FORBIDDEN todo!/unimplemented! placeholder in {rel}")

# 5. Verify no circular deps across workspace crates via simple DFS.
graph = {}
name_to_path = {}
for member in members:
    cargo = (ROOT / member / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^name\s*=\s*"([^"]+)"', cargo, re.MULTILINE)
    if m:
        name = m.group(1)
        name_to_path[name] = member
        deps = re.findall(r'^(pouchly-[a-z0-9\-]+)\s*=\s*\{\s*path', cargo, re.MULTILINE)
        graph[name] = deps

visiting, visited = set(), set()
def dfs(node, stack):
    visiting.add(node)
    for nxt in graph.get(node, []):
        if nxt in visiting:
            errors.append(f"CIRCULAR DEPENDENCY: {' -> '.join(stack + [nxt])}")
        elif nxt not in visited:
            dfs(nxt, stack + [nxt])
    visiting.remove(node)
    visited.add(node)

for node in sorted(graph):
    if node not in visited:
        dfs(node, [node])


# 6. Production entry points must NOT depend on pouchly-test-support in [dependencies].
for prod_cargo in ["backend/api/Cargo.toml", "backend/worker/Cargo.toml"]:
    raw = (ROOT / prod_cargo).read_text(encoding="utf-8")
    deps_section = raw.split("[dev-dependencies]")[0]
    if "pouchly-test-support" in deps_section:
        errors.append(f"HARD RULE VIOLATION: {prod_cargo} depends on pouchly-test-support in [dependencies]")

# 7. Verify end-to-end wiring guards.
api_main = (ROOT / "backend/api/src/main.rs").read_text(encoding="utf-8")
for sym in ["SqliteStore", "PostgresStore", "ChatEngine", "AiGateway", "McpRegistry", "ToolExecutionService", "FileService", "SyncService", "ws_handler"]:
    if sym not in api_main:
        errors.append(f"WIRING GAP: backend/api/src/main.rs missing {sym}")

ai_main = (ROOT / "crates/ai/src/lib.rs").read_text(encoding="utf-8")
for sym in ["streaming::extract_openai_delta", "streaming::extract_anthropic_delta", "streaming::extract_gemini_delta"]:
    if sym not in ai_main:
        errors.append(f"WIRING GAP: crates/ai/src/lib.rs missing real SSE streaming call {sym}")

web_chat = (ROOT / "apps/web/components/chat/ChatShell.tsx").read_text(encoding="utf-8")
if "apiClient" not in web_chat:
    errors.append("WIRING GAP: apps/web/components/chat/ChatShell.tsx does not call apiClient")

if errors:
    print("ARCHITECTURE VERIFICATION FAILED:")
    for e in errors:
        print("  -", e)
    sys.exit(1)

print(f"OK: Verified {len(members)} workspace members, dependency DAG acyclic, layer rules & secret hygiene passed.")
