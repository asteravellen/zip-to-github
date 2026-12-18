# Pouchly Architecture Overview

Pouchly follows Clean Architecture + DDD + Ports & Adapters inside a single Rust workspace + TypeScript monorepo.

```
Presentation (apps/client, apps/web)
        |
        v
Application (crates/application, crates/chat, crates/tool-executor, crates/files, crates/sync)
        |
        +--> Domain (crates/domain)
        +--> Contracts (crates/contracts)
        +--> Infrastructure Adapters (crates/storage, crates/ai, crates/integrations/mcp, crates/identity, crates/network, crates/cache, crates/event-bus, crates/task-runtime, crates/observability)
```
