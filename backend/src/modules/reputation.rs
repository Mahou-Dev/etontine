//! Réputation : un score calculé à partir de faits vérifiables, toujours expliqué.
use crate::error::AppResult;
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

const LATE_POINTS: i64 = 8;
const OVERDUE_POINTS: i64 = 20;
const INCIDENT_POINTS: i64 = 15;
const MIN_HISTORY: i64 = 3;

#[derive(Serialize, ToSchema)]
pub struct ReputationFactor {
    pub label: String,
    pub count: i64,
    pub points: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Reputation {
    /// Absent tant que l'historique est insuffisant.
    pub score: Option<i64>,
    pub level: String,
    pub on_time: i64,
    pub late: i64,
    pub overdue: i64,
    pub incidents: i64,
    pub completed_tontines: i64,
    pub factors: Vec<ReputationFactor>,
    pub explanation: String,
}

pub fn score(on_time: i64, late: i64, overdue: i64, incidents: i64) -> (Option<i64>, &'static str) {
    let history = on_time + late + overdue;
    if history < MIN_HISTORY && overdue == 0 && incidents == 0 {
        return (None, "En construction");
    }
    let value = (100 - late * LATE_POINTS - overdue * OVERDUE_POINTS - incidents * INCIDENT_POINTS).clamp(0, 100);
    let level = match value {
        90.. => "Excellent",
        75..=89 => "Fiable",
        50..=74 => "À surveiller",
        _ => "Risqué",
    };
    (Some(value), level)
}

pub async fn compute(db: &PgPool, user: Uuid) -> AppResult<Reputation> {
    let (on_time, late, overdue): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            count(*) FILTER (WHERE c.status = 'paid' AND c.paid_late IS NOT TRUE),
            count(*) FILTER (WHERE c.status = 'paid' AND c.paid_late),
            count(*) FILTER (WHERE c.status = 'due' AND NOT c.penalty_exempt AND t.status IN ('active','suspended')
                             AND (now() AT TIME ZONE 'UTC')::date > cy.due_date + t.grace_days)
         FROM contributions c
         JOIN memberships m ON m.id = c.membership_id
         JOIN cycles cy ON cy.id = c.cycle_id
         JOIN tontines t ON t.id = c.tontine_id
         WHERE m.user_id = $1",
    )
    .bind(user)
    .fetch_one(db)
    .await?;
    let incidents: i64 =
        sqlx::query_scalar("SELECT count(*) FROM disputes WHERE against_user_id = $1 AND fault_confirmed")
            .bind(user)
            .fetch_one(db)
            .await?;
    let completed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM memberships m JOIN tontines t ON t.id = m.tontine_id
         WHERE m.user_id = $1 AND m.status = 'active' AND t.status = 'closed'",
    )
    .bind(user)
    .fetch_one(db)
    .await?;
    let (value, level) = score(on_time, late, overdue, incidents);
    let factor = |label: &str, count: i64, unit: i64| ReputationFactor { label: label.into(), count, points: -count * unit };
    Ok(Reputation {
        score: value,
        level: level.into(),
        on_time,
        late,
        overdue,
        incidents,
        completed_tontines: completed,
        factors: vec![
            factor("Cotisations payées à l'heure", on_time, 0),
            factor("Cotisations payées en retard", late, LATE_POINTS),
            factor("Cotisations en retard non réglées", overdue, OVERDUE_POINTS),
            factor("Incidents confirmés par un arbitre", incidents, INCIDENT_POINTS),
        ],
        explanation: format!(
            "Départ à 100 points. −{LATE_POINTS} par paiement en retard, −{OVERDUE_POINTS} par cotisation impayée, \
             −{INCIDENT_POINTS} par incident confirmé. Score affiché à partir de {MIN_HISTORY} cotisations."
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn scoring() {
        assert_eq!(score(2, 0, 0, 0), (None, "En construction"));
        assert_eq!(score(10, 0, 0, 0), (Some(100), "Excellent"));
        assert_eq!(score(5, 2, 0, 0), (Some(84), "Fiable"));
        assert_eq!(score(0, 0, 1, 0), (Some(80), "Fiable"));
        assert_eq!(score(0, 10, 5, 3), (Some(0), "Risqué"));
    }
}
