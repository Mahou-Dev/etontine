//! Journal d'audit en ajout seul.
use crate::error::AppResult;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

pub async fn record(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    action: &str,
    entity: &str,
    entity_id: impl ToString,
    metadata: Value,
) -> AppResult<()> {
    sqlx::query("INSERT INTO audit_log (actor_id, action, entity, entity_id, metadata) VALUES ($1,$2,$3,$4,$5)")
        .bind(actor)
        .bind(action)
        .bind(entity)
        .bind(entity_id.to_string())
        .bind(metadata)
        .execute(conn)
        .await?;
    Ok(())
}
