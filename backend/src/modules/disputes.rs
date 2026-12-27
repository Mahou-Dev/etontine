//! Litiges : déclaration → médiation → arbitrage → décision motivée, avec pièces justificatives.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult, Body},
    modules::{audit, notifications, notifications::Notice, tontines},
    security::sha256_hex,
    state::AppState,
};
use axum::{
    extract::{Multipart, Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

pub const MAX_EVIDENCE_BYTES: usize = 5 * 1024 * 1024;
const MAX_EVIDENCE_FILES: i64 = 10;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Dispute {
    pub id: Uuid,
    pub tontine_id: Uuid,
    pub tontine_name: String,
    pub cycle_id: Option<Uuid>,
    pub opened_by: Uuid,
    pub opened_by_name: String,
    pub against_name: Option<String>,
    pub kind: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub arbiter_id: Option<Uuid>,
    pub decision: Option<String>,
    pub fault_confirmed: bool,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Message {
    pub author_name: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Evidence {
    pub id: Uuid,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct DisputeDetail {
    pub dispute: Dispute,
    pub messages: Vec<Message>,
    pub evidence: Vec<Evidence>,
    /// Actions permises à l'appelant : message, evidence, mediate, escalate, take, decide.
    pub actions: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct NewDispute {
    pub kind: String,
    pub title: String,
    pub description: String,
    pub cycle_id: Option<Uuid>,
    /// Membre mis en cause (identifiant d'adhésion).
    pub against_membership_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct NewMessage {
    pub body: String,
}

#[derive(Deserialize, ToSchema)]
pub struct Decision {
    /// resolved ou rejected
    pub outcome: String,
    pub reason: String,
    /// Confirme un manquement du membre mis en cause (affecte sa réputation).
    #[serde(default)]
    pub fault_confirmed: bool,
}

const SELECT: &str = "SELECT d.id, d.tontine_id, t.name AS tontine_name, d.cycle_id, d.opened_by,
    o.full_name AS opened_by_name, a.full_name AS against_name, d.kind, d.title, d.description, d.status,
    d.arbiter_id, d.decision, d.fault_confirmed, d.created_at, d.resolved_at
    FROM disputes d JOIN tontines t ON t.id = d.tontine_id JOIN users o ON o.id = d.opened_by
    LEFT JOIN users a ON a.id = d.against_user_id";

fn is_open(status: &str) -> bool {
    matches!(status, "open" | "mediation" | "arbitration")
}

/// Contrôle d'accès unique : membre actif du groupe, ou arbitre. 404 sinon.
async fn load(state: &AppState, id: Uuid, user: &AuthUser) -> AppResult<(Dispute, Option<tontines::MyMembership>)> {
    let sql = sqlx::AssertSqlSafe(format!("{SELECT} WHERE d.id = $1"));
    let dispute = sqlx::query_as::<_, Dispute>(sql)
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(AppError::not_found)?;
    let member = tontines::membership(&state.db, dispute.tontine_id, user.id)
        .await?
        .filter(|m| m.status == "active");
    if member.is_none() && !user.is_arbiter() {
        return Err(AppError::not_found());
    }
    Ok((dispute, member))
}

fn actions(d: &Dispute, member: &Option<tontines::MyMembership>, user: &AuthUser) -> Vec<String> {
    let mut out: Vec<&str> = Vec::new();
    let owned = |v: Vec<&str>| v.into_iter().map(String::from).collect();
    if !is_open(&d.status) {
        return owned(out);
    }
    let organizer = member.as_ref().is_some_and(|m| m.role == "organizer");
    let assigned = d.arbiter_id == Some(user.id);
    // Un arbitre membre du groupe est en conflit d'intérêts.
    let neutral_arbiter = user.is_arbiter() && member.is_none();
    if member.is_some() || assigned {
        out.push("message");
        out.push("evidence");
    }
    if d.status == "open" && organizer {
        out.push("mediate");
    }
    if d.status != "arbitration" && (organizer || d.opened_by == user.id) {
        out.push("escalate");
    }
    // L'administration peut reprendre un dossier dont l'arbitre ne répond plus.
    if neutral_arbiter && (d.arbiter_id.is_none() || (user.is_admin() && !assigned)) {
        out.push("take");
    }
    if neutral_arbiter && assigned {
        out.push("decide");
    }
    owned(out)
}

async fn require_action(state: &AppState, id: Uuid, user: &AuthUser, action: &str) -> AppResult<Dispute> {
    let (d, member) = load(state, id, user).await?;
    if actions(&d, &member, user).iter().any(|a| a == action) {
        Ok(d)
    } else {
        Err(AppError::forbidden())
    }
}

#[utoipa::path(post, path = "/tontines/{id}/disputes", tag = "disputes", params(("id" = Uuid, Path)),
    request_body = NewDispute, responses((status = 201, body = Dispute)))]
async fn open(
    State(state): State<AppState>,
    user: AuthUser,
    Path(tontine): Path<Uuid>,
    Body(req): Body<NewDispute>,
) -> AppResult<(StatusCode, Json<Dispute>)> {
    tontines::require_member(&state.db, tontine, user.id).await?;
    let title = req.title.trim();
    let description = req.description.trim();
    if !["payment", "beneficiary_order", "rules", "behaviour", "other"].contains(&req.kind.as_str())
        || !(3..=120).contains(&title.chars().count())
        || !(10..=4000).contains(&description.chars().count())
    {
        return Err(AppError::invalid("Précisez un motif, un titre et une description d'au moins 10 caractères."));
    }
    let mut tx = state.db.begin().await?;
    tontines::lock(&mut tx, tontine).await?;
    if let Some(cycle) = req.cycle_id {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cycles WHERE id = $1 AND tontine_id = $2)")
            .bind(cycle)
            .bind(tontine)
            .fetch_one(&mut *tx)
            .await?;
        if !ok {
            return Err(AppError::not_found());
        }
    }
    let against: Option<Uuid> = match req.against_membership_id {
        Some(m) => Some(
            sqlx::query_scalar("SELECT user_id FROM memberships WHERE id = $1 AND tontine_id = $2 AND status = 'active'")
                .bind(m)
                .bind(tontine)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(AppError::not_found)?,
        ),
        None => None,
    };
    let mine: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM disputes WHERE tontine_id = $1 AND opened_by = $2 AND status IN ('open','mediation','arbitration')",
    )
    .bind(tontine)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    if mine >= 3 {
        return Err(AppError::conflict("too_many_disputes", "Trois litiges ouverts au maximum par membre et par groupe."));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        // Après un litige rejeté, les suivants ne gèlent les fonds qu'une fois pris en charge par un arbitre.
        "INSERT INTO disputes (id, tontine_id, cycle_id, opened_by, against_user_id, kind, title, description, blocks_release)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,
                 NOT EXISTS (SELECT 1 FROM disputes WHERE tontine_id = $2 AND opened_by = $4 AND status = 'rejected'))",
    )
    .bind(id)
    .bind(tontine)
    .bind(req.cycle_id)
    .bind(user.id)
    .bind(against)
    .bind(&req.kind)
    .bind(title)
    .bind(description)
    .execute(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.id), "dispute.open", "dispute", id, json!({"kind": req.kind})).await?;
    let body = format!("Un litige a été ouvert : {title}");
    let dedupe = format!("dispute:{id}:open");
    let notice = Notice { kind: "dispute", title: "Nouveau litige", body: &body, tontine: Some(tontine), dedupe: &dedupe };
    notifications::send_members(&mut tx, tontine, &notice).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(load(&state, id, &user).await?.0)))
}

