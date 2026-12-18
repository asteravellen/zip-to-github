pub mod postgres_repo;
pub mod sqlite_repo;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pouchly_application::ObjectStoragePort;
use pouchly_domain::{Conversation, Message, Project, Workspace};
use pouchly_error::{PouchlyError, PouchlyResult};
use pouchly_security::{sha256_hex, validate_safe_relative_path};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, SqlitePool};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Initializes a SQLite pool with foreign keys enforced (Module 76).
pub async fn connect_sqlite(url: &str, max_connections: u32) -> PouchlyResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str(url)
        .map_err(|e| PouchlyError::storage(format!("invalid sqlite url: {e}")))?
        .create_if_missing(true)
        .foreign_keys(true);
    SqlitePoolOptions::new()
        .max_connections(max_connections.max(1))
        .connect_with(options)
        .await
        .map_err(|e| PouchlyError::storage(format!("sqlite connect failed: {e}")))
}

/// Initializes a PostgreSQL connection pool (Module 75).
pub async fn connect_postgres(url: &str, max_connections: u32) -> PouchlyResult<PgPool> {
    PgPoolOptions::new()
        .max_connections(max_connections.max(1))
        .connect(url)
        .await
        .map_err(|e| PouchlyError::storage(format!("postgres connect failed: {e}")))
}

/// Runs versioned SQLite SQL scripts in order (Module 79).
pub async fn run_sqlite_migrations(pool: &SqlitePool) -> PouchlyResult<()> {
    let init = include_str!("../../../backend/migrations/sqlite/0001_init.sql");
    let indexes = include_str!("../../../backend/migrations/sqlite/0002_indexes_and_sync.sql");
    sqlx::raw_sql(init)
        .execute(pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("sqlite migration 0001 failed: {e}")))?;
    sqlx::raw_sql(indexes)
        .execute(pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("sqlite migration 0002 failed: {e}")))?;
    Ok(())
}

/// Runs versioned PostgreSQL SQL scripts in order (Module 79).
pub async fn run_postgres_migrations(pool: &PgPool) -> PouchlyResult<()> {
    let init = include_str!("../../../backend/migrations/postgres/0001_init.sql");
    let indexes = include_str!("../../../backend/migrations/postgres/0002_indexes_and_sync.sql");
    sqlx::raw_sql(init)
        .execute(pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("postgres migration 0001 failed: {e}")))?;
    sqlx::raw_sql(indexes)
        .execute(pool)
        .await
        .map_err(|e| PouchlyError::storage(format!("postgres migration 0002 failed: {e}")))?;
    Ok(())
}

/// Local filesystem object storage guarded against path traversal (Module 78).
#[derive(Debug, Clone)]
pub struct LocalObjectStorage {
    root: PathBuf,
}

impl LocalObjectStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn resolve_path(&self, key: &str) -> PouchlyResult<PathBuf> {
        let safe = validate_safe_relative_path(key)?;
        Ok(self.root.join(Path::new(&safe)))
    }
}

#[async_trait]
impl ObjectStoragePort for LocalObjectStorage {
    async fn put_object(&self, key: &str, bytes: &[u8]) -> PouchlyResult<()> {
        let target = self.resolve_path(key)?;
        if let Some(parent) = target.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| PouchlyError::storage(format!("mkdir failed: {e}")))?;
        }
        tokio::fs::write(&target, bytes)
            .await
            .map_err(|e| PouchlyError::storage(format!("object write failed: {e}")))
    }

    async fn get_object(&self, key: &str) -> PouchlyResult<Vec<u8>> {
        let target = self.resolve_path(key)?;
        tokio::fs::read(&target)
            .await
            .map_err(|e| PouchlyError::not_found("object", &format!("{key}: {e}")))
    }

    async fn delete_object(&self, key: &str) -> PouchlyResult<()> {
        let target = self.resolve_path(key)?;
        if target.exists() {
            tokio::fs::remove_file(&target)
                .await
                .map_err(|e| PouchlyError::storage(format!("object delete failed: {e}")))?;
        }
        Ok(())
    }
}

/// Portable workspace backup archive with SHA-256 checksum (Modules 84, 85).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupBundle {
    pub schema_version: u32,
    pub created_at: DateTime<Utc>,
    pub workspaces: Vec<Workspace>,
    pub projects: Vec<Project>,
    pub conversations: Vec<Conversation>,
    pub messages: Vec<Message>,
    pub sha256_checksum: String,
}

pub struct BackupEngine;

impl BackupEngine {
    pub fn create_bundle(
        workspaces: Vec<Workspace>,
        projects: Vec<Project>,
        conversations: Vec<Conversation>,
        messages: Vec<Message>,
    ) -> PouchlyResult<BackupBundle> {
        let mut bundle = BackupBundle {
            schema_version: 1,
            created_at: Utc::now(),
            workspaces,
            projects,
            conversations,
            messages,
            sha256_checksum: String::new(),
        };
        let payload = serde_json::to_vec(&(&bundle.workspaces, &bundle.projects, &bundle.conversations, &bundle.messages))
            .map_err(|e| PouchlyError::internal(format!("backup serialize failed: {e}")))?;
        bundle.sha256_checksum = sha256_hex(&payload);
        Ok(bundle)
    }

    pub fn verify_bundle(bundle: &BackupBundle) -> PouchlyResult<()> {
        if bundle.schema_version != 1 {
            return Err(PouchlyError::validation("unsupported backup schema_version"));
        }
        let payload = serde_json::to_vec(&(&bundle.workspaces, &bundle.projects, &bundle.conversations, &bundle.messages))
            .map_err(|e| PouchlyError::internal(format!("backup serialize failed: {e}")))?;
        let computed = sha256_hex(&payload);
        if computed != bundle.sha256_checksum {
            return Err(PouchlyError::validation("backup checksum mismatch"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_bundle_verifies_and_detects_tampering() {
        let ws = Workspace::new("Test", "usr_1").unwrap();
        let mut bundle = BackupEngine::create_bundle(vec![ws], vec![], vec![], vec![]).unwrap();
        assert!(BackupEngine::verify_bundle(&bundle).is_ok());
        bundle.workspaces[0].name = "Tampered".to_string();
        assert!(BackupEngine::verify_bundle(&bundle).is_err());
    }
}
