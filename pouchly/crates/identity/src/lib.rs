use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration, Utc};
use pouchly_application::{SessionRepository, UserRepository};
use pouchly_domain::{new_id, Device, LinkedAccount, Role, Session, User};
use pouchly_error::{PouchlyError, PouchlyResult};
use pouchly_security::{
    generate_random_token, hash_password, hmac_sign, hmac_verify, sha256_hex, verify_password,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessTokenClaims {
    pub sub: String,
    pub sid: String,
    pub did: String,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Clone)]
pub struct TokenService {
    secret: Vec<u8>,
    access_ttl_secs: u64,
    refresh_ttl_secs: u64,
}

impl TokenService {
    pub fn new(secret: impl Into<Vec<u8>>, access_ttl_secs: u64, refresh_ttl_secs: u64) -> Self {
        Self {
            secret: secret.into(),
            access_ttl_secs,
            refresh_ttl_secs,
        }
    }

    pub fn issue_access_token(&self, user_id: &str, session_id: &str, device_id: &str) -> PouchlyResult<String> {
        let now = Utc::now().timestamp();
        let claims = AccessTokenClaims {
            sub: user_id.to_string(),
            sid: session_id.to_string(),
            did: device_id.to_string(),
            iat: now,
            exp: now + self.access_ttl_secs as i64,
        };
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let payload_bytes = serde_json::to_vec(&claims)
            .map_err(|e| PouchlyError::internal(format!("token serialize failed: {e}")))?;
        let payload = URL_SAFE_NO_PAD.encode(payload_bytes);
        let signing_input = format!("{header}.{payload}");
        let signature = hmac_sign(&self.secret, signing_input.as_bytes())?;
        Ok(format!("{signing_input}.{signature}"))
    }

    pub fn verify_access_token(&self, token: &str) -> PouchlyResult<AccessTokenClaims> {
        let mut parts = token.split('.');
        let (Some(header), Some(payload), Some(sig), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(PouchlyError::unauthorized("malformed access token"));
        };
        let signing_input = format!("{header}.{payload}");
        if !hmac_verify(&self.secret, signing_input.as_bytes(), sig)? {
            return Err(PouchlyError::unauthorized("invalid token signature"));
        }
        let raw = URL_SAFE_NO_PAD
            .decode(payload)
            .map_err(|_| PouchlyError::unauthorized("invalid token payload encoding"))?;
        let claims: AccessTokenClaims = serde_json::from_slice(&raw)
            .map_err(|_| PouchlyError::unauthorized("invalid token claims"))?;
        if claims.exp < Utc::now().timestamp() {
            return Err(PouchlyError::unauthorized("access token expired"));
        }
        Ok(claims)
    }

    pub fn refresh_ttl_secs(&self) -> u64 {
        self.refresh_ttl_secs
    }

    pub fn access_ttl_secs(&self) -> u64 {
        self.access_ttl_secs
    }
}

#[derive(Debug, Clone)]
pub struct IssuedSession {
    pub user: User,
    pub device: Device,
    pub session: Session,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in_secs: u64,
}

pub struct AuthService {
    users: Arc<dyn UserRepository>,
    sessions: Arc<dyn SessionRepository>,
    tokens: TokenService,
}

impl AuthService {
    pub fn new(
        users: Arc<dyn UserRepository>,
        sessions: Arc<dyn SessionRepository>,
        tokens: TokenService,
    ) -> Self {
        Self { users, sessions, tokens }
    }

    pub async fn register(
        &self,
        email: &str,
        display_name: &str,
        password: &str,
        device_name: &str,
        platform: &str,
    ) -> PouchlyResult<IssuedSession> {
        if password.len() < 10 {
            return Err(PouchlyError::validation("password must be at least 10 characters"));
        }
        let normalized_email = email.trim().to_ascii_lowercase();
        if self.users.find_by_email(&normalized_email).await?.is_some() {
            return Err(PouchlyError::conflict("email already registered"));
        }
        let user = User::new(normalized_email, display_name, hash_password(password))?;
        self.users.insert(&user).await?;
        self.create_session_for_user(user, device_name, platform).await
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
        device_name: &str,
        platform: &str,
    ) -> PouchlyResult<IssuedSession> {
        let normalized_email = email.trim().to_ascii_lowercase();
        let user = self
            .users
            .find_by_email(&normalized_email)
            .await?
            .ok_or_else(|| PouchlyError::unauthorized("invalid email or password"))?;
        if !user.is_active || !verify_password(password, &user.password_hash) {
            return Err(PouchlyError::unauthorized("invalid email or password"));
        }
        self.create_session_for_user(user, device_name, platform).await
    }

