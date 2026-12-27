//! Paiements. Le seul prestataire branché est un **simulateur local** au format des
//! webhooks Wave (`Wave-Signature: t=…,v1=…`). Aucun argent réel ne circule.
//!
//! Règle d'or : seul un webhook signé peut marquer une cotisation comme payée.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    modules::{
        accounting::{self, Account, Posting, TxType},
        audit, notifications,
        notifications::{penalty_for, Notice},
        tontines,
    },
    security::{format_xof, hmac_hex, hmac_verify, random_token},
    state::AppState,
};
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Html,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

pub const PROVIDER: &str = "wave_sandbox";
const SIGNATURE_TOLERANCE_SECS: i64 = 300;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Payment {
    pub id: Uuid,
    pub contribution_id: Uuid,
    pub tontine_id: Uuid,
    pub amount: i64,
    pub penalty_amount: i64,
    pub status: String,
    pub failure_reason: Option<String>,
    pub provider: String,
    #[serde(skip)]
    pub provider_ref: String,
    /// Page de paiement, présente tant que le paiement est en attente.
    #[sqlx(default)]
    pub checkout_url: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub confirmed_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Receipt {
    pub payment_id: Uuid,
    pub journal_reference: String,
    pub payer_name: String,
    pub tontine_name: String,
    pub cycle_number: i32,
    pub amount: i64,
    pub penalty_amount: i64,
    pub confirmed_at: DateTime<Utc>,
    pub status: String,
    #[sqlx(default)]
    pub notice: String,
}

const PAYMENT_SELECT: &str = "SELECT id, contribution_id, tontine_id, amount, penalty_amount, status, failure_reason,
    provider, provider_ref, expires_at, created_at, confirmed_at FROM payments";

async fn load_owned(state: &AppState, conn: &mut PgConnection, id: Uuid, user: Uuid) -> AppResult<Payment> {
    let sql = sqlx::AssertSqlSafe(format!("{PAYMENT_SELECT} WHERE id = $1 AND user_id = $2"));
    let mut p = sqlx::query_as::<_, Payment>(sql)
        .bind(id)
        .bind(user)
        .fetch_optional(conn)
        .await?
        .ok_or_else(AppError::not_found)?;
    if p.status == "pending" {
        p.checkout_url = Some(format!("{}/sandbox/wave/checkout/{}", state.config.public_base_url, p.provider_ref));
    }
    Ok(p)
}

#[derive(sqlx::FromRow)]
struct Payable {
    status: String,
    amount_due: i64,
    penalty_due: i64,
    cycle_number: i32,
    due_date: NaiveDate,
    membership_id: Uuid,
    penalty_type: String,
    penalty_value: i64,
    grace_days: i32,
    penalty_exempt: bool,
}

#[utoipa::path(post, path = "/contributions/{id}/pay", tag = "payments",
    params(("id" = Uuid, Path), ("Idempotency-Key" = String, Header, description = "8 à 100 caractères, unique par intention de paiement")),
    responses((status = 201, body = Payment), (status = 409), (status = 422)))]
