//! Profil utilisateur, jeton push, désactivation du compte.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult, Body},
    modules::{audit, identity, reputation},
    state::AppState,
};
use axum::{extract::State, http::StatusCode, Json};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Profile {
    pub id: Uuid,
    pub phone: String,
    pub full_name: String,
    pub city: Option<String>,
    pub role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize, ToSchema)]
pub struct ProfileUpdate {
    pub full_name: String,
    pub city: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct PushToken {
    pub token: String,
}

#[derive(Deserialize, ToSchema)]
pub struct Deactivate {
    pub pin: String,
}

async fn load(state: &AppState, id: Uuid) -> AppResult<Profile> {
    Ok(sqlx::query_as::<_, Profile>("SELECT id, phone, full_name, city, role, created_at FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&state.db)
        .await?)
}

#[utoipa::path(get, path = "/me", tag = "users", responses((status = 200, body = Profile)))]
async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Profile>> {
    Ok(Json(load(&state, user.id).await?))
}

#[utoipa::path(patch, path = "/me", tag = "users", request_body = ProfileUpdate, responses((status = 200, body = Profile)))]
async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Body(req): Body<ProfileUpdate>,
) -> AppResult<Json<Profile>> {
    let name = req.full_name.split_whitespace().collect::<Vec<_>>().join(" ");
    let city = req.city.as_deref().map(str::trim).filter(|c| !c.is_empty());
    if !(2..=80).contains(&name.chars().count()) || city.is_some_and(|c| c.chars().count() > 80) {
        return Err(AppError::invalid("Nom ou ville invalide."));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE users SET full_name = $2, city = $3, updated_at = now() WHERE id = $1")
        .bind(user.id)
        .bind(&name)
        .bind(city)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "profile.update", "user", user.id, json!({})).await?;
    tx.commit().await?;
    Ok(Json(load(&state, user.id).await?))
}

#[utoipa::path(put, path = "/me/push-token", tag = "users", request_body = PushToken, responses((status = 204)))]
async fn push_token(State(state): State<AppState>, user: AuthUser, Body(req): Body<PushToken>) -> AppResult<StatusCode> {
    if req.token.len() > 4096 {
        return Err(AppError::invalid("Jeton invalide."));
    }
    sqlx::query("UPDATE devices SET push_token = $2 WHERE id = (SELECT device_id FROM sessions WHERE id = $1)")
        .bind(user.session_id)
        .bind(req.token)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/me/reputation", tag = "reputation", responses((status = 200, body = reputation::Reputation)))]
async fn my_reputation(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<reputation::Reputation>> {
    Ok(Json(reputation::compute(&state.db, user.id).await?))
}

#[utoipa::path(post, path = "/me/deactivate", tag = "users", request_body = Deactivate,
    responses((status = 204), (status = 409, description = "Engagements en cours")))]
async fn deactivate(State(state): State<AppState>, user: AuthUser, Body(req): Body<Deactivate>) -> AppResult<StatusCode> {
    identity::check_own_pin(&state, user.id, req.pin).await?;
    let mut tx = state.db.begin().await?;
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE").bind(user.id).execute(&mut *tx).await?;
    let engaged: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM memberships m JOIN tontines t ON t.id = m.tontine_id
            WHERE m.user_id = $1 AND m.status = 'active' AND t.status IN ('pending','active','suspended'))",
    )
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    if engaged {
        return Err(AppError::conflict(
            "active_commitments",
            "Terminez ou quittez vos tontines en cours avant de désactiver le compte.",
        ));
    }
    sqlx::query("UPDATE users SET status = 'deactivated', updated_at = now() WHERE id = $1")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE memberships SET status = 'left' WHERE user_id = $1 AND status = 'pending'")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    identity::revoke_all_sessions(&mut tx, user.id, "deactivated").await?;
    audit::record(&mut tx, Some(user.id), "account.deactivate", "user", user.id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(me, update_me))
        .routes(routes!(push_token))
        .routes(routes!(my_reputation))
        .routes(routes!(deactivate))
}
