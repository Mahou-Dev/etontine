//! Séquestre virtuel : une **simulation comptable**, ni compte bancaire ni séquestre réglementé.
//! Les fonds d'un cycle ne sortent que si le cycle est complet et qu'aucun litige ne bloque.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    modules::{
        accounting::{self, Account, Posting, TxType},
        audit, notifications,
        notifications::Notice,
        tontines,
    },
    security::{format_xof, random_token},
    state::AppState,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

pub const NOTICE: &str = "Portefeuille virtuel de démonstration : ce n'est ni un compte bancaire ni un séquestre réglementé.";

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Releasable {
    pub cycle_id: Uuid,
    pub number: i32,
    pub beneficiary_name: String,
    #[serde(skip)]
    pub beneficiary_user_id: Uuid,
    pub amount: i64,
    /// Vrai si des membres défaillants n'ont pas cotisé : leur dette reste due.
    pub partial: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Funds {
    /// Total des cotisations encaissées, remboursements déduits.
    pub collected: i64,
    /// Détenu pour des cycles encore incomplets.
    pub blocked: i64,
    /// Détenu pour des cycles complets, libérable.
    pub available: i64,
    /// Total libéré vers les bénéficiaires.
    pub released: i64,
    /// Libéré mais pas encore versé.
    pub pending_payout: i64,
    pub releasable_cycle: Option<Releasable>,
    /// L'appelant peut libérer : organisateur ou bénéficiaire du cycle.
    pub can_release: bool,
    /// Page de simulation d'un versement en attente (organisateur ou bénéficiaire).
    pub payout_simulation_url: Option<String>,
    /// Pourquoi la libération est impossible, le cas échéant.
    pub release_blocked_reason: Option<String>,
    pub notice: String,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct GroupWallet {
    pub tontine_id: Uuid,
    pub name: String,
    pub status: String,
    pub held: i64,
    pub my_contributed: i64,
    pub my_received: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Wallet {
    pub contributed: i64,
    pub received: i64,
    pub groups: Vec<GroupWallet>,
    pub notice: String,
}

#[derive(Serialize, ToSchema)]
pub struct ReleaseResult {
    pub payout_id: Uuid,
    pub amount: i64,
    pub simulation_url: String,
}

async fn balance(conn: &mut PgConnection, code: String) -> AppResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(sum(CASE e.direction WHEN 'credit' THEN e.amount ELSE -e.amount END), 0)::bigint
         FROM ledger_entries e JOIN ledger_accounts a ON a.id = e.account_id WHERE a.code = $1",
    )
    .bind(code)
    .fetch_one(conn)
    .await?)
}

/// Après ce délai au-delà de la grâce, la cagnotte réunie peut être libérée sans les retardataires.
pub const DEFAULT_DELAY_DAYS: i32 = 15;

/// Ce qui peut être libéré maintenant : d'abord les arriérés réglés après une libération,
/// sinon le prochain cycle, s'il est complet ou en défaillance prolongée.
async fn next_releasable(conn: &mut PgConnection, tontine: Uuid) -> AppResult<Option<Releasable>> {
    Ok(sqlx::query_as::<_, Releasable>(
        "WITH totals AS (
            SELECT cy.id, cy.number, cy.status, cy.due_date, cy.beneficiary_id, t.grace_days,
                (SELECT coalesce(sum(p.amount), 0) FROM payments p JOIN contributions c ON c.id = p.contribution_id
                  WHERE c.cycle_id = cy.id AND p.status = 'succeeded')::bigint
                - (SELECT coalesce(sum(amount), 0) FROM payouts o WHERE o.cycle_id = cy.id AND o.status <> 'failed')::bigint AS amount,
                EXISTS (SELECT 1 FROM payouts o WHERE o.cycle_id = cy.id AND o.status = 'pending') AS in_flight
            FROM cycles cy JOIN tontines t ON t.id = cy.tontine_id WHERE cy.tontine_id = $1
         ),
         candidate AS (
            (SELECT *, false AS partial FROM totals WHERE status IN ('released','paid') AND amount > 0 AND NOT in_flight
              ORDER BY number LIMIT 1)
            UNION ALL
            (SELECT *, status = 'collecting' AS partial FROM totals WHERE status IN ('collecting','funded')
              ORDER BY number LIMIT 1)
         )
         SELECT c.id AS cycle_id, c.number, u.full_name AS beneficiary_name, m.user_id AS beneficiary_user_id,
                c.amount, c.partial
         FROM candidate c JOIN memberships m ON m.id = c.beneficiary_id JOIN users u ON u.id = m.user_id
         WHERE c.amount > 0 AND (NOT c.partial OR (now() AT TIME ZONE 'UTC')::date > c.due_date + c.grace_days + $2)
         LIMIT 1",
    )
    .bind(tontine)
    .bind(DEFAULT_DELAY_DAYS)
    .fetch_optional(conn)
    .await?)
}