async fn pay(
    State(state): State<AppState>,
    user: AuthUser,
    Path(contribution_id): Path<Uuid>,
    headers: HeaderMap,
) -> AppResult<(StatusCode, Json<Payment>)> {
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|k| (8..=100).contains(&k.len()))
        .ok_or_else(|| AppError::invalid("En-tête Idempotency-Key requis."))?;
    // La cotisation doit appartenir à l'appelant (protection IDOR).
    let tontine: Uuid = sqlx::query_scalar(
        "SELECT c.tontine_id FROM contributions c JOIN memberships m ON m.id = c.membership_id
         WHERE c.id = $1 AND m.user_id = $2",
    )
    .bind(contribution_id)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(AppError::not_found)?;

    let mut tx = state.db.begin().await?;
    let (status, _) = tontines::lock(&mut tx, tontine).await?;
    let replay: Option<(Uuid, Uuid)> =
        sqlx::query_as("SELECT id, contribution_id FROM payments WHERE user_id = $1 AND idempotency_key = $2")
            .bind(user.id)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((payment, original)) = replay {
        if original != contribution_id {
            return Err(AppError::invalid("Cette clé d'idempotence a servi pour une autre cotisation."));
        }
        let p = load_owned(&state, &mut tx, payment, user.id).await?;
        return Ok((StatusCode::OK, Json(p)));
    }
    if status != "active" {
        return Err(AppError::conflict("tontine_not_active", "Les paiements sont fermés pour cette tontine."));
    }
    let c = sqlx::query_as::<_, Payable>(
        "SELECT c.status, c.amount_due, c.penalty_due, cy.number AS cycle_number, cy.due_date, c.membership_id,
                t.penalty_type, t.penalty_value, t.grace_days, c.penalty_exempt
         FROM contributions c JOIN cycles cy ON cy.id = c.cycle_id JOIN tontines t ON t.id = c.tontine_id
         WHERE c.id = $1 FOR UPDATE OF c",
    )
    .bind(contribution_id)
    .fetch_one(&mut *tx)
    .await?;
    if c.status != "due" {
        return Err(AppError::conflict("already_paid", "Cette cotisation est déjà réglée."));
    }
    let older: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM contributions c JOIN cycles cy ON cy.id = c.cycle_id
                        WHERE c.membership_id = $1 AND c.status = 'due' AND cy.number < $2)",
    )
    .bind(c.membership_id)
    .bind(c.cycle_number)
    .fetch_one(&mut *tx)
    .await?;
    if older {
        return Err(AppError::conflict("pay_oldest_first", "Réglez d'abord la cotisation la plus ancienne."));
    }
    sqlx::query("UPDATE payments SET status = 'expired' WHERE contribution_id = $1 AND status = 'pending' AND expires_at <= now()")
        .bind(contribution_id)
        .execute(&mut *tx)
        .await?;
    // Un paiement déjà en cours est repris : jamais deux débits pour une cotisation.
    let pending: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM payments WHERE contribution_id = $1 AND status = 'pending'")
            .bind(contribution_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(id) = pending {
        let p = load_owned(&state, &mut tx, id, user.id).await?;
        tx.commit().await?;
        return Ok((StatusCode::OK, Json(p)));
    }

    let late = !c.penalty_exempt && (Utc::now().date_naive() - c.due_date).num_days() > i64::from(c.grace_days);
    let penalty = if c.penalty_due > 0 {
        c.penalty_due
    } else if late {
        penalty_for(&c.penalty_type, c.penalty_value, c.amount_due)
    } else {
        0
    };
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO payments (id, contribution_id, tontine_id, user_id, provider, provider_ref, idempotency_key,
                               amount, penalty_amount, paid_late, expires_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10, now() + interval '15 minutes')",
    )
    .bind(id)
    .bind(contribution_id)
    .bind(tontine)
    .bind(user.id)
    .bind(PROVIDER)
    .bind(format!("cos-sandbox-{}", random_token()))
    .bind(key)
    .bind(c.amount_due + penalty)
    .bind(penalty)
    .bind(late)
    .execute(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.id), "payment.initiate", "payment", id, json!({"amount": c.amount_due + penalty}))
        .await?;
    let p = load_owned(&state, &mut tx, id, user.id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(p)))
}

#[utoipa::path(get, path = "/payments/{id}", tag = "payments", params(("id" = Uuid, Path)),
    responses((status = 200, body = Payment), (status = 404)))]
async fn status(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Payment>> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_owned(&state, &mut conn, id, user.id).await?))
}

#[utoipa::path(get, path = "/payments/{id}/receipt", tag = "payments", params(("id" = Uuid, Path)),
    responses((status = 200, body = Receipt), (status = 404)))]
