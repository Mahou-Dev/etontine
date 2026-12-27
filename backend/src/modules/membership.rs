//! Invitations, demandes d'adhésion, validation, départs et historique.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult, Body},
    modules::{
        audit, notifications,
        notifications::Notice,
        reputation,
        tontines::{self, Tontine},
    },
    security::{mask_phone, random_token, sha256_hex},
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

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Member {
    pub id: Uuid,
    pub full_name: String,
    /// Numéro masqué.
    pub phone: String,
    pub role: String,
    pub status: String,
    pub payout_position: Option<i32>,
    pub rules_accepted: bool,
    pub joined_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, ToSchema)]
pub struct InvitationRequest {
    /// Nombre d'utilisations (1 à 100).
    pub max_uses: Option<i32>,
    /// Validité en heures (1 à 720).
    pub ttl_hours: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct InvitationCreated {
    pub id: Uuid,
    pub token: String,
    pub url: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct InvitationView {
    pub id: Uuid,
    pub uses: i32,
    pub max_uses: i32,
    pub expires_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MembershipEvent {
    pub full_name: String,
    pub actor_name: String,
    pub event: String,
    pub created_at: DateTime<Utc>,
}

async fn event(conn: &mut PgConnection, membership: Uuid, tontine: Uuid, actor: Uuid, kind: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO membership_events (membership_id, tontine_id, actor_id, event) VALUES ($1,$2,$3,$4)")
        .bind(membership)
        .bind(tontine)
        .bind(actor)
        .bind(kind)
        .execute(&mut *conn)
        .await?;
    audit::record(conn, Some(actor), &format!("membership.{kind}"), "membership", membership, json!({})).await
}

/// Crée ou réactive une demande d'adhésion. La tontine doit être verrouillée.
async fn request_join(conn: &mut PgConnection, t: &Tontine, user: Uuid) -> AppResult<()> {
    let (status, max) = tontines::lock(conn, t.id).await?;
    if status != "pending" {
        return Err(AppError::conflict("not_open", "Cette tontine n'accepte pas d'adhésions."));
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM memberships WHERE tontine_id = $1 AND status = 'active'")
        .bind(t.id)
        .fetch_one(&mut *conn)
        .await?;
    if count >= i64::from(max) {
        return Err(AppError::conflict("tontine_full", "Toutes les places sont prises."));
    }
    let version: i32 = sqlx::query_scalar("SELECT rules_version FROM tontines WHERE id = $1")
        .bind(t.id)
        .fetch_one(&mut *conn)
        .await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO memberships (id, tontine_id, user_id, status, accepted_rules_version)
         VALUES ($1,$2,$3,'pending',$4)
         ON CONFLICT (tontine_id, user_id) DO UPDATE
            SET status = 'pending', accepted_rules_version = excluded.accepted_rules_version
            WHERE memberships.status IN ('left','rejected','removed')
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(t.id)
    .bind(user)
    .bind(version)
    .fetch_optional(&mut *conn)
    .await?;
    let id = id.ok_or_else(|| AppError::conflict("already_member", "Vous avez déjà rejoint ou demandé ce groupe."))?;
    event(conn, id, t.id, user, "requested").await?;
    let body = format!("Une demande d'adhésion attend votre validation dans « {} ».", t.name);
    let dedupe = format!("join:{id}:{}", Uuid::new_v4());
    let notice = Notice { kind: "invitation", title: "Nouvelle demande", body: &body, tontine: Some(t.id), dedupe: &dedupe };
    notifications::send(conn, t.organizer_id, &notice).await?;
    Ok(())
}

#[utoipa::path(get, path = "/tontines/{id}/members", tag = "membership", params(("id" = Uuid, Path)),
    responses((status = 200, body = Vec<Member>)))]
async fn members(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Vec<Member>>> {
    let me = tontines::require_member(&state.db, id, user.id).await?;
    let organizer = me.role == "organizer";
    let mut rows = sqlx::query_as::<_, Member>(
        "SELECT m.id, u.full_name, u.phone, m.role, m.status, m.payout_position,
                m.accepted_rules_version = t.rules_version AS rules_accepted, m.joined_at
         FROM memberships m JOIN users u ON u.id = m.user_id JOIN tontines t ON t.id = m.tontine_id
         WHERE m.tontine_id = $1 AND (m.status = 'active' OR ($2 AND m.status = 'pending'))
         ORDER BY m.payout_position NULLS LAST, m.joined_at NULLS LAST, m.created_at",
    )
    .bind(id)
    .bind(organizer)
    .fetch_all(&state.db)
    .await?;
    for row in &mut rows {
        row.phone = mask_phone(&row.phone);
    }
    Ok(Json(rows))
}

#[utoipa::path(get, path = "/tontines/{id}/members/{member_id}/reputation", tag = "reputation",
    params(("id" = Uuid, Path), ("member_id" = Uuid, Path)), responses((status = 200, body = reputation::Reputation)))]
async fn member_reputation(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, member_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<reputation::Reputation>> {
    let me = tontines::require_member(&state.db, id, user.id).await?;
    // L'organisateur consulte aussi les candidats avant de les accepter.
    let target: Option<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM memberships WHERE id = $1 AND tontine_id = $2 AND (status = 'active' OR $3)",
    )
    .bind(member_id)
    .bind(id)
    .bind(me.role == "organizer")
    .fetch_optional(&state.db)
    .await?;
    Ok(Json(reputation::compute(&state.db, target.ok_or_else(AppError::not_found)?).await?))
}

#[utoipa::path(post, path = "/tontines/{id}/invitations", tag = "membership", params(("id" = Uuid, Path)),
    request_body = InvitationRequest, responses((status = 201, body = InvitationCreated)))]