#[utoipa::path(get, path = "/disputes", tag = "disputes", responses((status = 200, body = Vec<Dispute>)))]
async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Dispute>>> {
    let sql = sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE EXISTS (SELECT 1 FROM memberships m WHERE m.tontine_id = d.tontine_id AND m.user_id = $1
                                AND m.status = 'active')
              OR ($2 AND (d.arbiter_id = $1 OR d.status = 'arbitration')) OR $3
         ORDER BY d.created_at DESC LIMIT 100"
    ));
    let rows = sqlx::query_as::<_, Dispute>(sql).bind(user.id).bind(user.is_arbiter()).bind(user.is_admin()).fetch_all(&state.db).await?;
    Ok(Json(rows))
}

#[utoipa::path(get, path = "/disputes/{id}", tag = "disputes", params(("id" = Uuid, Path)),
    responses((status = 200, body = DisputeDetail), (status = 404)))]
async fn detail(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<DisputeDetail>> {
    let (dispute, member) = load(&state, id, &user).await?;
    let messages = sqlx::query_as::<_, Message>(
        "SELECT u.full_name AS author_name, m.body, m.created_at FROM dispute_messages m
         JOIN users u ON u.id = m.author_id WHERE m.dispute_id = $1 ORDER BY m.created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let evidence = sqlx::query_as::<_, Evidence>(
        "SELECT id, filename, content_type, size_bytes, sha256, created_at FROM dispute_evidence
         WHERE dispute_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let actions = actions(&dispute, &member, &user);
    Ok(Json(DisputeDetail { dispute, messages, evidence, actions }))
}

async fn add_note(conn: &mut PgConnection, dispute: Uuid, author: Uuid, body: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO dispute_messages (id, dispute_id, author_id, body) VALUES ($1,$2,$3,$4)")
        .bind(Uuid::new_v4())
        .bind(dispute)
        .bind(author)
        .bind(body)
        .execute(conn)
        .await?;
    Ok(())
}

#[utoipa::path(post, path = "/disputes/{id}/messages", tag = "disputes", params(("id" = Uuid, Path)),
    request_body = NewMessage, responses((status = 204)))]
async fn message(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<NewMessage>,
) -> AppResult<StatusCode> {
    require_action(&state, id, &user, "message").await?;
    let body = req.body.trim();
    if !(1..=2000).contains(&body.chars().count()) {
        return Err(AppError::invalid("Message vide ou trop long."));
    }
    let mut conn = state.db.acquire().await?;
    add_note(&mut conn, id, user.id, body).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/disputes/{id}/{step}", tag = "disputes",
    params(("id" = Uuid, Path), ("step" = String, Path, description = "mediate, escalate ou take")),
    responses((status = 204), (status = 403)))]