async fn receipt(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Receipt>> {
    let mut r = sqlx::query_as::<_, Receipt>(
        "SELECT p.id AS payment_id, 'payment:' || p.id AS journal_reference, u.full_name AS payer_name,
                t.name AS tontine_name, cy.number AS cycle_number, p.amount, p.penalty_amount, p.confirmed_at, p.status
         FROM payments p JOIN users u ON u.id = p.user_id JOIN tontines t ON t.id = p.tontine_id
         JOIN contributions c ON c.id = p.contribution_id JOIN cycles cy ON cy.id = c.cycle_id
         WHERE p.id = $1 AND p.user_id = $2 AND p.status IN ('succeeded','refunded')",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(AppError::not_found)?;
    r.notice = "Reçu de simulation : aucune somme réelle n'a été débitée.".into();
    Ok(Json(r))
}

// ───────────── Webhook ─────────────

/// Signature au format Wave : HMAC-SHA256 de l'horodatage concaténé au corps brut.
pub fn signature_header(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut signed = timestamp.to_string().into_bytes();
    signed.extend_from_slice(body);
    format!("t={timestamp},v1={}", hmac_hex(secret, &signed))
}

pub fn verify_signature(secret: &str, header: &str, body: &[u8], now: i64) -> bool {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => timestamp = v.parse::<i64>().ok(),
            Some(("v1", v)) => signatures.push(v),
            _ => {}
        }
    }
    let Some(t) = timestamp else { return false };
    if now.saturating_sub(t).saturating_abs() > SIGNATURE_TOLERANCE_SECS {
        return false;
    }
    let mut signed = t.to_string().into_bytes();
    signed.extend_from_slice(body);
    signatures.iter().any(|s| hmac_verify(secret, &signed, s))
}

/// Vérifie puis applique un événement. L'événement et ses effets sont validés ensemble :
/// un échec annule tout et le prestataire peut réessayer.
pub async fn process_webhook(state: &AppState, signature: &str, body: &[u8]) -> AppResult<&'static str> {
    if !verify_signature(&state.config.wave_webhook_secret, signature, body, Utc::now().timestamp()) {
        return Err(AppError::unauthorized("bad_signature", "Signature invalide."));
    }
    let event: Value = serde_json::from_slice(body).map_err(|_| AppError::invalid("Événement illisible."))?;
    let field = |v: &Value| v.as_str().map(str::to_owned).ok_or_else(|| AppError::invalid("Champ manquant."));
    let event_id = field(&event["id"])?;
    let kind = field(&event["type"])?;
    let reference = field(&event["data"]["id"])?;

    let mut tx = state.db.begin().await?;
    let fresh = sqlx::query(
        "INSERT INTO webhook_events (provider, event_id, event_type, payload) VALUES ($1,$2,$3,$4)
         ON CONFLICT DO NOTHING",
    )
    .bind(PROVIDER)
    .bind(&event_id)
    .bind(&kind)
    .bind(&event)
    .execute(&mut *tx)
    .await?;
    if fresh.rows_affected() == 0 {
        return Ok("duplicate");
    }
    let outcome = match kind.as_str() {
        "checkout.session.completed" => {
            let amount = event["data"]["amount"].as_str().and_then(|a| a.parse::<i64>().ok());
            let xof = event["data"]["currency"] == "XOF";
            complete_checkout(&mut tx, &reference, amount.filter(|_| xof)).await?
        }
        "checkout.session.payment_failed" => fail_checkout(&mut tx, &reference).await?,
        "payout.completed" => complete_payout(&mut tx, &reference).await?,
        "payout.failed" => fail_payout(&mut tx, &reference).await?,
        _ => "ignored",
    };
    sqlx::query("UPDATE webhook_events SET outcome = $3 WHERE provider = $1 AND event_id = $2")
        .bind(PROVIDER)
        .bind(&event_id)
        .bind(outcome)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(outcome)
}