    pub async fn refresh(&self, raw_refresh_token: &str) -> PouchlyResult<IssuedSession> {
        let hash = sha256_hex(raw_refresh_token.as_bytes());
        let old = self
            .sessions
            .find_by_refresh_hash(&hash)
            .await?
            .ok_or_else(|| PouchlyError::unauthorized("invalid refresh token"))?;
        if old.revoked || old.expires_at < Utc::now() {
            return Err(PouchlyError::unauthorized("refresh token expired or revoked"));
        }
        self.sessions.revoke_session(&old.id).await?;
        let user = self
            .users
            .find_by_id(&old.user_id)
            .await?
            .ok_or_else(|| PouchlyError::unauthorized("user no longer exists"))?;
        let device = Device {
            id: old.device_id.clone(),
            user_id: user.id.clone(),
            name: "existing-device".into(),
            platform: "unknown".into(),
            last_seen_at: Utc::now(),
            revoked: false,
        };
        let next_refresh = generate_random_token(32);
        let next_session = Session {
            id: new_id("ses"),
            user_id: user.id.clone(),
            device_id: device.id.clone(),
            refresh_token_hash: sha256_hex(next_refresh.as_bytes()),
            expires_at: Utc::now() + Duration::seconds(self.tokens.refresh_ttl_secs() as i64),
            revoked: false,
            created_at: Utc::now(),
        };
        self.sessions.insert_session(&next_session).await?;
        let access_token = self
            .tokens
            .issue_access_token(&user.id, &next_session.id, &device.id)?;
        Ok(IssuedSession {
            user,
            device,
            session: next_session,
            access_token,
            refresh_token: next_refresh,
            expires_in_secs: self.tokens.access_ttl_secs(),
        })
    }

    pub async fn logout(&self, session_id: &str) -> PouchlyResult<()> {
        self.sessions.revoke_session(session_id).await
    }

    pub fn require_role(actual: Option<Role>, minimum_write: bool) -> PouchlyResult<Role> {
        let role = actual.ok_or_else(|| PouchlyError::forbidden("missing workspace membership"))?;
        if minimum_write && !role.can_write() {
            return Err(PouchlyError::forbidden("insufficient role"));
        }
        Ok(role)
    }

    pub fn link_external_account(user_id: &str, provider: &str, subject: &str) -> PouchlyResult<LinkedAccount> {
        if provider.trim().is_empty() || subject.trim().is_empty() {
            return Err(PouchlyError::validation("provider and subject are required"));
        }
        Ok(LinkedAccount {
            id: new_id("lnk"),
            user_id: user_id.to_string(),
            provider: provider.trim().to_ascii_lowercase(),
            external_subject: subject.trim().to_string(),
            created_at: Utc::now(),
        })
    }

    async fn create_session_for_user(
        &self,
        user: User,
        device_name: &str,
        platform: &str,
    ) -> PouchlyResult<IssuedSession> {
        let device = Device {
            id: new_id("dev"),
            user_id: user.id.clone(),
            name: device_name.trim().to_string(),
            platform: platform.trim().to_ascii_lowercase(),
            last_seen_at: Utc::now(),
            revoked: false,
        };
        self.sessions.insert_device(&device).await?;
        let refresh_token = generate_random_token(32);
        let session = Session {
            id: new_id("ses"),
            user_id: user.id.clone(),
            device_id: device.id.clone(),
            refresh_token_hash: sha256_hex(refresh_token.as_bytes()),
            expires_at: Utc::now() + Duration::seconds(self.tokens.refresh_ttl_secs() as i64),
            revoked: false,
            created_at: Utc::now(),
        };
        self.sessions.insert_session(&session).await?;
        let access_token = self
            .tokens
            .issue_access_token(&user.id, &session.id, &device.id)?;
        Ok(IssuedSession {
            user,
            device,
            session,
            access_token,
            refresh_token,
            expires_in_secs: self.tokens.access_ttl_secs(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_sign_and_verify_roundtrip() {
        let svc = TokenService::new(b"test-secret-with-at-least-32-bytes!!".to_vec(), 300, 3600);
        let token = svc.issue_access_token("usr_1", "ses_1", "dev_1").unwrap();
        let claims = svc.verify_access_token(&token).unwrap();
        assert_eq!(claims.sub, "usr_1");
        assert_eq!(claims.sid, "ses_1");
        assert!(svc.verify_access_token(&format!("{token}x")).is_err());
    }
}
