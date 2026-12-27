//! Jetons d'accès courts (JWT) adossés à une session serveur révocable.
use crate::{
    error::{AppError, AppResult},
    state::AppState,
};
use axum::{extract::FromRequestParts, http::request::Parts};
use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
struct AccessClaims {
    sub: Uuid,
    sid: Uuid,
    exp: i64,
    aud: String,
}

/// Preuve de possession d'un numéro, délivrée après un OTP correct.
#[derive(Serialize, Deserialize)]
pub struct VerificationClaims {
    pub phone: String,
    pub purpose: String,
    pub otp_id: Uuid,
    exp: i64,
    aud: String,
}

fn sign<T: Serialize>(state: &AppState, claims: &T) -> AppResult<String> {
    let key = EncodingKey::from_secret(state.config.jwt_secret.as_bytes()).map_err(AppError::internal)?;
    encode(&Header::new(Algorithm::HS256), claims, &key)
        .map_err(AppError::internal)
}

fn read<T: DeserializeOwned>(state: &AppState, token: &str, audience: &str) -> Option<T> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_audience(&[audience]);
    validation.leeway = 0;
    let key = DecodingKey::from_secret(state.config.jwt_secret.as_bytes()).ok()?;
    decode::<T>(token, &key, &validation)
        .ok()
        .map(|d| d.claims)
}

pub fn access_token(state: &AppState, user: Uuid, session: Uuid) -> AppResult<String> {
    let exp = Utc::now().timestamp() + state.config.access_ttl_secs;
    sign(state, &AccessClaims { sub: user, sid: session, exp, aud: "access".into() })
}

pub fn verification_token(state: &AppState, phone: &str, purpose: &str, otp_id: Uuid) -> AppResult<String> {
    let exp = Utc::now().timestamp() + 600;
    sign(state, &VerificationClaims { phone: phone.into(), purpose: purpose.into(), otp_id, exp, aud: "verify".into() })
}

pub fn read_verification(state: &AppState, token: &str, purpose: &str) -> AppResult<VerificationClaims> {
    read::<VerificationClaims>(state, token, "verify")
        .filter(|c| c.purpose == purpose)
        .ok_or_else(|| AppError::unauthorized("verification_expired", "Vérification expirée. Demandez un nouveau code."))
}

/// Utilisateur authentifié. Rôle et statut sont relus en base à chaque requête.
#[derive(Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub session_id: Uuid,
    pub role: String,
}

impl AuthUser {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
    pub fn require_admin(&self) -> AppResult<()> {
        if self.is_admin() { Ok(()) } else { Err(AppError::forbidden()) }
    }
    pub fn is_arbiter(&self) -> bool {
        self.role == "arbiter" || self.is_admin()
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let rejected = || AppError::unauthorized("session_expired", "Votre session a expiré. Reconnectez-vous.");
        let token = parts
            .headers
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .ok_or_else(rejected)?;
        let claims: AccessClaims = read(state, token, "access").ok_or_else(rejected)?;
        let role: Option<String> = sqlx::query_scalar(
            "SELECT u.role FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.id = $1 AND u.id = $2 AND s.revoked_at IS NULL AND s.expires_at > now() AND u.status = 'active'",
        )
        .bind(claims.sid)
        .bind(claims.sub)
        .fetch_optional(&state.db)
        .await?;
        Ok(AuthUser { id: claims.sub, session_id: claims.sid, role: role.ok_or_else(rejected)? })
    }
}
