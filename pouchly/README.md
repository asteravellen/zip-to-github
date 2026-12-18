# Pouchly Full Stack

Modular full-stack AI application implementing the Pouchly 100-module blueprint across Desktop (Slint), Android, Web (Next.js), Backend API & Worker (Axum/Tokio), Multi-provider AI Gateway, MCP Tool Execution, File Processing, PostgreSQL/SQLite Storage, and Cross-device Synchronization.

## Verified Commands (No External Dependencies)
```bash
python3 tools/scripts/verify_architecture.py
python3 tools/database/verify_sqlite.py
node tests/contract/verify_contracts.mjs
```

## Full Build Commands (Requires Rust 1.80+ & pnpm 9+)
```bash
cargo test --workspace --exclude pouchly-client
cargo run -p pouchly-api
cargo run -p pouchly-worker
pnpm install && pnpm build
```

See [docs/STATUS.md](docs/STATUS.md) for the exact per-phase implementation and verification status.
