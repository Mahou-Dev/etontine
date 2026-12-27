//! Notifications dans l'application, rappels d'échéance (J-3, J-1, jour J, retard).
//! La diffusion push/SMS se branche derrière `push` (voir docs/CONFIGURATION.md).
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    security::format_xof,
    state::AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Notification {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub tontine_id: Option<Uuid>,
    pub read_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct NotificationPage {
    pub items: Vec<Notification>,
    pub unread: i64,
}

#[derive(Deserialize, IntoParams)]
pub struct Page {
    pub page: Option<i64>,
}

pub struct Notice<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub tontine: Option<Uuid>,
    /// Empêche d'envoyer deux fois le même message.
    pub dedupe: &'a str,
}

pub async fn send(conn: &mut PgConnection, user: Uuid, n: &Notice<'_>) -> AppResult<bool> {
    let done = sqlx::query(
        "INSERT INTO notifications (id, user_id, kind, title, body, tontine_id, dedupe_key)
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (user_id, dedupe_key) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(n.kind)
    .bind(n.title)
    .bind(n.body)
    .bind(n.tontine)
    .bind(n.dedupe)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Notifie tous les membres actifs d'une tontine.
pub async fn send_members(conn: &mut PgConnection, tontine: Uuid, n: &Notice<'_>) -> AppResult<()> {
    let users: Vec<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM memberships WHERE tontine_id = $1 AND status = 'active'")
            .bind(tontine)
            .fetch_all(&mut *conn)
            .await?;
    for user in users {
        send(conn, user, n).await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Due {
    contribution_id: Uuid,
    user_id: Uuid,
    tontine_id: Uuid,
    name: String,
    due_date: NaiveDate,
    amount_due: i64,
    penalty_due: i64,
    penalty_type: String,
    penalty_value: i64,
    grace_days: i32,
}

pub fn penalty_for(penalty_type: &str, value: i64, amount: i64) -> i64 {
    match penalty_type {
        "fixed" => value,
        // Points de base, arithmétique entière : 500 = 5 %.
        "percent" => ((i128::from(amount) * i128::from(value)) / 10_000) as i64,
        _ => 0,
    }
}

/// Rappels et pénalités du jour. Idempotent : peut être relancé sans doublon.
pub async fn run_daily_jobs(db: &PgPool, today: NaiveDate) -> AppResult<u64> {
    let rows = sqlx::query_as::<_, Due>(
        "SELECT c.id AS contribution_id, m.user_id, t.id AS tontine_id, t.name, cy.due_date,
                c.amount_due, c.penalty_due, t.penalty_type, t.penalty_value, t.grace_days
         FROM contributions c
         JOIN memberships m ON m.id = c.membership_id
         JOIN cycles cy ON cy.id = c.cycle_id
         JOIN tontines t ON t.id = c.tontine_id
         WHERE c.status = 'due' AND NOT c.penalty_exempt AND t.status = 'active' AND cy.due_date <= $1::date + 3",
    )
    .bind(today)
    .fetch_all(db)
    .await?;
    let mut sent = 0;
    for d in rows {
        let days = (d.due_date - today).num_days();
        let late = -days > i64::from(d.grace_days);
        let amount = format_xof(d.amount_due);
        let penalty = if d.penalty_due > 0 { d.penalty_due } else { penalty_for(&d.penalty_type, d.penalty_value, d.amount_due) };
        let (kind, title, body) = match days {
            3 => ("due_j3", "Échéance dans 3 jours", format!("{} : {amount} à cotiser.", d.name)),
            1 => ("due_j1", "Échéance demain", format!("{} : {amount} à cotiser.", d.name)),
            0 => ("due_today", "C'est le jour de la cotisation", format!("{} : {amount} attendus aujourd'hui.", d.name)),
            _ if late => ("late", "Cotisation en retard", format!("{} : régularisez {}.", d.name, format_xof(d.amount_due + penalty))),
            _ => continue,
        };
        let mut tx = db.begin().await?;
        if late && d.penalty_due == 0 {
            sqlx::query("UPDATE contributions SET penalty_due = $2 WHERE id = $1 AND status = 'due'")
                .bind(d.contribution_id)
                .bind(penalty)
                .execute(&mut *tx)
                .await?;
        }
        let dedupe = format!("{kind}:{}", d.contribution_id);
        let n = Notice { kind, title, body: &body, tontine: Some(d.tontine_id), dedupe: &dedupe };
        if send(&mut tx, d.user_id, &n).await? {
            sent += 1;
        }
        tx.commit().await?;
    }
    Ok(sent)
}

#[utoipa::path(get, path = "/notifications", tag = "notifications", params(Page),
    responses((status = 200, body = NotificationPage)))]
async fn list(State(state): State<AppState>, user: AuthUser, Query(q): Query<Page>) -> AppResult<Json<NotificationPage>> {
    let offset = (q.page.unwrap_or(1).clamp(1, 10_000) - 1) * 30;
    let items = sqlx::query_as::<_, Notification>(
        "SELECT id, kind, title, body, tontine_id, read_at, created_at FROM notifications
         WHERE user_id = $1 ORDER BY created_at DESC, id LIMIT 30 OFFSET $2",
    )
    .bind(user.id)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let unread = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL")
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(NotificationPage { items, unread }))
}

#[utoipa::path(post, path = "/notifications/{id}/read", tag = "notifications", params(("id" = Uuid, Path)),
    responses((status = 204)))]
async fn read_one(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE notifications SET read_at = coalesce(read_at, now()) WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/notifications/read-all", tag = "notifications", responses((status = 204)))]
async fn read_all(State(state): State<AppState>, user: AuthUser) -> AppResult<StatusCode> {
    sqlx::query("UPDATE notifications SET read_at = now() WHERE user_id = $1 AND read_at IS NULL")
        .bind(user.id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list)).routes(routes!(read_one)).routes(routes!(read_all))
}
