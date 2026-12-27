//! Identité & authentification : OTP, inscription, connexion, sessions, appareils.
use crate::{
    auth::{self, AuthUser},
    config::AppEnv,
    error::{AppError, AppResult, Body},
    rate_limit::ClientIp,
    modules::audit,
    security::{self, check_pin_strength, hash_pin, normalize_phone, random_token, sha256_hex, verify_pin},
    state::AppState,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

const OTP_TTL_SECS: i64 = 300;
const MAX_PIN_FAILURES: i32 = 5;

#[derive(Deserialize, ToSchema)]
pub struct OtpRequest {
    pub phone: String,
    /// register, device ou recovery
    pub purpose: String,
}

#[derive(Serialize, ToSchema)]
pub struct OtpResponse {
    /// À renvoyer avec le code : un tiers ne peut pas épuiser vos essais.
    pub challenge_id: Uuid,
    pub expires_in: i64,
    /// Présent uniquement en développement (OTP_DEV_ECHO).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_code: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct OtpVerify {
    pub challenge_id: Uuid,
    pub phone: String,
    pub purpose: String,
    pub code: String,
}

#[derive(Serialize, ToSchema)]
pub struct Verification {
    pub verification_token: String,
}

#[derive(Deserialize, ToSchema, Clone)]
pub struct DeviceInfo {
    pub uid: String,
    pub name: String,
    pub platform: String,
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub verification_token: String,
    pub full_name: String,
    pub city: Option<String>,
    pub pin: String,
    pub device: DeviceInfo,
}

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    pub phone: String,
    pub pin: String,
    pub device: DeviceInfo,
    /// Requis à la première connexion depuis un appareil (OTP « device »).
    pub verification_token: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct RecoverRequest {
    pub verification_token: String,
    pub new_pin: String,
    pub device: DeviceInfo,
}

#[derive(Deserialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePin {
    pub current_pin: String,
    pub new_pin: String,
}

#[derive(Serialize, ToSchema)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub user_id: Uuid,
    pub role: String,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct SessionView {
    pub id: Uuid,
    pub device_name: String,
    pub platform: String,
    pub last_used_at: DateTime<Utc>,
    pub current: bool,
}

fn check_purpose(purpose: &str) -> AppResult<()> {
    match purpose {
        "register" | "device" | "recovery" => Ok(()),
        _ => Err(AppError::invalid("Motif de vérification inconnu.")),
    }
}

fn otp_mac(state: &AppState, phone: &str, purpose: &str, code: &str) -> String {
    security::hmac_hex(&state.config.jwt_secret, format!("otp|{phone}|{purpose}|{code}").as_bytes())
}

#[utoipa::path(post, path = "/auth/otp/request", tag = "auth", request_body = OtpRequest,
    responses((status = 200, body = OtpResponse), (status = 429, description = "Trop de demandes")))]
async fn request_otp(
    State(state): State<AppState>,
    ClientIp(requester): ClientIp,
    Body(req): Body<OtpRequest>,
) -> AppResult<Json<OtpResponse>> {
    let phone = normalize_phone(&req.phone)?;
    check_purpose(&req.purpose)?;
    let code = format!("{:06}", rand::random_range(0..1_000_000u32));

    let mut tx = state.db.begin().await?;
    // Sérialise les demandes d'un même numéro pour que le quota tienne en concurrence.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))").bind(&phone).execute(&mut *tx).await?;
    // Quota par demandeur (un tiers n'épuise pas le vôtre) et plafond par numéro (coût SMS).
    let (mine, total): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE requester = $2 AND created_at > now() - interval '10 minutes'), count(*)
         FROM otp_codes WHERE phone = $1 AND created_at > now() - interval '1 hour'",
    )
    .bind(&phone)
    .bind(&requester)
    .fetch_one(&mut *tx)
    .await?;
    if mine >= 3 || total >= 10 {
        return Err(AppError::too_many("Trop de codes demandés. Réessayez plus tard."));
    }
    let challenge_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO otp_codes (id, phone, purpose, code_mac, expires_at, requester)
         VALUES ($1,$2,$3,$4, now() + make_interval(secs => $5), $6)",
    )
    .bind(challenge_id)
    .bind(&phone)
    .bind(&req.purpose)
    .bind(otp_mac(&state, &phone, &req.purpose, &code))
    .bind(OTP_TTL_SECS as f64)
    .bind(&requester)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    // Passerelle SMS : à brancher ici. En développement, le code est journalisé.
    if state.config.env == AppEnv::Development {
        tracing::info!(phone = %security::mask_phone(&phone), %code, "OTP (développement)");
    }
    let dev_code = state.config.otp_dev_echo.then_some(code);
    Ok(Json(OtpResponse { challenge_id, expires_in: OTP_TTL_SECS, dev_code }))
}