async fn fail_checkout(conn: &mut PgConnection, reference: &str) -> AppResult<&'static str> {
    let done = sqlx::query(
        "UPDATE payments SET status = 'failed', failure_reason = 'refused_by_provider'
         WHERE provider_ref = $1 AND status = 'pending'",
    )
    .bind(reference)
    .execute(conn)
    .await?;
    Ok(if done.rows_affected() == 1 { "failed" } else { "ignored" })
}

#[derive(sqlx::FromRow)]
struct Incoming {
    id: Uuid,
    contribution_id: Uuid,
    user_id: Uuid,
    amount: i64,
    penalty_amount: i64,
    paid_late: bool,
    status: String,
}

async fn complete_checkout(conn: &mut PgConnection, reference: &str, amount: Option<i64>) -> AppResult<&'static str> {
    let tontine: Option<Uuid> = sqlx::query_scalar("SELECT tontine_id FROM payments WHERE provider_ref = $1")
        .bind(reference)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(tontine) = tontine else { return Ok("unknown_reference") };
    let (tontine_status, _) = tontines::lock(conn, tontine).await?;
    let p = sqlx::query_as::<_, Incoming>(
        "SELECT id, contribution_id, user_id, amount, penalty_amount, paid_late, status
         FROM payments WHERE provider_ref = $1 FOR UPDATE",
    )
    .bind(reference)
    .fetch_one(&mut *conn)
    .await?;
    if matches!(p.status.as_str(), "succeeded" | "refunded" | "review") {
        return Ok("already_processed");
    }
    let Some(received) = amount.filter(|a| *a > 0) else {
        sqlx::query("UPDATE payments SET status = 'failed', failure_reason = 'unreadable_amount' WHERE id = $1")
            .bind(p.id)
            .execute(&mut *conn)
            .await?;
        audit::record(conn, None, "payment.unreadable_amount", "payment", p.id, json!({})).await?;
        return Ok("amount_mismatch");
    };
    let matches_request = received == p.amount;
    let still_due: bool = sqlx::query_scalar("SELECT status = 'due' FROM contributions WHERE id = $1 FOR UPDATE")
        .bind(p.contribution_id)
        .fetch_one(&mut *conn)
        .await?;
    // L'argent est arrivé : il est toujours comptabilisé, même s'il faudra le rembourser.
    let reference_tx = format!("payment:{}", p.id);
    accounting::post(
        conn,
        Posting {
            reference: &reference_tx,
            tx_type: TxType::Contribution,
            tontine,
            description: "Cotisation reçue",
            debit: Account::Psp,
            credit: Account::Escrow(tontine),
            amount: received,
            reverses: None,
        },
    )
    .await?;
    let applicable = matches_request && still_due && tontine_status != "cancelled" && tontine_status != "closed";
    let status = if applicable { "succeeded" } else { "review" };
    sqlx::query(
        "UPDATE payments SET status = $2, confirmed_at = now(), failure_reason = $3, received_amount = $4 WHERE id = $1",
    )
        .bind(p.id)
        .bind(status)
        .bind((!matches_request).then_some("amount_mismatch"))
        .bind((!matches_request).then_some(received))
        .execute(&mut *conn)
        .await?;
    audit::record(conn, None, "payment.confirmed", "payment", p.id, json!({"status": status, "expected": p.amount, "received": received})).await?;
    if !applicable {
        return Ok("needs_refund");
    }
    let cycle: Uuid = sqlx::query_scalar(
        "UPDATE contributions SET status = 'paid', paid_at = now(), paid_late = $2, penalty_due = $3
         WHERE id = $1 RETURNING cycle_id",
    )
    .bind(p.contribution_id)
    .bind(p.paid_late)
    .bind(p.penalty_amount)
    .fetch_one(&mut *conn)
    .await?;
    let body = format!("Votre paiement de {} est confirmé.", format_xof(p.amount));
    let dedupe = format!("paid:{}", p.id);
    let notice = Notice { kind: "payment_confirmed", title: "Paiement confirmé", body: &body, tontine: Some(tontine), dedupe: &dedupe };
    notifications::send(conn, p.user_id, &notice).await?;

    let funded: Option<i32> = sqlx::query_scalar(
        "UPDATE cycles SET status = 'funded' WHERE id = $1 AND status = 'collecting'
           AND NOT EXISTS (SELECT 1 FROM contributions WHERE cycle_id = $1 AND status = 'due')
         RETURNING number",
    )
    .bind(cycle)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(number) = funded {
        let body = format!("Le cycle {number} est complet. Les fonds peuvent être libérés.");
        let dedupe = format!("funded:{cycle}");
        let notice = Notice { kind: "beneficiary", title: "Cycle complet", body: &body, tontine: Some(tontine), dedupe: &dedupe };
        let targets: Vec<Uuid> = sqlx::query_scalar(
            "SELECT m.user_id FROM cycles cy JOIN memberships m ON m.id = cy.beneficiary_id WHERE cy.id = $1
             UNION SELECT organizer_id FROM tontines WHERE id = $2",
        )
        .bind(cycle)
        .bind(tontine)
        .fetch_all(&mut *conn)
        .await?;
        for user in targets {
            notifications::send(conn, user, &notice).await?;
        }
    }
    Ok("succeeded")
}