async fn advance(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, step)): Path<(Uuid, String)>,
) -> AppResult<StatusCode> {
    let (sql, note): (&'static str, &str) = match step.as_str() {
        "mediate" => ("UPDATE disputes SET status = 'mediation' WHERE id = $1 AND status = 'open'", "Médiation ouverte."),
        "escalate" => (
            "UPDATE disputes SET status = 'arbitration' WHERE id = $1 AND status IN ('open','mediation')",
            "Demande d'arbitrage.",
        ),
        "take" => (
            "UPDATE disputes SET arbiter_id = $2, status = 'arbitration', blocks_release = true
             WHERE id = $1 AND (arbiter_id IS NULL OR $3) AND status IN ('open','mediation','arbitration')",
            "Un arbitre a pris le dossier en charge.",
        ),
        _ => return Err(AppError::not_found()),
    };
    require_action(&state, id, &user, &step).await?;
    let mut tx = state.db.begin().await?;
    let mut query = sqlx::query(sql).bind(id);
    if step == "take" {
        query = query.bind(user.id).bind(user.is_admin());
    }
    if query.execute(&mut *tx).await?.rows_affected() != 1 {
        return Err(AppError::conflict("bad_status", "Le litige a changé d'état. Actualisez."));
    }
    add_note(&mut tx, id, user.id, note).await?;
    audit::record(&mut tx, Some(user.id), &format!("dispute.{step}"), "dispute", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/disputes/{id}/decision", tag = "disputes", params(("id" = Uuid, Path)),
    request_body = Decision, responses((status = 204)))]