#[utoipa::path(post, path = "/auth/otp/verify", tag = "auth", request_body = OtpVerify,
    responses((status = 200, body = Verification), (status = 401, description = "Code incorrect ou expiré")))]
async fn verify_otp(State(state): State<AppState>, Body(req): Body<OtpVerify>) -> AppResult<Json<Verification>> {
    let phone = normalize_phone(&req.phone)?;
    check_purpose(&req.purpose)?;
    let wrong = || AppError::unauthorized("otp_invalid", "Code incorrect ou expiré.");
    // Chaque essai est compté avant la comparaison : 5 au maximum, même en parallèle.
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "UPDATE otp_codes SET attempts = attempts + 1
         WHERE id = $3 AND phone = $1 AND purpose = $2
           AND attempts < 5 AND consumed_at IS NULL AND expires_at > now()
         RETURNING id, code_mac",
    )
    .bind(&phone)
    .bind(&req.purpose)
    .bind(req.challenge_id)
    .fetch_optional(&state.db)
    .await?;
    let (id, mac) = row.ok_or_else(wrong)?;
    if otp_mac(&state, &phone, &req.purpose, req.code.trim()) != mac {
        return Err(wrong());
    }
    let consumed = sqlx::query("UPDATE otp_codes SET consumed_at = now() WHERE id = $1 AND consumed_at IS NULL")
        .bind(id)
        .execute(&state.db)
        .await?;
    if consumed.rows_affected() != 1 {
        return Err(wrong());
    }
    Ok(Json(Verification { verification_token: auth::verification_token(&state, &phone, &req.purpose, id)? }))
}

/// Une preuve OTP ne sert qu'une fois.
async fn burn_verification(conn: &mut PgConnection, otp_id: Uuid) -> AppResult<()> {
    let used = sqlx::query("UPDATE otp_codes SET used_at = now() WHERE id = $1 AND used_at IS NULL")
        .bind(otp_id)
        .execute(conn)
        .await?;
    if used.rows_affected() != 1 {
        return Err(AppError::unauthorized("verification_expired", "Vérification déjà utilisée."));
    }
    Ok(())
}

fn check_device(d: &DeviceInfo) -> AppResult<()> {
    let ok = (8..=100).contains(&d.uid.len()) && (1..=80).contains(&d.name.chars().count()) && d.platform.len() <= 20;
    if ok { Ok(()) } else { Err(AppError::invalid("Informations d'appareil invalides.")) }
}

async fn open_session(
    state: &AppState,
    conn: &mut PgConnection,
    user_id: Uuid,
    role: String,
    device: &DeviceInfo,
) -> AppResult<Tokens> {
    let device_id: Uuid = sqlx::query_scalar(
        "INSERT INTO devices (id, user_id, device_uid, name, platform) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (user_id, device_uid)
         DO UPDATE SET name = excluded.name, platform = excluded.platform, trusted = true, last_seen_at = now()
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(&device.uid)
    .bind(&device.name)
    .bind(&device.platform)
    .fetch_one(&mut *conn)
    .await?;
    let session_id = Uuid::new_v4();
    let refresh = format!("{session_id}.{}", random_token());
    sqlx::query(
        "INSERT INTO sessions (id, user_id, device_id, refresh_hash, expires_at)
         VALUES ($1,$2,$3,$4, now() + make_interval(days => $5))",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(device_id)
    .bind(sha256_hex(&refresh))
    .bind(state.config.refresh_ttl_days as i32)
    .execute(&mut *conn)
    .await?;
    audit::record(conn, Some(user_id), "session.open", "session", session_id, json!({"device": device.name})).await?;
    Ok(Tokens {
        access_token: auth::access_token(state, user_id, session_id)?,
        refresh_token: refresh,
        expires_in: state.config.access_ttl_secs,
        user_id,
        role,
    })
}

fn clean_name(name: &str) -> AppResult<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if (2..=80).contains(&name.chars().count()) && !name.chars().any(char::is_control) {
        Ok(name)
    } else {
        Err(AppError::invalid("Indiquez votre nom (2 à 80 caractères)."))
    }
}

#[utoipa::path(post, path = "/auth/register", tag = "auth", request_body = RegisterRequest,
    responses((status = 201, body = Tokens), (status = 409, description = "Numéro déjà inscrit")))]