async fn blocking_reason(conn: &mut PgConnection, tontine: Uuid, cycle: Uuid) -> AppResult<Option<String>> {
    let status: String = sqlx::query_scalar("SELECT status FROM tontines WHERE id = $1")
        .bind(tontine)
        .fetch_one(&mut *conn)
        .await?;
    if status != "active" {
        return Ok(Some("La tontine n'est pas active.".into()));
    }
    let disputed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM disputes WHERE tontine_id = $1 AND (cycle_id IS NULL OR cycle_id = $2)
                        AND blocks_release AND status IN ('open','mediation','arbitration'))",
    )
    .bind(tontine)
    .bind(cycle)
    .fetch_one(conn)
    .await?;
    Ok(disputed.then(|| "Un litige est en cours : la libération est suspendue jusqu'à la décision.".into()))
}

#[utoipa::path(get, path = "/tontines/{id}/funds", tag = "escrow", params(("id" = Uuid, Path)),
    responses((status = 200, body = Funds)))]
async fn funds(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Funds>> {
    let me = tontines::require_member(&state.db, id, user.id).await?;
    let mut conn = state.db.acquire().await?;
    let collected: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(coalesce(received_amount, amount)), 0)::bigint FROM payments
         WHERE tontine_id = $1 AND status IN ('succeeded','review')",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let held = balance(&mut conn, format!("escrow:{id}")).await?;
    let pending_payout = balance(&mut conn, format!("payable:{id}")).await?;
    let released: i64 = sqlx::query_scalar("SELECT coalesce(sum(amount), 0)::bigint FROM payouts WHERE tontine_id = $1 AND status <> 'failed'")
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    let releasable = next_releasable(&mut conn, id).await?;
    let available = releasable.as_ref().map_or(0, |r| r.amount);
    let reason = match &releasable {
        Some(r) => blocking_reason(&mut conn, id, r.cycle_id).await?,
        None => None,
    };
    let payout_ref: Option<String> = sqlx::query_scalar(
        "SELECT provider_ref FROM payouts WHERE tontine_id = $1 AND status = 'pending' AND ($2 OR beneficiary_user_id = $3) LIMIT 1",
    )
    .bind(id)
    .bind(me.role == "organizer")
    .bind(user.id)
    .fetch_optional(&mut *conn)
    .await?;
    let can_release = reason.is_none()
        && releasable.as_ref().is_some_and(|r| me.role == "organizer" || r.beneficiary_user_id == user.id);
    Ok(Json(Funds {
        collected,
        blocked: held - available,
        available,
        released,
        pending_payout,
        releasable_cycle: releasable,
        can_release,
        payout_simulation_url: payout_ref
            .map(|r| format!("{}/sandbox/wave/payouts/{r}", state.config.public_base_url)),
        release_blocked_reason: reason,
        notice: NOTICE.into(),
    }))
}

