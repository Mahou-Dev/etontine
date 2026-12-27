//! Administration et signalements. Chaque route `/admin` exige le rôle admin, relu en base.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult, Body},
    modules::{accounting, audit, escrow, identity, notifications, tontines},
    security::mask_phone,
    state::AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Stats {
    pub users: i64,
    pub active_tontines: i64,
    pub contributions_collected: i64,
    pub payments_to_review: i64,
    pub open_disputes: i64,
    pub open_reports: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AdminUserRow {
    pub id: Uuid,
    pub full_name: String,
    pub phone: String,
    pub role: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AdminTontineRow {
    pub id: Uuid,
    pub name: String,
    pub organizer_name: String,
    pub status: String,
    pub contribution_amount: i64,
    pub members: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AdminPaymentRow {
    pub id: Uuid,
    pub tontine_name: String,
    pub payer_name: String,
    pub amount: i64,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AuditRow {
    pub id: i64,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub entity: String,
    pub entity_id: Option<String>,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct ReportRow {
    pub id: Uuid,
    pub tontine_id: Uuid,
    pub tontine_name: String,
    pub reporter_name: String,
    pub reason: String,
    pub status: String,
    pub resolution: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Setting {
    pub key: String,
    pub value: i64,
}

#[derive(Deserialize, IntoParams)]
pub struct Search {
    pub search: Option<String>,
    pub page: Option<i64>,
}

impl Search {
    fn pattern(&self) -> Option<String> {
        self.search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
    }
    fn offset(&self) -> i64 {
        (self.page.unwrap_or(1).clamp(1, 10_000) - 1) * 50
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UserChange {
    /// active ou suspended
    pub status: Option<String>,
    /// user, arbiter ou admin
    pub role: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct ReportInput {
    pub reason: String,
}

#[utoipa::path(post, path = "/tontines/{id}/report", tag = "moderation", params(("id" = Uuid, Path)),
    request_body = ReportInput, responses((status = 201)))]
async fn report(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<ReportInput>,
) -> AppResult<StatusCode> {
    let t = tontines::load(&state.db, id).await?;
    let member = tontines::membership(&state.db, id, user.id).await?.is_some();
    if !member && !(t.visibility == "public" && t.status == "pending") {
        return Err(AppError::not_found());
    }
    let reason = req.reason.trim();
    if !(10..=1000).contains(&reason.chars().count()) {
        return Err(AppError::invalid("Décrivez le problème (10 caractères minimum)."));
    }
    let open: i64 = sqlx::query_scalar("SELECT count(*) FROM reports WHERE reporter_id = $1 AND status = 'open'")
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    if open >= 5 {
        return Err(AppError::too_many("Vous avez déjà plusieurs signalements en attente."));
    }
    sqlx::query("INSERT INTO reports (id, reporter_id, tontine_id, reason) VALUES ($1,$2,$3,$4)")
        .bind(Uuid::new_v4())
        .bind(user.id)
        .bind(id)
        .bind(reason)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::CREATED)
}

#[utoipa::path(get, path = "/admin/stats", tag = "admin", responses((status = 200, body = Stats)))]
async fn stats(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Stats>> {
    user.require_admin()?;
    let s = sqlx::query_as::<_, Stats>(
        "SELECT (SELECT count(*) FROM users) AS users,
            (SELECT count(*) FROM tontines WHERE status = 'active') AS active_tontines,
            (SELECT coalesce(sum(amount),0)::bigint FROM payments WHERE status = 'succeeded') AS contributions_collected,
            (SELECT count(*) FROM payments WHERE status = 'review') AS payments_to_review,
            (SELECT count(*) FROM disputes WHERE status IN ('open','mediation','arbitration')) AS open_disputes,
            (SELECT count(*) FROM reports WHERE status = 'open') AS open_reports",
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(s))
}

#[utoipa::path(get, path = "/admin/users", tag = "admin", params(Search), responses((status = 200, body = Vec<AdminUserRow>)))]
async fn users(State(state): State<AppState>, user: AuthUser, Query(q): Query<Search>) -> AppResult<Json<Vec<AdminUserRow>>> {
    user.require_admin()?;
    let mut rows = sqlx::query_as::<_, AdminUserRow>(
        "SELECT id, full_name, phone, role, status, created_at FROM users
         WHERE $1::text IS NULL OR full_name ILIKE $1 OR phone LIKE $1 ORDER BY created_at DESC, id LIMIT 50 OFFSET $2",
    )
    .bind(q.pattern())
    .bind(q.offset())
    .fetch_all(&state.db)
    .await?;
    for r in &mut rows {
        r.phone = mask_phone(&r.phone);
    }
    Ok(Json(rows))
}

#[utoipa::path(patch, path = "/admin/users/{id}", tag = "admin", params(("id" = Uuid, Path)), request_body = UserChange,
    responses((status = 204)))]
async fn change_user(
    State(state): State<AppState>,
    admin: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<UserChange>,
) -> AppResult<StatusCode> {
    admin.require_admin()?;
    if id == admin.id {
        return Err(AppError::conflict("self_change", "Vous ne pouvez pas modifier votre propre compte ici."));
    }
    let status_ok = req.status.as_deref().is_none_or(|s| ["active", "suspended"].contains(&s));
    let role_ok = req.role.as_deref().is_none_or(|r| ["user", "arbiter", "admin"].contains(&r));
    if !status_ok || !role_ok {
        return Err(AppError::invalid("Statut ou rôle inconnu."));
    }
    let mut tx = state.db.begin().await?;
    let done = sqlx::query(
        "UPDATE users SET status = coalesce($2, status), role = coalesce($3, role), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&req.status)
    .bind(&req.role)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    if req.status.as_deref() == Some("suspended") {
        identity::revoke_all_sessions(&mut tx, id, "suspended").await?;
    }
    audit::record(&mut tx, Some(admin.id), "admin.user_change", "user", id,
        json!({"status": req.status, "role": req.role})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/admin/tontines", tag = "admin", params(Search), responses((status = 200, body = Vec<AdminTontineRow>)))]
async fn groups(State(state): State<AppState>, user: AuthUser, Query(q): Query<Search>) -> AppResult<Json<Vec<AdminTontineRow>>> {
    user.require_admin()?;
    let rows = sqlx::query_as::<_, AdminTontineRow>(
        "SELECT t.id, t.name, u.full_name AS organizer_name, t.status, t.contribution_amount,
                (SELECT count(*) FROM memberships m WHERE m.tontine_id = t.id AND m.status = 'active') AS members
         FROM tontines t JOIN users u ON u.id = t.organizer_id
         WHERE $1::text IS NULL OR t.name ILIKE $1 ORDER BY t.created_at DESC, t.id LIMIT 50 OFFSET $2",
    )
    .bind(q.pattern())
    .bind(q.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(get, path = "/admin/payments", tag = "admin", params(Search), responses((status = 200, body = Vec<AdminPaymentRow>)))]
async fn payment_list(State(state): State<AppState>, user: AuthUser, Query(q): Query<Search>) -> AppResult<Json<Vec<AdminPaymentRow>>> {
    user.require_admin()?;
    let rows = sqlx::query_as::<_, AdminPaymentRow>(
        "SELECT p.id, t.name AS tontine_name, u.full_name AS payer_name, p.amount, p.status, p.created_at
         FROM payments p JOIN tontines t ON t.id = p.tontine_id JOIN users u ON u.id = p.user_id
         WHERE $1::text IS NULL OR t.name ILIKE $1 OR u.full_name ILIKE $1 OR p.status LIKE $1
         ORDER BY (p.status = 'review') DESC, p.created_at DESC, p.id LIMIT 50 OFFSET $2",
    )
    .bind(q.pattern())
    .bind(q.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(post, path = "/admin/payments/{id}/refund", tag = "admin", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409)))]
async fn refund(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    user.require_admin()?;
    let mut tx = state.db.begin().await?;
    escrow::refund(&mut tx, user.id, id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/admin/audit", tag = "admin", params(Search), responses((status = 200, body = Vec<AuditRow>)))]
async fn audit_log(State(state): State<AppState>, user: AuthUser, Query(q): Query<Search>) -> AppResult<Json<Vec<AuditRow>>> {
    user.require_admin()?;
    let rows = sqlx::query_as::<_, AuditRow>(
        "SELECT id, actor_id, action, entity, entity_id, metadata, created_at FROM audit_log
         WHERE $1::text IS NULL OR action ILIKE $1 ORDER BY id DESC LIMIT 50 OFFSET $2",
    )
    .bind(q.pattern())
    .bind(q.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(get, path = "/admin/reports", tag = "admin", responses((status = 200, body = Vec<ReportRow>)))]
async fn reports(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<ReportRow>>> {
    user.require_admin()?;
    let rows = sqlx::query_as::<_, ReportRow>(
        "SELECT r.id, r.tontine_id, t.name AS tontine_name, u.full_name AS reporter_name, r.reason, r.status,
                r.resolution, r.created_at
         FROM reports r JOIN tontines t ON t.id = r.tontine_id JOIN users u ON u.id = r.reporter_id
         ORDER BY (r.status = 'open') DESC, r.created_at DESC LIMIT 100",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(post, path = "/admin/reports/{id}/close", tag = "admin", params(("id" = Uuid, Path)),
    request_body = ReportInput, responses((status = 204)))]
async fn close_report(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<ReportInput>,
) -> AppResult<StatusCode> {
    user.require_admin()?;
    let mut tx = state.db.begin().await?;
    let done = sqlx::query("UPDATE reports SET status = 'closed', resolution = $2, handled_by = $3 WHERE id = $1 AND status = 'open'")
        .bind(id)
        .bind(req.reason.trim())
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    audit::record(&mut tx, Some(user.id), "admin.report_close", "report", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/admin/settings", tag = "admin", responses((status = 200, body = Vec<Setting>)))]
async fn settings(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Setting>>> {
    user.require_admin()?;
    let rows = sqlx::query_as::<_, Setting>("SELECT key, value FROM platform_settings ORDER BY key")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, ToSchema)]
pub struct SettingValue {
    pub value: i64,
}

#[utoipa::path(put, path = "/admin/settings/{key}", tag = "admin", params(("key" = String, Path)),
    request_body = SettingValue, responses((status = 204)))]
async fn set_setting(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
    Body(req): Body<SettingValue>,
) -> AppResult<StatusCode> {
    user.require_admin()?;
    let valid = match key.as_str() {
        "max_contribution_amount" => (500..=10_000_000).contains(&req.value),
        "registrations_open" => (0..=1).contains(&req.value),
        _ => return Err(AppError::not_found()),
    };
    if !valid {
        return Err(AppError::invalid("Valeur hors limites."));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE platform_settings SET value = $2 WHERE key = $1")
        .bind(&key)
        .bind(req.value)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "admin.setting", "setting", &key, json!({"value": req.value})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/admin/reconciliation", tag = "admin",
    responses((status = 200, body = accounting::Reconciliation)))]
async fn reconciliation(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<accounting::Reconciliation>> {
    user.require_admin()?;
    Ok(Json(accounting::reconcile(&state.db).await?))
}

#[utoipa::path(post, path = "/admin/jobs/reminders", tag = "admin", responses((status = 200)))]
async fn run_jobs(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    user.require_admin()?;
    let sent = notifications::run_daily_jobs(&state.db, Utc::now().date_naive()).await?;
    Ok(Json(json!({"sent": sent})))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(report))
        .routes(routes!(stats))
        .routes(routes!(users))
        .routes(routes!(change_user))
        .routes(routes!(groups))
        .routes(routes!(payment_list))
        .routes(routes!(refund))
        .routes(routes!(audit_log))
        .routes(routes!(reports))
        .routes(routes!(close_report))
        .routes(routes!(settings))
        .routes(routes!(set_setting))
        .routes(routes!(reconciliation))
        .routes(routes!(run_jobs))
}
