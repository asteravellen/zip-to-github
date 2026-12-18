# Contributing to Pouchly

## Architecture Rules
1. Respect Clean Architecture dependency direction: `Presentation -> Application -> Domain`.
2. `crates/domain` must never depend on UI, HTTP frameworks, database drivers, or AI provider SDKs.
3. No circular crate dependencies.
4. Every tool execution request from an AI model must pass `ToolPermissionEngine`, `ToolApprovalEngine`, `ExecutionSandbox`, and `ToolAuditEngine`.
5. Never commit API keys, tokens, or secrets.

## Verification Before Opening a PR
- Run `python3 tools/scripts/verify_architecture.py`
- Run `python3 tools/database/verify_sqlite.py`
- Run `node tests/contract/verify_contracts.mjs`
- Run `cargo fmt --check`, `cargo clippy --all-targets`, and `cargo test --workspace` (when Rust toolchain is installed)
- Run `pnpm lint && pnpm typecheck && pnpm test` (when Node dependencies are installed)