#[utoipa::path(get, path = "/me/wallet", tag = "escrow", responses((status = 200, body = Wallet)))]
async fn wallet(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Wallet>> {
    let groups = sqlx::query_as::<_, GroupWallet>(
        "SELECT t.id AS tontine_id, t.name, t.status,
            coalesce((SELECT sum(CASE e.direction WHEN 'credit' THEN e.amount ELSE -e.amount END)
                FROM ledger_entries e JOIN ledger_accounts a ON a.id = e.account_id
                WHERE a.code = 'escrow:' || t.id), 0)::bigint AS held,
            coalesce((SELECT sum(amount) FROM payments p WHERE p.tontine_id = t.id AND p.user_id = $1
                AND p.status = 'succeeded'), 0)::bigint AS my_contributed,
            coalesce((SELECT sum(amount) FROM payouts o WHERE o.tontine_id = t.id AND o.beneficiary_user_id = $1
                AND o.status = 'succeeded'), 0)::bigint AS my_received
         FROM tontines t JOIN memberships m ON m.tontine_id = t.id
         WHERE m.user_id = $1 AND m.status = 'active' AND t.status IN ('active','suspended','closed','cancelled')
           AND t.started_at IS NOT NULL
         ORDER BY t.created_at DESC",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Wallet {
        contributed: groups.iter().map(|g| g.my_contributed).sum(),
        received: groups.iter().map(|g| g.my_received).sum(),
        groups,
        notice: NOTICE.into(),
    }))
}

#[utoipa::path(post, path = "/cycles/{id}/release", tag = "escrow", params(("id" = Uuid, Path)),
    responses((status = 201, body = ReleaseResult), (status = 409)))]
async fn release(
    State(state): State<AppState>,
    user: AuthUser,
    Path(cycle): Path<Uuid>,
) -> AppResult<(StatusCode, Json<ReleaseResult>)> {
    let tontine: Uuid = sqlx::query_scalar("SELECT tontine_id FROM cycles WHERE id = $1")
        .bind(cycle)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(AppError::not_found)?;
    // Organisateur, bénéficiaire ou plateforme : un organisateur absent ne bloque pas les fonds.
    let member = if user.is_admin() { None } else { Some(tontines::require_member(&state.db, tontine, user.id).await?) };
    let mut tx = state.db.begin().await?;
    tontines::lock(&mut tx, tontine).await?;
    let ready = next_releasable(&mut tx, tontine).await?.filter(|r| r.cycle_id == cycle);
    if let Some(m) = &member {
        let beneficiary = ready.as_ref().is_some_and(|r| r.beneficiary_user_id == user.id);
        if m.role != "organizer" && !beneficiary {
            return Err(AppError::forbidden());
        }
    }
    let ready = ready.ok_or_else(|| {
        AppError::conflict("not_releasable", "Ce cycle n'est pas libérable (incomplet, déjà libéré ou hors tour).")
    })?;
    if let Some(reason) = blocking_reason(&mut tx, tontine, cycle).await? {
        return Err(AppError::conflict("release_blocked", reason));
    }
    let beneficiary = ready.beneficiary_user_id;
    let payout_id = Uuid::new_v4();
    let reference = format!("release:{payout_id}");
    accounting::post(
        &mut tx,
        Posting {
            reference: &reference,
            tx_type: TxType::Release,
            tontine,
            description: "Libération des fonds du cycle",
            debit: Account::Escrow(tontine),
            credit: Account::Payable(tontine),
            amount: ready.amount,
            reverses: None,
        },
    )
    .await?;
    let provider_ref = format!("po-sandbox-{}", random_token());
    sqlx::query(
        "INSERT INTO payouts (id, cycle_id, tontine_id, beneficiary_user_id, amount, provider_ref)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(payout_id)
    .bind(cycle)
    .bind(tontine)
    .bind(beneficiary)
    .bind(ready.amount)
    .bind(&provider_ref)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE cycles SET status = 'released', released_at = now() WHERE id = $1")
        .bind(cycle)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "funds.release", "cycle", cycle, json!({"amount": ready.amount, "partial": ready.partial})).await?;
    let body = format!("{} libérés pour le cycle {}.", format_xof(ready.amount), ready.number);
    let dedupe = format!("release:{payout_id}");
    let notice =
        Notice { kind: "funds_released", title: "Fonds libérés", body: &body, tontine: Some(tontine), dedupe: &dedupe };
    notifications::send_members(&mut tx, tontine, &notice).await?;
    tx.commit().await?;
    let simulation_url = format!("{}/sandbox/wave/payouts/{provider_ref}", state.config.public_base_url);
    Ok((StatusCode::CREATED, Json(ReleaseResult { payout_id, amount: ready.amount, simulation_url })))
}

