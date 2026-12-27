//! « Mes cotisations » et tableau de bord personnel.
use crate::{auth::AuthUser, error::AppResult, modules::notifications::penalty_for, state::AppState};
use axum::{
    extract::{Query, State},
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MyContribution {
    pub id: Uuid,
    pub tontine_id: Uuid,
    pub tontine_name: String,
    pub cycle_number: i32,
    pub due_date: NaiveDate,
    pub amount_due: i64,
    pub penalty_due: i64,
    pub status: String,
    pub paid_at: Option<DateTime<Utc>>,
    /// Paiement à consulter : reçu si réglée, sinon paiement en cours.
    pub payment_id: Option<Uuid>,
    /// Vrai pour la plus ancienne cotisation due d'une tontine active.
    pub payable: bool,
    #[sqlx(default)]
    pub overdue: bool,
    #[serde(skip)]
    penalty_type: String,
    #[serde(skip)]
    penalty_value: i64,
    #[serde(skip)]
    grace_days: i32,
    #[serde(skip)]
    penalty_exempt: bool,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct UpcomingPayout {
    pub tontine_id: Uuid,
    pub tontine_name: String,
    pub due_date: NaiveDate,
    pub expected_amount: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Dashboard {
    pub next_due: Option<MyContribution>,
    pub overdue_count: i64,
    pub total_contributed: i64,
    pub active_tontines: i64,
    pub my_turn: Option<UpcomingPayout>,
    pub unread_notifications: i64,
}

#[derive(Deserialize, IntoParams)]
pub struct Filter {
    /// due ou paid
    pub status: Option<String>,
    pub page: Option<i64>,
}

async fn fetch(db: &PgPool, user: Uuid, status: Option<&str>, offset: i64) -> AppResult<Vec<MyContribution>> {
    let mut rows = sqlx::query_as::<_, MyContribution>(
        "SELECT c.id, c.tontine_id, t.name AS tontine_name, cy.number AS cycle_number, cy.due_date,
                c.amount_due, c.penalty_due, c.status, c.paid_at,
                (SELECT p.id FROM payments p WHERE p.contribution_id = c.id
                    AND (p.status = 'succeeded' OR (p.status = 'pending' AND p.expires_at > now())) LIMIT 1) AS payment_id,
                (t.status = 'active' AND c.status = 'due' AND NOT EXISTS (
                    SELECT 1 FROM contributions o JOIN cycles oc ON oc.id = o.cycle_id
                    WHERE o.membership_id = c.membership_id AND o.status = 'due' AND oc.number < cy.number)) AS payable,
                t.penalty_type, t.penalty_value, t.grace_days, c.penalty_exempt
         FROM contributions c
         JOIN memberships m ON m.id = c.membership_id
         JOIN cycles cy ON cy.id = c.cycle_id
         JOIN tontines t ON t.id = c.tontine_id
         WHERE m.user_id = $1 AND ($2::text IS NULL OR c.status = $2)
           AND (t.status <> 'cancelled' OR c.status = 'paid')
         ORDER BY (c.status = 'paid'), CASE WHEN c.status = 'due' THEN cy.due_date END,
                  c.paid_at DESC, c.id
         LIMIT 50 OFFSET $3",
    )
    .bind(user)
    .bind(status)
    .bind(offset)
    .fetch_all(db)
    .await?;
    let today = Utc::now().date_naive();
    for r in &mut rows {
        r.overdue = r.status == "due" && !r.penalty_exempt && (today - r.due_date).num_days() > i64::from(r.grace_days);
        // Montant affiché = montant qui sera réellement demandé.
        if r.overdue && r.penalty_due == 0 {
            r.penalty_due = penalty_for(&r.penalty_type, r.penalty_value, r.amount_due);
        }
    }
    Ok(rows)
}

#[utoipa::path(get, path = "/me/contributions", tag = "contributions", params(Filter),
    responses((status = 200, body = Vec<MyContribution>)))]
async fn mine(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<Filter>,
) -> AppResult<Json<Vec<MyContribution>>> {
    let status = f.status.as_deref().filter(|s| *s == "due" || *s == "paid");
    let offset = (f.page.unwrap_or(1).clamp(1, 10_000) - 1) * 50;
    Ok(Json(fetch(&state.db, user.id, status, offset).await?))
}

#[utoipa::path(get, path = "/me/dashboard", tag = "contributions", responses((status = 200, body = Dashboard)))]
async fn dashboard(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Dashboard>> {
    let due = fetch(&state.db, user.id, Some("due"), 0).await?;
    let overdue_count = due.iter().filter(|c| c.overdue).count() as i64;
    let next_due = due.into_iter().find(|c| c.payable);
    let (total_contributed, active_tontines, unread_notifications): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            coalesce((SELECT sum(amount) FROM payments WHERE user_id = $1 AND status = 'succeeded'), 0)::bigint,
            (SELECT count(*) FROM memberships m JOIN tontines t ON t.id = m.tontine_id
              WHERE m.user_id = $1 AND m.status = 'active' AND t.status = 'active'),
            (SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL)",
    )
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    let my_turn = sqlx::query_as::<_, UpcomingPayout>(
        "SELECT t.id AS tontine_id, t.name AS tontine_name, cy.due_date,
                (SELECT sum(amount_due)::bigint FROM contributions WHERE cycle_id = cy.id) AS expected_amount
         FROM cycles cy JOIN memberships m ON m.id = cy.beneficiary_id JOIN tontines t ON t.id = cy.tontine_id
         WHERE m.user_id = $1 AND cy.status IN ('collecting','funded') AND t.status = 'active'
         ORDER BY cy.due_date LIMIT 1",
    )
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?;
    Ok(Json(Dashboard { next_due, overdue_count, total_contributed, active_tontines, my_turn, unread_notifications }))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(mine)).routes(routes!(dashboard))
}