async fn register(
    State(state): State<AppState>,
    Body(req): Body<RegisterRequest>,
) -> AppResult<(StatusCode, Json<Tokens>)> {
    let claims = auth::read_verification(&state, &req.verification_token, "register")?;
    let name = clean_name(&req.full_name)?;
    check_pin_strength(&req.pin)?;
    check_device(&req.device)?;
    let city = req.city.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let open: i64 = sqlx::query_scalar("SELECT value FROM platform_settings WHERE key = 'registrations_open'")
        .fetch_one(&state.db)
        .await?;
    if open != 1 {
        return Err(AppError::forbidden_code("registrations_closed", "Les inscriptions sont momentanément fermées."));
    }
    let pin_hash = hash_pin(req.pin.clone()).await?;
    let mut tx = state.db.begin().await?;
    burn_verification(&mut tx, claims.otp_id).await?;
    let user_id = Uuid::new_v4();
    let inserted = sqlx::query(
        "INSERT INTO users (id, phone, full_name, city, pin_hash) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (phone) DO NOTHING",
    )
    .bind(user_id)
    .bind(&claims.phone)
    .bind(&name)
    .bind(city)
    .bind(pin_hash)
    .execute(&mut *tx)
    .await?;
    if inserted.rows_affected() != 1 {
        return Err(AppError::conflict("phone_taken", "Ce numéro a déjà un compte. Connectez-vous."));
    }
    let tokens = open_session(&state, &mut tx, user_id, "user".into(), &req.device).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(tokens)))
}

#[utoipa::path(post, path = "/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 200, body = Tokens), (status = 401, description = "Identifiants incorrects"),
              (status = 403, description = "Vérification de l'appareil requise")))]
async fn login(State(state): State<AppState>, Body(req): Body<LoginRequest>) -> AppResult<Json<Tokens>> {
    let phone = normalize_phone(&req.phone)?;
    check_device(&req.device)?;
    let invalid = || AppError::unauthorized("invalid_credentials", "Numéro ou code secret incorrect.");
    let user: Option<(Uuid, String, String, String)> =
        sqlx::query_as("SELECT id, pin_hash, role, status FROM users WHERE phone = $1")
            .bind(&phone)
            .fetch_optional(&state.db)
            .await?;
    let trusted: bool = match &user {
        Some((id, ..)) => {
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM devices WHERE user_id = $1 AND device_uid = $2 AND trusted)")
                .bind(id)
                .bind(&req.device.uid)
                .fetch_one(&state.db)
                .await?
        }
        None => false,
    };
    // Même compteur et même réponse pour un numéro inconnu. Des inconnus ne verrouillent
    // jamais les appareils déjà reconnus du titulaire.
    let hash = user.as_ref().map(|u| u.1.clone());
    check_pin_attempt(&state, &throttle_key(&phone, trusted), req.pin, hash).await?;
    let (user_id, _, role, status) = user.ok_or_else(invalid)?;
    if status != "active" {
        return Err(AppError::forbidden_code("account_disabled", "Ce compte est suspendu ou désactivé."));
    }
    let mut tx = state.db.begin().await?;
    if !trusted {
        let need = || {
            AppError::forbidden_code("device_verification_required", "Nouvel appareil : confirmez avec un code SMS.")
        };
        let token = req.verification_token.as_deref().ok_or_else(need)?;
        let claims = auth::read_verification(&state, token, "device")?;
        if claims.phone != phone {
            return Err(need());
        }
        burn_verification(&mut tx, claims.otp_id).await?;
    }
    let tokens = open_session(&state, &mut tx, user_id, role, &req.device).await?;
    tx.commit().await?;
    Ok(Json(tokens))
}

