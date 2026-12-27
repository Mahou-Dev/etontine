//! Calendrier des cycles et suivi individuel des cotisations.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    modules::tontines,
    state::AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Cycle {
    pub id: Uuid,
    pub tontine_id: Uuid,
    pub number: i32,
    pub due_date: NaiveDate,
    pub status: String,
    pub beneficiary_membership_id: Uuid,
    pub beneficiary_name: String,
    pub expected: i64,
    pub collected: i64,
    pub paid_count: i64,
    pub member_count: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MemberContribution {
    pub membership_id: Uuid,
    pub full_name: String,
    pub status: String,
    pub amount_due: i64,
    pub penalty_due: i64,
    pub paid_at: Option<DateTime<Utc>>,
    pub paid_late: Option<bool>,
    pub overdue: bool,
}

#[derive(Serialize, ToSchema)]
pub struct CycleDetail {
    pub cycle: Cycle,
    pub contributions: Vec<MemberContribution>,
}

const SELECT: &str = "SELECT cy.id, cy.tontine_id, cy.number, cy.due_date, cy.status,
    cy.beneficiary_id AS beneficiary_membership_id, u.full_name AS beneficiary_name,
    coalesce(sum(c.amount_due), 0)::bigint AS expected,
    coalesce(sum(c.amount_due + c.penalty_due) FILTER (WHERE c.status = 'paid'), 0)::bigint AS collected,
    count(c.id) FILTER (WHERE c.status = 'paid') AS paid_count,
    count(c.id) AS member_count
    FROM cycles cy
    JOIN memberships m ON m.id = cy.beneficiary_id
    JOIN users u ON u.id = m.user_id
    LEFT JOIN contributions c ON c.cycle_id = cy.id";

#[utoipa::path(get, path = "/tontines/{id}/cycles", tag = "cycles", params(("id" = Uuid, Path)),
    responses((status = 200, body = Vec<Cycle>)))]
async fn list(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Vec<Cycle>>> {
    tontines::require_member(&state.db, id, user.id).await?;
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE cy.tontine_id = $1 GROUP BY cy.id, u.full_name ORDER BY cy.number"));
    Ok(Json(sqlx::query_as::<_, Cycle>(sql).bind(id).fetch_all(&state.db).await?))
}

#[utoipa::path(get, path = "/cycles/{id}", tag = "cycles", params(("id" = Uuid, Path)),
    responses((status = 200, body = CycleDetail), (status = 404)))]
async fn detail(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<CycleDetail>> {
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE cy.id = $1 GROUP BY cy.id, u.full_name"));
    let cycle = sqlx::query_as::<_, Cycle>(sql)
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(AppError::not_found)?;
    tontines::require_member(&state.db, cycle.tontine_id, user.id).await?;
    let contributions = sqlx::query_as::<_, MemberContribution>(
        "SELECT c.membership_id, u.full_name, c.status, c.amount_due, c.penalty_due, c.paid_at, c.paid_late,
                (c.status = 'due' AND NOT c.penalty_exempt AND (now() AT TIME ZONE 'UTC')::date > cy.due_date + t.grace_days) AS overdue
         FROM contributions c JOIN cycles cy ON cy.id = c.cycle_id JOIN tontines t ON t.id = c.tontine_id
         JOIN memberships m ON m.id = c.membership_id JOIN users u ON u.id = m.user_id
         WHERE c.cycle_id = $1 ORDER BY m.payout_position",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(CycleDetail { cycle, contributions }))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list)).routes(routes!(detail))
}
