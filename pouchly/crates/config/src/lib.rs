use pouchly_error::{PouchlyError, PouchlyResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Development,
    Staging,
    Production,
}

impl Environment {
    pub fn parse(raw: &str) -> PouchlyResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dev" | "development" => Ok(Self::Development),
            "staging" => Ok(Self::Staging),
            "prod" | "production" => Ok(Self::Production),
            other => Err(PouchlyError::config(format!("unknown POUCHLY_ENV: {other}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseBackend {
    Sqlite,
    Postgres,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub env: Environment,
    pub bind_addr: String,
    pub public_url: String,
    pub log_level: String,
    pub database: DatabaseConfig,
    pub security: SecurityConfig,
    pub storage: StorageConfig,
    pub mcp: McpConfig,
    pub ai: AiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    pub backend: DatabaseBackend,
    pub sqlite_url: String,
    pub postgres_url: Option<String>,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    pub jwt_secret: String,
    pub encryption_key: String,
    pub allowed_origins: Vec<String>,
    pub access_token_ttl_secs: u64,
    pub refresh_token_ttl_secs: u64,
    pub rate_limit_per_minute: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub object_storage_dir: String,
    pub max_upload_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConfig {
    pub request_timeout_ms: u64,
    pub sandbox_mode: String,
    pub allow_stdio_servers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub default_timeout_ms: u64,
    pub max_retries: u32,
    pub base_backoff_ms: u64,
}

impl AppConfig {
    /// Load configuration from process environment variables.
    pub fn from_env() -> PouchlyResult<Self> {
        let map: HashMap<String, String> = std::env::vars().collect();
        Self::from_map(&map)
    }

    /// Load and validate configuration from a key-value map (test-friendly).
    pub fn from_map(vars: &HashMap<String, String>) -> PouchlyResult<Self> {
        let get = |key: &str| vars.get(key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());

        let env = match get("POUCHLY_ENV") {
            Some(raw) => Environment::parse(&raw)?,
            None => Environment::Development,
        };

        let backend = match get("POUCHLY_DB_BACKEND").as_deref() {
            Some("postgres") => DatabaseBackend::Postgres,
            Some("sqlite") | None => DatabaseBackend::Sqlite,
            Some(other) => {
                return Err(PouchlyError::config(format!(
                    "unsupported POUCHLY_DB_BACKEND: {other}"
                )));
            }
        };

        let max_upload_bytes = parse_u64(&vars, "POUCHLY_MAX_UPLOAD_BYTES", 25 * 1024 * 1024)?;
        let max_connections = parse_u64(&vars, "POUCHLY_DB_MAX_CONNECTIONS", 10)? as u32;
        let mcp_timeout_ms = parse_u64(&vars, "POUCHLY_MCP_TIMEOUT_MS", 15_000)?;
        let ai_timeout_ms = parse_u64(&vars, "POUCHLY_AI_TIMEOUT_MS", 60_000)?;
        let ai_max_retries = parse_u64(&vars, "POUCHLY_AI_MAX_RETRIES", 3)? as u32;
        let rate_limit = parse_u64(&vars, "POUCHLY_RATE_LIMIT_PER_MINUTE", 120)? as u32;

        let allowed_origins = get("POUCHLY_ALLOWED_ORIGINS")
            .map(|s| {
                s.split(',')
                    .map(|item| item.trim().to_string())
                    .filter(|item| !item.is_empty())
                    .collect()
            })
            .unwrap_or_else(|| vec!["http://localhost:3000".to_string()]);

        let config = Self {
            env,
            bind_addr: get("POUCHLY_BIND_ADDR").unwrap_or_else(|| "127.0.0.1:8080".to_string()),
            public_url: get("POUCHLY_PUBLIC_URL").unwrap_or_else(|| "http://localhost:8080".to_string()),
            log_level: get("POUCHLY_LOG_LEVEL").unwrap_or_else(|| "info".to_string()),
            database: DatabaseConfig {
                backend,
                sqlite_url: get("POUCHLY_SQLITE_URL")
                    .unwrap_or_else(|| "sqlite://./data/pouchly.db?mode=rwc".to_string()),
                postgres_url: get("POUCHLY_POSTGRES_URL"),
                max_connections,
            },
            security: SecurityConfig {
                jwt_secret: get("POUCHLY_JWT_SECRET")
                    .unwrap_or_else(|| "dev-only-jwt-secret-change-in-production-32bytes".to_string()),
                encryption_key: get("POUCHLY_ENCRYPTION_KEY")
                    .unwrap_or_else(|| "dev-only-encryption-key-change-in-prod-32b".to_string()),
                allowed_origins,
                access_token_ttl_secs: parse_u64(&vars, "POUCHLY_ACCESS_TOKEN_TTL_SECS", 900)?,
                refresh_token_ttl_secs: parse_u64(&vars, "POUCHLY_REFRESH_TOKEN_TTL_SECS", 2_592_000)?,
                rate_limit_per_minute: rate_limit,
            },
            storage: StorageConfig {
                object_storage_dir: get("POUCHLY_OBJECT_STORAGE_DIR")
                    .unwrap_or_else(|| "./data/objects".to_string()),
                max_upload_bytes,
            },
            mcp: McpConfig {
                request_timeout_ms: mcp_timeout_ms,
                sandbox_mode: get("POUCHLY_MCP_SANDBOX_MODE").unwrap_or_else(|| "strict".to_string()),
                allow_stdio_servers: get("POUCHLY_MCP_ALLOW_STDIO")
                    .map(|v| v == "true" || v == "1")
                    .unwrap_or(false),
            },
            ai: AiConfig {
                default_timeout_ms: ai_timeout_ms,
                max_retries: ai_max_retries,
                base_backoff_ms: parse_u64(&vars, "POUCHLY_AI_BASE_BACKOFF_MS", 250)?,
            },
        };

        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> PouchlyResult<()> {
        if self.database.max_connections == 0 {
            return Err(PouchlyError::config("max_connections must be > 0"));
        }
        if self.database.backend == DatabaseBackend::Postgres && self.database.postgres_url.is_none() {
            return Err(PouchlyError::config(
                "POUCHLY_POSTGRES_URL is required when backend=postgres",
            ));
        }
        if self.storage.max_upload_bytes == 0 {
            return Err(PouchlyError::config("max_upload_bytes must be > 0"));
        }
        if self.security.jwt_secret.len() < 32 {
            return Err(PouchlyError::config("POUCHLY_JWT_SECRET must be at least 32 characters"));
        }
        if self.env == Environment::Production {
            if self.security.jwt_secret.starts_with("dev-only-")
                || self.security.jwt_secret.contains("CHANGE_ME")
            {
                return Err(PouchlyError::config(
                    "production requires a real POUCHLY_JWT_SECRET",
                ));
            }
            if self.security.encryption_key.starts_with("dev-only-")
                || self.security.encryption_key.contains("CHANGE_ME")
            {
                return Err(PouchlyError::config(
                    "production requires a real POUCHLY_ENCRYPTION_KEY",
                ));
            }
            if self.mcp.sandbox_mode != "strict" {
                return Err(PouchlyError::config(
                    "production requires POUCHLY_MCP_SANDBOX_MODE=strict",
                ));
            }
        }
        Ok(())
    }
}

fn parse_u64(vars: &HashMap<String, String>, key: &str, default: u64) -> PouchlyResult<u64> {
    match vars.get(key).map(|v| v.trim()).filter(|v| !v.is_empty()) {
        Some(raw) => raw
            .parse::<u64>()
            .map_err(|e| PouchlyError::config(format!("invalid integer for {key}: {e}"))),
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_valid_dev_defaults() {
        let cfg = AppConfig::from_map(&HashMap::new()).expect("default config should succeed");
        assert_eq!(cfg.env, Environment::Development);
        assert_eq!(cfg.database.backend, DatabaseBackend::Sqlite);
    }

    #[test]
    fn rejects_dev_secret_in_production() {
        let mut vars = HashMap::new();
        vars.insert("POUCHLY_ENV".to_string(), "production".to_string());
        let err = AppConfig::from_map(&vars).unwrap_err();
        assert!(err.message.contains("POUCHLY_JWT_SECRET"));
    }

    #[test]
    fn rejects_postgres_without_url() {
        let mut vars = HashMap::new();
        vars.insert("POUCHLY_DB_BACKEND".to_string(), "postgres".to_string());
        let err = AppConfig::from_map(&vars).unwrap_err();
        assert!(err.message.contains("POUCHLY_POSTGRES_URL"));
    }
}