async fn decide(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<Decision>,
) -> AppResult<StatusCode> {
    let d = require_action(&state, id, &user, "decide").await?;
    let reason = req.reason.trim();
    if !["resolved", "rejected"].contains(&req.outcome.as_str()) || !(20..=4000).contains(&reason.chars().count()) {
        return Err(AppError::invalid("La décision doit être motivée (au moins 20 caractères)."));
    }
    let mut tx = state.db.begin().await?;
    tontines::lock(&mut tx, d.tontine_id).await?;
    let done = sqlx::query(
        "UPDATE disputes SET status = $2, decision = $3, resolved_at = now(),
                fault_confirmed = ($4 AND against_user_id IS NOT NULL AND $2 = 'resolved')
         WHERE id = $1 AND arbiter_id = $5 AND status IN ('open','mediation','arbitration')",
    )
    .bind(id)
    .bind(&req.outcome)
    .bind(reason)
    .bind(req.fault_confirmed)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() != 1 {
        return Err(AppError::conflict("bad_status", "Le litige est déjà clos."));
    }
    audit::record(&mut tx, Some(user.id), "dispute.decide", "dispute", id, json!({"outcome": req.outcome})).await?;
    let body = format!("Décision rendue sur « {} ».", d.title);
    let dedupe = format!("dispute:{id}:decision");
    let notice = Notice { kind: "dispute", title: "Décision d'arbitrage", body: &body, tontine: Some(d.tontine_id), dedupe: &dedupe };
    notifications::send_members(&mut tx, d.tontine_id, &notice).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Le type est déduit du contenu, jamais de l'en-tête envoyé par le client.
pub fn sniff(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(("image/png", "png"))
    } else if data.starts_with(b"%PDF-") {
        Some(("application/pdf", "pdf"))
    } else {
        None
    }
}

#[utoipa::path(post, path = "/disputes/{id}/evidence", tag = "disputes", params(("id" = Uuid, Path)),
    request_body(content_type = "multipart/form-data", description = "Champ « file » : JPEG, PNG ou PDF, 5 Mo max."),
    responses((status = 201), (status = 422)))]
async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    mut multipart: Multipart,
) -> AppResult<StatusCode> {
    require_action(&state, id, &user, "evidence").await?;
    let invalid = || AppError::invalid("Fichier invalide : JPEG, PNG ou PDF de 5 Mo maximum.");
    let field = loop {
        match multipart.next_field().await.map_err(|_| invalid())? {
            Some(f) if f.name() == Some("file") => break f,
            Some(_) => continue,
            None => return Err(invalid()),
        }
    };
    let data = field.bytes().await.map_err(|_| invalid())?;
    if data.len() > MAX_EVIDENCE_BYTES {
        return Err(invalid());
    }
    let (content_type, extension) = sniff(&data).ok_or_else(invalid)?;
    let mut tx = state.db.begin().await?;
    sqlx::query("SELECT 1 FROM disputes WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM dispute_evidence WHERE dispute_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_EVIDENCE_FILES {
        return Err(AppError::conflict("too_many_files", "10 pièces au maximum par litige."));
    }
    let evidence = Uuid::new_v4();
    // Nom généré par le serveur : le nom d'origine n'est ni stocké ni réutilisé.
    let filename = format!("piece-{}.{extension}", count + 1);
    sqlx::query(
        "INSERT INTO dispute_evidence (id, dispute_id, uploaded_by, filename, content_type, size_bytes, sha256, data)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(evidence)
    .bind(id)
    .bind(user.id)
    .bind(filename)
    .bind(content_type)
    .bind(data.len() as i32)
    .bind(sha256_hex(&data))
    .bind(data.as_ref())
    .execute(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.id), "dispute.evidence", "evidence", evidence, json!({"dispute": id})).await?;
    tx.commit().await?;
    Ok(StatusCode::CREATED)
}

#[utoipa::path(get, path = "/disputes/{id}/evidence/{evidence_id}", tag = "disputes",
    params(("id" = Uuid, Path), ("evidence_id" = Uuid, Path)), responses((status = 200), (status = 404)))]
async fn download(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, evidence_id)): Path<(Uuid, Uuid)>,
) -> AppResult<impl IntoResponse> {
    load(&state, id, &user).await?;
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT content_type, filename, data FROM dispute_evidence WHERE id = $1 AND dispute_id = $2",
    )
    .bind(evidence_id)
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (content_type, filename, data) = row.ok_or_else(AppError::not_found)?;
    let mut conn = state.db.acquire().await?;
    audit::record(&mut conn, Some(user.id), "dispute.evidence_read", "evidence", evidence_id, json!({})).await?;
    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\"")),
        ],
        data,
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(open))
        .routes(routes!(list))
        .routes(routes!(detail))
        .routes(routes!(message))
        .routes(routes!(advance))
        .routes(routes!(decide))
        .routes(routes!(upload))
        .routes(routes!(download))
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_type_comes_from_content() {
        assert_eq!(super::sniff(b"%PDF-1.7 ..").map(|t| t.0), Some("application/pdf"));
        assert!(super::sniff(b"<html><script>").is_none());
    }
}