/// Remboursement par écriture compensatrice. Réservé à l'administration.
pub async fn refund(conn: &mut PgConnection, admin: Uuid, payment: Uuid) -> AppResult<()> {
    let tontine: Uuid = sqlx::query_scalar("SELECT tontine_id FROM payments WHERE id = $1")
        .bind(payment)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(AppError::not_found)?;
    tontines::lock(conn, tontine).await?;
    let (status, amount, contribution, paid_late): (String, i64, Uuid, bool) = sqlx::query_as(
        "SELECT status, coalesce(received_amount, amount), contribution_id, paid_late FROM payments WHERE id = $1 FOR UPDATE",
    )
    .bind(payment)
    .fetch_one(&mut *conn)
    .await?;
    let cycle: Uuid = sqlx::query_scalar("SELECT cycle_id FROM contributions WHERE id = $1")
        .bind(contribution)
        .fetch_one(&mut *conn)
        .await?;
    let applied = status == "succeeded";
    if !(applied || status == "review") {
        return Err(AppError::conflict("not_refundable", "Ce paiement n'est pas remboursable."));
    }
    if applied {
        // On ne rembourse que de l'argent du cycle qui n'a pas encore été libéré.
        let unreleased: i64 = sqlx::query_scalar(
            "SELECT (SELECT coalesce(sum(p.amount), 0) FROM payments p JOIN contributions c ON c.id = p.contribution_id
                      WHERE c.cycle_id = $1 AND p.status = 'succeeded')::bigint
                  - (SELECT coalesce(sum(amount), 0) FROM payouts WHERE cycle_id = $1 AND status <> 'failed')::bigint",
        )
        .bind(cycle)
        .fetch_one(&mut *conn)
        .await?;
        if unreleased < amount {
            return Err(AppError::conflict("already_released", "Les fonds de ce cycle ont déjà été libérés."));
        }
    }
    let original: Uuid = sqlx::query_scalar("SELECT id FROM journal_transactions WHERE reference = $1")
        .bind(format!("payment:{payment}"))
        .fetch_one(&mut *conn)
        .await?;
    let reference = format!("refund:{payment}");
    accounting::post(
        conn,
        Posting {
            reference: &reference,
            tx_type: TxType::Refund,
            tontine,
            description: "Remboursement (écriture compensatrice)",
            debit: Account::Escrow(tontine),
            credit: Account::Psp,
            amount,
            reverses: Some(original),
        },
    )
    .await?;
    sqlx::query("UPDATE payments SET status = 'refunded' WHERE id = $1").bind(payment).execute(&mut *conn).await?;
    if applied {
        sqlx::query(
            "UPDATE contributions SET status = 'due', paid_at = NULL, paid_late = NULL, penalty_exempt = NOT $2 WHERE id = $1",
        )
            .bind(contribution)
            .bind(paid_late)
            .execute(&mut *conn)
            .await?;
        sqlx::query("UPDATE cycles SET status = 'collecting' WHERE id = $1 AND status = 'funded'").bind(cycle).execute(&mut *conn).await?;
    }
    audit::record(conn, Some(admin), "payment.refund", "payment", payment, json!({"amount": amount})).await
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(funds)).routes(routes!(wallet)).routes(routes!(release))
}