/// Confirmation du code secret par un utilisateur déjà connecté.
pub async fn check_own_pin(state: &AppState, user: Uuid, pin: String) -> AppResult<()> {
    let (phone, hash): (String, String) = sqlx::query_as("SELECT phone, pin_hash FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(&state.db)
        .await?;
    check_pin_attempt(state, &throttle_key(&phone, true), pin, Some(hash)).await
}

pub fn throttle_key(phone: &str, trusted: bool) -> String {
    format!("{}:{phone}", if trusted { "trusted" } else { "untrusted" })
}

/// Compte l'essai avant de vérifier : le verrouillage résiste aux requêtes parallèles.
pub async fn check_pin_attempt(state: &AppState, key: &str, pin: String, hash: Option<String>) -> AppResult<()> {
    let locked = || AppError::too_many("Trop d'essais incorrects. Réessayez dans 15 minutes.");
    let attempts: Option<i32> = sqlx::query_scalar(
        "INSERT INTO login_throttle AS t (key, failures) VALUES ($1, 1)
         ON CONFLICT (key) DO UPDATE SET
            failures = CASE WHEN t.locked_until IS NOT NULL THEN 1 ELSE t.failures + 1 END,
            locked_until = NULL
         WHERE t.locked_until IS NULL OR t.locked_until <= now()
         RETURNING failures",
    )
    .bind(key)
    .fetch_optional(&state.db)
    .await?;
    let attempts = attempts.ok_or_else(locked)?;
    let ok = match hash {
        Some(hash) => attempts <= MAX_PIN_FAILURES && verify_pin(pin, hash).await?,
        None => {
            // Coût comparable à une vérification réelle.
            hash_pin(pin).await?;
            false
        }
    };
    if ok {
        sqlx::query("DELETE FROM login_throttle WHERE key = $1").bind(key).execute(&state.db).await?;
        return Ok(());
    }
    if attempts >= MAX_PIN_FAILURES {
        sqlx::query("UPDATE login_throttle SET locked_until = now() + interval '15 minutes' WHERE key = $1")
            .bind(key)
            .execute(&state.db)
            .await?;
        return Err(locked());
    }
    Err(AppError::unauthorized("invalid_credentials", "Numéro ou code secret incorrect."))
}

pub async fn revoke_all_sessions(conn: &mut PgConnection, user_id: Uuid, reason: &str) -> AppResult<()> {
    sqlx::query("UPDATE sessions SET revoked_at = now(), revoke_reason = $2 WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .bind(reason)
        .execute(conn)
        .await?;
    Ok(())
}

#[utoipa::path(post, path = "/auth/recover", tag = "auth", request_body = RecoverRequest,
    responses((status = 200, body = Tokens)))]
async fn recover(State(state): State<AppState>, Body(req): Body<RecoverRequest>) -> AppResult<Json<Tokens>> {
    let claims = auth::read_verification(&state, &req.verification_token, "recovery")?;
    check_pin_strength(&req.new_pin)?;
    check_device(&req.device)?;
    let pin_hash = hash_pin(req.new_pin.clone()).await?;
    let mut tx = state.db.begin().await?;
    burn_verification(&mut tx, claims.otp_id).await?;
    let user: Option<(Uuid, String)> = sqlx::query_as(
        "UPDATE users SET pin_hash = $2, updated_at = now()
         WHERE phone = $1 AND status = 'active' RETURNING id, role",
    )
    .bind(&claims.phone)
    .bind(pin_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let (user_id, role) = user.ok_or_else(AppError::not_found)?;
    revoke_all_sessions(&mut tx, user_id, "recovery").await?;
    sqlx::query("DELETE FROM login_throttle WHERE key = $1 OR key = $2")
        .bind(throttle_key(&claims.phone, true))
        .bind(throttle_key(&claims.phone, false))
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE devices SET trusted = false, push_token = NULL WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user_id), "account.recover", "user", user_id, json!({})).await?;
    let tokens = open_session(&state, &mut tx, user_id, role, &req.device).await?;
    tx.commit().await?;
    Ok(Json(tokens))
}

#[utoipa::path(post, path = "/auth/refresh", tag = "auth", request_body = RefreshRequest,
    responses((status = 200, body = Tokens), (status = 401, description = "Session invalide")))]