async fn invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<InvitationRequest>,
) -> AppResult<(StatusCode, Json<InvitationCreated>)> {
    tontines::require_organizer(&state.db, id, user.id).await?;
    let t = tontines::load(&state.db, id).await?;
    if t.status != "pending" {
        return Err(AppError::conflict("not_open", "Ouvrez la tontine aux adhésions avant d'inviter."));
    }
    let max_uses = req.max_uses.unwrap_or(t.max_members - 1).clamp(1, 100);
    let ttl = req.ttl_hours.unwrap_or(168).clamp(1, 720);
    let token = random_token();
    let invitation = Uuid::new_v4();
    let mut tx = state.db.begin().await?;
    let expires_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO invitations (id, tontine_id, created_by, token_hash, max_uses, expires_at)
         VALUES ($1,$2,$3,$4,$5, now() + make_interval(hours => $6)) RETURNING expires_at",
    )
    .bind(invitation)
    .bind(id)
    .bind(user.id)
    .bind(sha256_hex(&token))
    .bind(max_uses)
    .bind(ttl)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.id), "invitation.create", "invitation", invitation, json!({"tontine": id})).await?;
    tx.commit().await?;
    let url = format!("{}/i/{token}", state.config.public_base_url);
    Ok((StatusCode::CREATED, Json(InvitationCreated { id: invitation, token, url, expires_at })))
}

#[utoipa::path(get, path = "/tontines/{id}/invitations", tag = "membership", params(("id" = Uuid, Path)),
    responses((status = 200, body = Vec<InvitationView>)))]