async fn complete_payout(conn: &mut PgConnection, reference: &str) -> AppResult<&'static str> {
    let tontine: Option<Uuid> = sqlx::query_scalar("SELECT tontine_id FROM payouts WHERE provider_ref = $1")
        .bind(reference)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(tontine) = tontine else { return Ok("unknown_reference") };
    tontines::lock(conn, tontine).await?;
    let payout: Option<(Uuid, Uuid, Uuid, i64)> = sqlx::query_as(
        "UPDATE payouts SET status = 'succeeded', confirmed_at = now()
         WHERE provider_ref = $1 AND status = 'pending' RETURNING id, cycle_id, beneficiary_user_id, amount",
    )
    .bind(reference)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, cycle, beneficiary, amount)) = payout else {
        let failed: bool = sqlx::query_scalar("SELECT status = 'failed' FROM payouts WHERE provider_ref = $1")
            .bind(reference)
            .fetch_one(&mut *conn)
            .await?;
        if failed {
            // Succès annoncé après un échec : à rapprocher manuellement avec le prestataire.
            audit::record(conn, None, "payout.conflict", "payout", reference, json!({})).await?;
            return Ok("conflict");
        }
        return Ok("already_processed");
    };
    let reference_tx = format!("payout:{id}");
    accounting::post(
        conn,
        Posting {
            reference: &reference_tx,
            tx_type: TxType::Payout,
            tontine,
            description: "Versement au bénéficiaire",
            debit: Account::Payable(tontine),
            credit: Account::Psp,
            amount,
            reverses: None,
        },
    )
    .await?;
    sqlx::query("UPDATE cycles SET status = 'paid', paid_at = now() WHERE id = $1").bind(cycle).execute(&mut *conn).await?;
    sqlx::query(
        "UPDATE tontines SET status = 'closed', closed_at = now() WHERE id = $1
           AND NOT EXISTS (SELECT 1 FROM cycles WHERE tontine_id = $1 AND status <> 'paid')
           AND NOT EXISTS (SELECT 1 FROM contributions WHERE tontine_id = $1 AND status = 'due')",
    )
    .bind(tontine)
    .execute(&mut *conn)
    .await?;
    let body = format!("{} vous ont été versés (simulation).", format_xof(amount));
    let dedupe = format!("payout:{id}");
    let notice = Notice { kind: "funds_released", title: "Fonds versés", body: &body, tontine: Some(tontine), dedupe: &dedupe };
    notifications::send(conn, beneficiary, &notice).await?;
    audit::record(conn, None, "payout.confirmed", "payout", id, json!({"amount": amount})).await?;
    Ok("succeeded")
}

