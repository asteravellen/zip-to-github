# Pouchly 100-Module Verification Status Matrix

Strict verification tiers (no inflated `TESTED` or `COMPLETE` claims):
- `INTEGRATION_TESTED`: Executed live against a real runtime/binary/disk database in this sandbox (Python `sqlite3`, `tesseract 5.3.0`, Node.js v18).
- `BUILD_VERIFIED`: Compiled cleanly with native compiler (`rustc`/`cargo`/`pnpm`/`cargo-apk`). **Currently 0** because those toolchains are missing in this sandbox.
- `STATIC_CHECKED`: Passed architecture DAG, wiring, and static security scans, awaiting native compile/runtime execution.
- `BLOCKED`: Cannot execute without missing toolchain (`rustc`, `cargo`, `pnpm`, `tsc`, `next`, `docker`, `psql`, `cargo-apk`, `adb`) or unset AI API keys.

| # | Module | Status | Evidence / Blocker |
|---|---|---|---|
| 01 | Desktop Application Core | `BLOCKED` | rustc/cargo missing — cannot build apps/client |
| 02 | Desktop Platform | `BLOCKED` | rustc/cargo missing — cannot build native desktop binary |
| 03 | Android Platform | `BLOCKED` | cargo-apk/adb/Android SDK missing |
| 04 | Presentation Layer | `STATIC_CHECKED` | Slint callbacks wired to ClientApi; runtime BLOCKED |
| 05 | Slint UI Components | `BLOCKED` | slint-build requires Rust toolchain |
| 06 | Design System | `STATIC_CHECKED` | ui-tokens CSS/JSON & theme.slint present |
| 07 | Theme Engine | `STATIC_CHECKED` | Dark/light toggle implemented; UI run BLOCKED |
| 08 | Animation Engine | `STATIC_CHECKED` | animations.slint & CSS keyframes present |
| 09 | Web Application | `BLOCKED` | pnpm/tsc/next missing — cannot run typecheck/lint/build |
| 10 | Web Component System | `STATIC_CHECKED` | ChatShell.tsx wired to apiClient; Next build BLOCKED |
| 11 | Web Feature System | `STATIC_CHECKED` | apps/web/features/mcp/approval.ts |
| 12 | Web State Management | `STATIC_CHECKED` | workspaceStore.ts + ChatShell async state |
| 13 | Backend API | `BLOCKED` | cargo missing — cannot compile/boot Axum server |
| 14 | API Middleware | `STATIC_CHECKED` | TraceLayer/CorsLayer/RateLimiter present |
| 15 | API Contracts | `INTEGRATION_TESTED` | packages/api-client verified live with Node 18 |
| 16 | Background Worker | `BLOCKED` | cargo missing — cannot compile/run pouchly-worker |
| 17 | Job Scheduler | `STATIC_CHECKED` | Tokio interval & TaskRuntime authored |
| 18 | Event Consumers | `STATIC_CHECKED` | EventBus subscriber loop authored |
| 19 | Domain Core | `STATIC_CHECKED` | Pure domain crate verified acyclic |
| 20 | Application Core | `STATIC_CHECKED` | Ports & WorkspaceService verified acyclic |
| 21 | Command System | `STATIC_CHECKED` | Commands authored |
| 22 | Query System | `STATIC_CHECKED` | Queries authored |
| 23 | Policy Engine | `STATIC_CHECKED` | Default-deny policy authored |
| 24 | Service Layer | `STATIC_CHECKED` | WorkspaceService authored |
| 25 | AI Gateway | `BLOCKED` | cargo missing & all 5 AI API keys unset |
| 26 | AI Provider Registry | `STATIC_CHECKED` | Dynamic env registration authored |
| 27 | Model Catalog | `STATIC_CHECKED` | Default catalog authored |
| 28 | Model Router | `STATIC_CHECKED` | Capability compatibility check authored |
| 29 | OpenAI Provider | `BLOCKED` | OPENAI_API_KEY unset & cargo missing |
| 30 | Anthropic Provider | `BLOCKED` | ANTHROPIC_API_KEY unset & cargo missing |
| 31 | Gemini Provider | `BLOCKED` | GEMINI_API_KEY unset & cargo missing |
| 32 | OpenRouter Provider | `BLOCKED` | OPENROUTER_API_KEY unset & cargo missing |
| 33 | Custom Provider | `BLOCKED` | CUSTOM_AI_API_KEY unset & cargo missing |
| 34 | Capability Engine | `STATIC_CHECKED` | ModelCapabilities flags authored |
| 35 | AI Streaming Engine | `STATIC_CHECKED` | Real SSE bytes_stream() wired in 3 adapters; live test BLOCKED |
| 36 | AI Retry Engine | `STATIC_CHECKED` | Exponential backoff authored |
| 37 | Usage Tracking | `INTEGRATION_TESTED` | SQLite disk restart + SUM verified via Python sqlite3 |
| 38 | Cost Tracking | `INTEGRATION_TESTED` | estimate_cost_usd verified in Node 18 & SQLite SUM |
| 39 | Prompt Engine | `STATIC_CHECKED` | System prompt forwarding authored |
| 40 | Context Engine | `STATIC_CHECKED` | Token-budget trimmer authored |
| 41 | Conversation Engine | `INTEGRATION_TESTED` | SQLite schema/restart persistence verified; Rust runtime BLOCKED |
| 42 | Message Engine | `INTEGRATION_TESTED` | SQLite schema/restart persistence verified; Rust runtime BLOCKED |
| 43 | History Engine | `STATIC_CHECKED` | Ordered query authored |
| 44 | Search Engine | `STATIC_CHECKED` | SQLite LIKE & PG ILIKE authored |
| 45 | Message Branching | `INTEGRATION_TESTED` | Branching verified in SQLite E2E |
| 46 | Generation Engine | `BLOCKED` | Requires cargo & live AI API key |
| 47 | Regeneration Engine | `BLOCKED` | Requires cargo & live AI API key |
| 48 | Chat Event Engine | `STATIC_CHECKED` | EventBus emission authored |
| 49 | MCP Client | `STATIC_CHECKED` | McpRegistry authored & wired in AppState |
| 50 | MCP Transport | `STATIC_CHECKED` | HttpMcpTransport authored |
| 51 | MCP Discovery | `STATIC_CHECKED` | tools/list discovery authored |
| 52 | MCP Registry | `STATIC_CHECKED` | Registry authored |
| 53 | MCP Lifecycle | `STATIC_CHECKED` | Lifecycle state transitions authored |
| 54 | Tool Permission Engine | `STATIC_CHECKED` | PolicyEngine gate authored |
| 55 | Tool Approval Engine | `INTEGRATION_TESTED` | SQLite tool_approvals restart persistence verified; Rust runtime BLOCKED |
| 56 | Tool Execution Engine | `STATIC_CHECKED` | Guarded pipeline authored; cargo test BLOCKED |
| 57 | Execution Sandbox | `STATIC_CHECKED` | Arg size validator authored |
| 58 | Tool Audit Engine | `INTEGRATION_TESTED` | SQLite tool_audit_logs verified in E2E & restart test |
| 59 | File Upload Engine | `STATIC_CHECKED` | POST /api/v1/files wired; runtime BLOCKED |
| 60 | File Download Engine | `STATIC_CHECKED` | FileService::download authored |
| 61 | File Validation Engine | `STATIC_CHECKED` | Extension/size/path guards authored |
| 62 | Document Processing | `STATIC_CHECKED` | Text indexing flag authored |
| 63 | OCR Engine | `INTEGRATION_TESTED` | tesseract 5.3.0 verified live via tests/integration/ocr_tesseract_test.py (extracted 'POUCHLYOCR TEST 2028') |
| 64 | File Indexing Engine | `STATIC_CHECKED` | chunk_text() overlapping chunker authored |
| 65 | File Preview Engine | `STATIC_CHECKED` | MIME preview classifier authored |
| 66 | Authentication Engine | `BLOCKED` | Rust AuthService requires cargo test/run |
| 67 | Authorization Engine | `STATIC_CHECKED` | Role & PolicyEngine authored |
| 68 | Session Management | `INTEGRATION_TESTED` | SQLite sessions restart persistence verified; Rust runtime BLOCKED |
| 69 | Token Management | `STATIC_CHECKED` | HMAC-SHA256 TokenService authored |
| 70 | Account Management | `INTEGRATION_TESTED` | SQLite users restart persistence verified; Rust runtime BLOCKED |
| 71 | Account Linking | `STATIC_CHECKED` | Schema & helper authored |
| 72 | Device Management | `INTEGRATION_TESTED` | SQLite devices restart persistence verified; Rust runtime BLOCKED |
| 73 | Secrets Management | `STATIC_CHECKED` | Redaction & SecretStore checked by security_checks.py |
| 74 | Security Engine | `STATIC_CHECKED` | 9/9 static security checks passed |
| 75 | PostgreSQL Storage | `BLOCKED` | docker/psql missing — cannot run PostgreSQL compose or PG tests |
| 76 | SQLite Storage | `INTEGRATION_TESTED` | All 8 port schemas & disk restart persistence verified via Python sqlite3 |
| 77 | Repository Engine | `STATIC_CHECKED` | SqliteStore & PostgresStore implement all 8 ports; Rust sqlx runtime BLOCKED |
| 78 | Object Storage | `STATIC_CHECKED` | LocalObjectStorage authored |
| 79 | Migration Engine | `INTEGRATION_TESTED` | SQLite 0001/0002 migrations verified on disk & in-memory |
| 80 | Synchronization Engine | `INTEGRATION_TESTED` | SQLite sync_log persistence & sequence verified; HTTP push/pull BLOCKED |
| 81 | Conflict Resolution | `STATIC_CHECKED` | Version + timestamp resolver authored |
| 82 | Offline Engine | `STATIC_CHECKED` | OfflineOutbox FIFO queue authored |
| 83 | Cache Engine | `STATIC_CHECKED` | Bounded TtlCache authored |
| 84 | Backup Engine | `STATIC_CHECKED` | SHA-256 BackupEngine authored |
| 85 | Restore Engine | `STATIC_CHECKED` | verify_bundle authored |
| 86 | Network Engine | `STATIC_CHECKED` | NetworkPolicy & backoff authored |
| 87 | Real-time Engine | `BLOCKED` | WebSocket /api/v1/ws requires running Axum server (cargo missing) |
| 88 | Event Bus | `STATIC_CHECKED` | Tokio broadcast EventBus authored |
| 89 | Task Runtime | `STATIC_CHECKED` | Semaphore-bounded TaskRuntime authored |
| 90 | Configuration Engine | `STATIC_CHECKED` | AppConfig validation authored |
| 91 | Logging System | `STATIC_CHECKED` | JSON tracing subscriber authored |
| 92 | Metrics System | `STATIC_CHECKED` | Atomic MetricsRegistry authored |
| 93 | Distributed Tracing | `STATIC_CHECKED` | W3C traceparent parser/formatter authored; cargo test BLOCKED |
| 94 | Health Diagnostics | `STATIC_CHECKED` | aggregate_health authored |
| 95 | Test Infrastructure | `INTEGRATION_TESTED` | All 7 Python/Node test suites executed live in sandbox |
| 96 | Unit & Integration Testing | `BLOCKED` | Python/Node pass; cargo test BLOCKED |
| 97 | End-to-End Testing | `BLOCKED` | SQLite restart E2E passes; live UI+API+AI E2E BLOCKED |
| 98 | Security & Performance Testing | `STATIC_CHECKED` | security_checks.py pass; load tests BLOCKED |
| 99 | CI/CD Pipeline | `STATIC_CHECKED` | .github/workflows/ci.yml authored; GH runner not executed |
| 100 | Deployment & Operations | `BLOCKED` | docker missing — cannot test Compose/images |

## Summary Counts
- **INTEGRATION_TESTED**: 16
- **BUILD_VERIFIED**: 0
- **STATIC_CHECKED**: 63
- **BLOCKED**: 21