async fn invitations(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<InvitationView>>> {
    tontines::require_organizer(&state.db, id, user.id).await?;
    let rows = sqlx::query_as::<_, InvitationView>(
        "SELECT id, uses, max_uses, expires_at FROM invitations
         WHERE tontine_id = $1 AND revoked_at IS NULL AND expires_at > now() ORDER BY created_at DESC LIMIT 50",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(delete, path = "/tontines/{id}/invitations/{invitation_id}", tag = "membership",
    params(("id" = Uuid, Path), ("invitation_id" = Uuid, Path)), responses((status = 204)))]
async fn revoke_invitation(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, invitation_id)): Path<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    tontines::require_organizer(&state.db, id, user.id).await?;
    let done = sqlx::query("UPDATE invitations SET revoked_at = now() WHERE id = $1 AND tontine_id = $2")
        .bind(invitation_id)
        .bind(id)
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn invited_tontine(state: &AppState, token: &str) -> AppResult<(Uuid, Tontine)> {
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, tontine_id FROM invitations
         WHERE token_hash = $1 AND revoked_at IS NULL AND expires_at > now() AND uses < max_uses",
    )
    .bind(sha256_hex(token))
    .fetch_optional(&state.db)
    .await?;
    let (invitation, tontine) =
        row.ok_or_else(|| AppError::conflict("invitation_invalid", "Invitation invalide ou expirée."))?;
    Ok((invitation, tontines::load(&state.db, tontine).await?))
}

#[utoipa::path(get, path = "/invitations/{token}", tag = "membership", params(("token" = String, Path)),
    responses((status = 200, body = Tontine)))]
async fn preview(State(state): State<AppState>, _user: AuthUser, Path(token): Path<String>) -> AppResult<Json<Tontine>> {
    let (_, mut t) = invited_tontine(&state, &token).await?;
    t.draw_seed = None;
    Ok(Json(t))
}

#[utoipa::path(post, path = "/invitations/{token}/join", tag = "membership", params(("token" = String, Path)),
    responses((status = 200, body = Tontine)))]
async fn join_invited(State(state): State<AppState>, user: AuthUser, Path(token): Path<String>) -> AppResult<Json<Tontine>> {
    let (invitation, t) = invited_tontine(&state, &token).await?;
    let mut tx = state.db.begin().await?;
    request_join(&mut tx, &t, user.id).await?;
    let used = sqlx::query(
        "UPDATE invitations SET uses = uses + 1 WHERE id = $1 AND uses < max_uses AND revoked_at IS NULL",
    )
    .bind(invitation)
    .execute(&mut *tx)
    .await?;
    if used.rows_affected() != 1 {
        return Err(AppError::conflict("invitation_invalid", "Invitation épuisée."));
    }
    tx.commit().await?;
    Ok(Json(t))
}

#[utoipa::path(post, path = "/tontines/{id}/join", tag = "membership", params(("id" = Uuid, Path)), responses((status = 204)))]
async fn join_public(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let t = tontines::load(&state.db, id).await?;
    if t.visibility != "public" {
        return Err(AppError::not_found());
    }
    let mut tx = state.db.begin().await?;
    request_join(&mut tx, &t, user.id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/tontines/{id}/members/{member_id}/{decision}", tag = "membership",
    params(("id" = Uuid, Path), ("member_id" = Uuid, Path), ("decision" = String, Path, description = "approve, reject ou remove")),
    responses((status = 204), (status = 409)))]