/// Versement refusé : la libération est contre-passée et pourra être relancée.
async fn fail_payout(conn: &mut PgConnection, reference: &str) -> AppResult<&'static str> {
    let tontine: Option<Uuid> = sqlx::query_scalar("SELECT tontine_id FROM payouts WHERE provider_ref = $1")
        .bind(reference)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(tontine) = tontine else { return Ok("unknown_reference") };
    tontines::lock(conn, tontine).await?;
    let payout: Option<(Uuid, Uuid, i64)> = sqlx::query_as(
        "UPDATE payouts SET status = 'failed', confirmed_at = now()
         WHERE provider_ref = $1 AND status = 'pending' RETURNING id, cycle_id, amount",
    )
    .bind(reference)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, cycle, amount)) = payout else { return Ok("already_processed") };
    let release: Uuid = sqlx::query_scalar("SELECT id FROM journal_transactions WHERE reference = $1")
        .bind(format!("release:{id}"))
        .fetch_one(&mut *conn)
        .await?;
    let reference_tx = format!("payout-failed:{id}");
    accounting::post(
        conn,
        Posting {
            reference: &reference_tx,
            tx_type: TxType::PayoutReversal,
            tontine,
            description: "Versement échoué (écriture compensatrice)",
            debit: Account::Payable(tontine),
            credit: Account::Escrow(tontine),
            amount,
            reverses: Some(release),
        },
    )
    .await?;
    sqlx::query(
        "UPDATE cycles SET released_at = NULL, status = CASE WHEN EXISTS (
            SELECT 1 FROM contributions WHERE cycle_id = $1 AND status = 'due') THEN 'collecting' ELSE 'funded' END
         WHERE id = $1",
    )
    .bind(cycle)
    .execute(&mut *conn)
    .await?;
    audit::record(conn, None, "payout.failed", "payout", id, json!({"amount": amount})).await?;
    Ok("failed")
}

#[utoipa::path(post, path = "/webhooks/wave", tag = "payments",
    request_body(content = serde_json::Value, description = "Événement du prestataire, signé sur le corps brut"),
    params(("Wave-Signature" = String, Header)), responses((status = 200), (status = 401)))]
async fn webhook(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> AppResult<Json<Value>> {
    let signature = headers.get("wave-signature").and_then(|v| v.to_str().ok()).unwrap_or_default();
    let outcome = process_webhook(&state, signature, &body).await?;
    Ok(Json(json!({"outcome": outcome})))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(pay))
        .routes(routes!(status))
        .routes(routes!(receipt))
        .routes(routes!(webhook))
}

// ───────────── Simulateur (hors production uniquement) ─────────────

fn page(title: &str, body: &str) -> Html<String> {
    // Aucun contenu saisi par un utilisateur n'est injecté dans ces pages.
    Html(format!(
        "<!doctype html><html lang=fr><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>{title}</title><link rel=stylesheet href=/assets/sandbox.css>\
         <main><p class=flag>SIMULATION — aucun argent réel</p><h1>{title}</h1>{body}</main>"
    ))
}

async fn checkout_page(State(state): State<AppState>, Path(reference): Path<String>) -> AppResult<Html<String>> {
    let row: Option<(i64, String, Uuid)> =
        sqlx::query_as("SELECT amount, status, id FROM payments WHERE provider_ref = $1")
            .bind(&reference)
            .fetch_optional(&state.db)
            .await?;
    let (amount, status, id) = row.ok_or_else(AppError::not_found)?;
    let body = if status == "pending" {
        format!(
            "<p class=amount>{}</p><p>Référence {id}</p>\
             <form method=post action='/sandbox/wave/checkout/{reference}/confirm'><button>Confirmer le paiement</button></form>\
             <form method=post action='/sandbox/wave/checkout/{reference}/fail'><button class=ghost>Simuler un échec</button></form>",
            format_xof(amount)
        )
    } else {
        "<p>Ce paiement a déjà été traité. Revenez dans l'application.</p>".into()
    };
    Ok(page("Paiement de test", &body))
}