async fn refresh(State(state): State<AppState>, Body(req): Body<RefreshRequest>) -> AppResult<Json<Tokens>> {
    let invalid = || AppError::unauthorized("session_expired", "Votre session a expiré. Reconnectez-vous.");
    let session_id = req
        .refresh_token
        .split_once('.')
        .and_then(|(id, _)| Uuid::parse_str(id).ok())
        .ok_or_else(invalid)?;
    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT s.user_id, s.refresh_hash, u.role FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.id = $1 AND s.revoked_at IS NULL AND s.expires_at > now() AND u.status = 'active'
         FOR UPDATE OF s",
    )
    .bind(session_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (user_id, current_hash, role) = row.ok_or_else(invalid)?;
    if sha256_hex(&req.refresh_token) != current_hash {
        // Ancien jeton rejoué : on considère la session compromise.
        sqlx::query("UPDATE sessions SET revoked_at = now(), revoke_reason = 'refresh_reuse' WHERE id = $1")
            .bind(session_id)
            .execute(&mut *tx)
            .await?;
        audit::record(&mut tx, Some(user_id), "session.refresh_reuse", "session", session_id, json!({})).await?;
        tx.commit().await?;
        return Err(invalid());
    }
    let next = format!("{session_id}.{}", random_token());
    sqlx::query("UPDATE sessions SET refresh_hash = $2, last_used_at = now() WHERE id = $1")
        .bind(session_id)
        .bind(sha256_hex(&next))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(Tokens {
        access_token: auth::access_token(&state, user_id, session_id)?,
        refresh_token: next,
        expires_in: state.config.access_ttl_secs,
        user_id,
        role,
    }))
}

#[utoipa::path(post, path = "/auth/logout", tag = "auth", responses((status = 204)))]
async fn logout(State(state): State<AppState>, user: AuthUser) -> AppResult<StatusCode> {
    sqlx::query(
        "WITH s AS (UPDATE sessions SET revoked_at = now(), revoke_reason = 'logout' WHERE id = $1 RETURNING device_id)
         UPDATE devices SET push_token = NULL WHERE id IN (SELECT device_id FROM s)",
    )
    .bind(user.session_id)
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/auth/change-pin", tag = "auth", request_body = ChangePin, responses((status = 204)))]
async fn change_pin(State(state): State<AppState>, user: AuthUser, Body(req): Body<ChangePin>) -> AppResult<StatusCode> {
    check_pin_strength(&req.new_pin)?;
    check_own_pin(&state, user.id, req.current_pin).await?;
    let new_hash = hash_pin(req.new_pin).await?;
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE users SET pin_hash = $2, updated_at = now() WHERE id = $1")
        .bind(user.id)
        .bind(new_hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE sessions SET revoked_at = now(), revoke_reason = 'pin_change'
                 WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL")
        .bind(user.id)
        .bind(user.session_id)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "account.pin_change", "user", user.id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/auth/sessions", tag = "auth", responses((status = 200, body = Vec<SessionView>)))]
async fn sessions(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<SessionView>>> {
    let rows = sqlx::query_as::<_, SessionView>(
        "SELECT s.id, d.name AS device_name, d.platform, s.last_used_at, s.id = $2 AS current
         FROM sessions s JOIN devices d ON d.id = s.device_id
         WHERE s.user_id = $1 AND s.revoked_at IS NULL AND s.expires_at > now()
         ORDER BY s.last_used_at DESC",
    )
    .bind(user.id)
    .bind(user.session_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(delete, path = "/auth/sessions/{id}", tag = "auth", params(("id" = Uuid, Path)), responses((status = 204)))]
async fn revoke_session(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let mut tx = state.db.begin().await?;
    // Filtré par propriétaire : impossible de révoquer la session d'autrui.
    let device: Option<Uuid> = sqlx::query_scalar(
        "UPDATE sessions SET revoked_at = now(), revoke_reason = 'user_revoked'
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL RETURNING device_id",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await?;
    let device = device.ok_or_else(AppError::not_found)?;
    sqlx::query("UPDATE devices SET trusted = false, push_token = NULL WHERE id = $1")
        .bind(device)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(request_otp))
        .routes(routes!(verify_otp))
        .routes(routes!(register))
        .routes(routes!(login))
        .routes(routes!(recover))
        .routes(routes!(refresh))
        .routes(routes!(logout))
        .routes(routes!(change_pin))
        .routes(routes!(sessions))
        .routes(routes!(revoke_session))
}