async fn decide(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, member_id, decision)): Path<(Uuid, Uuid, String)>,
) -> AppResult<StatusCode> {
    tontines::require_organizer(&state.db, id, user.id).await?;
    let t = tontines::load(&state.db, id).await?;
    let (from, to, kind) = match decision.as_str() {
        "approve" => ("pending", "active", "approved"),
        "reject" => ("pending", "rejected", "rejected"),
        "remove" => ("active", "removed", "removed"),
        _ => return Err(AppError::not_found()),
    };
    let mut tx = state.db.begin().await?;
    let (status, max) = tontines::lock(&mut tx, id).await?;
    if to == "active" {
        // Le verrou sur le compte sérialise avec une désactivation simultanée.
        let account: Option<String> = sqlx::query_scalar(
            "SELECT u.status FROM users u JOIN memberships m ON m.user_id = u.id
             WHERE m.id = $1 AND m.tontine_id = $2 FOR UPDATE OF u",
        )
        .bind(member_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if account.is_some_and(|s| s != "active") {
            return Err(AppError::conflict("account_inactive", "Ce compte n'est plus actif."));
        }
    }
    if status != "pending" && status != "draft" {
        return Err(AppError::conflict("already_started", "La composition est figée après le démarrage."));
    }
    if to == "active" {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM memberships WHERE tontine_id = $1 AND status = 'active'")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if count >= i64::from(max) {
            return Err(AppError::conflict("tontine_full", "Toutes les places sont prises."));
        }
    }
    let target: Option<Uuid> = sqlx::query_scalar(
        "UPDATE memberships SET status = $4, payout_position = NULL,
                joined_at = CASE WHEN $4 = 'active' THEN now() ELSE joined_at END
         WHERE id = $1 AND tontine_id = $2 AND status = $3 AND role = 'member' RETURNING user_id",
    )
    .bind(member_id)
    .bind(id)
    .bind(from)
    .bind(to)
    .fetch_optional(&mut *tx)
    .await?;
    let target = target.ok_or_else(|| AppError::conflict("bad_status", "Cette demande a déjà été traitée."))?;
    event(&mut tx, member_id, id, user.id, kind).await?;
    let (title, body) = match to {
        "active" => ("Adhésion acceptée", format!("Bienvenue dans « {} ».", t.name)),
        "rejected" => ("Adhésion refusée", format!("Votre demande pour « {} » n'a pas été retenue.", t.name)),
        _ => ("Retrait du groupe", format!("Vous ne faites plus partie de « {} ».", t.name)),
    };
    let dedupe = format!("membership:{member_id}:{}", Uuid::new_v4());
    let notice = Notice { kind: "invitation", title, body: &body, tontine: Some(id), dedupe: &dedupe };
    notifications::send(&mut tx, target, &notice).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/tontines/{id}/leave", tag = "membership", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409)))]
async fn leave(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let mine = tontines::membership(&state.db, id, user.id)
        .await?
        .filter(|m| m.status == "active" || m.status == "pending")
        .ok_or_else(AppError::not_found)?;
    if mine.role == "organizer" {
        return Err(AppError::conflict("organizer_cannot_leave", "L'organisateur doit annuler la tontine."));
    }
    let mut tx = state.db.begin().await?;
    let (status, _) = tontines::lock(&mut tx, id).await?;
    if status == "active" || status == "suspended" {
        return Err(AppError::conflict(
            "engaged",
            "La tontine a démarré : vos engagements courent jusqu'au dernier cycle. Ouvrez un litige en cas de difficulté.",
        ));
    }
    sqlx::query("UPDATE memberships SET status = 'left', payout_position = NULL WHERE id = $1")
        .bind(mine.id)
        .execute(&mut *tx)
        .await?;
    event(&mut tx, mine.id, id, user.id, "left").await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/tontines/{id}/history", tag = "membership", params(("id" = Uuid, Path)),
    responses((status = 200, body = Vec<MembershipEvent>)))]
async fn history(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<MembershipEvent>>> {
    tontines::require_member(&state.db, id, user.id).await?;
    let rows = sqlx::query_as::<_, MembershipEvent>(
        "SELECT u.full_name, a.full_name AS actor_name, e.event, e.created_at
         FROM membership_events e
         JOIN memberships m ON m.id = e.membership_id JOIN users u ON u.id = m.user_id
         JOIN users a ON a.id = e.actor_id
         WHERE e.tontine_id = $1 ORDER BY e.id DESC LIMIT 200",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(members))
        .routes(routes!(member_reputation))
        .routes(routes!(invite, invitations))
        .routes(routes!(revoke_invitation))
        .routes(routes!(preview))
        .routes(routes!(join_invited))
        .routes(routes!(join_public))
        .routes(routes!(decide))
        .routes(routes!(leave))
        .routes(routes!(history))
}
