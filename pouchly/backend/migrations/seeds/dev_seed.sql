INSERT OR IGNORE INTO users (id, email, display_name, password_hash, is_active, created_at, updated_at)
VALUES ('usr_demo', 'demo@pouchly.local', 'Demo User', '!DISABLED_SEED_ACCOUNT!', 0, '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z');

INSERT OR IGNORE INTO workspaces (id, name, owner_id, created_at, updated_at)
VALUES ('ws_demo', 'Personal Workspace', 'usr_demo', '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z');

INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role)
VALUES ('ws_demo', 'usr_demo', 'owner');

INSERT OR IGNORE INTO projects (id, workspace_id, name, description, default_system_prompt, created_at, updated_at)
VALUES ('prj_demo', 'ws_demo', 'General', 'Default workspace project', 'You are a concise, helpful assistant.', '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z');

INSERT OR IGNORE INTO conversations (id, workspace_id, project_id, title, provider_id, model_id, system_prompt, active_branch_id, archived, version, created_at, updated_at)
VALUES ('conv_demo', 'ws_demo', 'prj_demo', 'Welcome to Pouchly', 'openai', 'gpt-4o-mini', 'You are a concise, helpful assistant.', 'main', 0, 1, '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z');

INSERT OR IGNORE INTO messages (id, conversation_id, parent_message_id, branch_id, role, content, provider_id, model_id, attachment_ids_json, input_tokens, output_tokens, version, created_at)
VALUES ('msg_demo_1', 'conv_demo', NULL, 'main', 'user', 'Hello Pouchly!', NULL, NULL, '[]', 4, 0, 1, '2026-12-18T00:00:01Z');