async fn emit(state: &AppState, event: Value) -> AppResult<&'static str> {
    let body = serde_json::to_vec(&event).map_err(AppError::internal)?;
    let header = signature_header(&state.config.wave_webhook_secret, Utc::now().timestamp(), &body);
    process_webhook(state, &header, &body).await
}

async fn checkout_outcome(
    State(state): State<AppState>,
    Path((reference, outcome)): Path<(String, String)>,
) -> AppResult<Html<String>> {
    let amount: i64 = sqlx::query_scalar("SELECT amount FROM payments WHERE provider_ref = $1")
        .bind(&reference)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(AppError::not_found)?;
    let kind = match outcome.as_str() {
        "confirm" => "checkout.session.completed",
        "fail" => "checkout.session.payment_failed",
        _ => return Err(AppError::not_found()),
    };
    let data = json!({"id": reference, "amount": amount.to_string(), "currency": "XOF"});
    emit(&state, json!({"id": format!("EV_{}", random_token()), "type": kind, "data": data})).await?;
    Ok(page("Terminé", "<p>Revenez dans l'application pour voir le résultat.</p>"))
}

async fn payout_page(State(state): State<AppState>, Path(reference): Path<String>) -> AppResult<Html<String>> {
    let row: Option<(i64, String)> = sqlx::query_as("SELECT amount, status FROM payouts WHERE provider_ref = $1")
        .bind(&reference)
        .fetch_optional(&state.db)
        .await?;
    let (amount, status) = row.ok_or_else(AppError::not_found)?;
    let body = if status == "pending" {
        format!(
            "<p class=amount>{}</p><form method=post action='/sandbox/wave/payouts/{reference}'>\
             <button>Confirmer le versement</button></form>\
             <form method=post action='/sandbox/wave/payouts/{reference}/fail'><button class=ghost>Simuler un échec</button></form>",
            format_xof(amount)
        )
    } else {
        "<p>Versement déjà confirmé.</p>".into()
    };
    Ok(page("Versement de test", &body))
}

async fn payout_fail(State(state): State<AppState>, Path(reference): Path<String>) -> AppResult<Html<String>> {
    let data = json!({"id": reference});
    emit(&state, json!({"id": format!("EV_{}", random_token()), "type": "payout.failed", "data": data})).await?;
    Ok(page("Terminé", "<p>Échec simulé. Le versement pourra être relancé.</p>"))
}

async fn payout_confirm(State(state): State<AppState>, Path(reference): Path<String>) -> AppResult<Html<String>> {
    let data = json!({"id": reference});
    emit(&state, json!({"id": format!("EV_{}", random_token()), "type": "payout.completed", "data": data})).await?;
    Ok(page("Terminé", "<p>Versement simulé. Revenez dans l'application.</p>"))
}

pub fn sandbox_router() -> Router<AppState> {
    Router::new()
        .route("/sandbox/wave/checkout/{reference}", get(checkout_page))
        .route("/sandbox/wave/checkout/{reference}/{outcome}", post(checkout_outcome))
        .route("/sandbox/wave/payouts/{reference}", get(payout_page).post(payout_confirm))
        .route("/sandbox/wave/payouts/{reference}/fail", post(payout_fail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        let body = br#"{"id":"EV_1"}"#;
        let header = signature_header("secret", 1_000, body);
        assert!(verify_signature("secret", &header, body, 1_100));
        assert!(!verify_signature("secret", &header, body, 1_301), "horodatage périmé");
        assert!(!verify_signature("autre", &header, body, 1_000));
        assert!(!verify_signature("secret", &header, br#"{"id":"EV_2"}"#, 1_000));
        assert!(!verify_signature("secret", "v1=abc", body, 1_000));
    }
}
