# Pouchly Entity-Relationship Overview

```mermaid
erDiagram
    users ||--o{ devices : owns
    users ||--o{ sessions : authenticates
    users ||--o{ linked_accounts : links
    users ||--o{ workspace_members : joins
    workspaces ||--o{ workspace_members : has
    workspaces ||--o{ projects : contains
    workspaces ||--o{ conversations : contains
    workspaces ||--o{ attachments : stores
    workspaces ||--o{ mcp_servers : registers
    conversations ||--o{ messages : contains
    conversations ||--o{ message_branches : branches
    mcp_servers ||--o{ tool_approvals : requests
    workspaces ||--o{ sync_log : tracks
```
