//! Comptabilité en partie double. Seul point d'écriture dans le grand livre.
//!
//! Plan de comptes :
//! - `psp:clearing` (actif)          : argent détenu chez le prestataire de paiement (simulé) ;
//! - `escrow:{tontine}` (passif)     : fonds détenus pour le groupe (séquestre virtuel) ;
//! - `payable:{tontine}` (passif)    : fonds libérés, en attente de versement au bénéficiaire.
use crate::{
    error::{AppError, AppResult},
    modules::tontines,
    auth::AuthUser,
    state::AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub enum Account {
    Psp,
    Escrow(Uuid),
    Payable(Uuid),
}

#[derive(Clone, Copy)]
pub enum TxType {
    Contribution,
    Release,
    Payout,
    PayoutReversal,
    Refund,
}

impl TxType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Contribution => "contribution",
            Self::Release => "release",
            Self::Payout => "payout",
            Self::PayoutReversal => "payout_reversal",
            Self::Refund => "refund",
        }
    }
}

pub struct Posting<'a> {
    /// Identifiant métier unique : une même opération ne s'enregistre qu'une fois.
    pub reference: &'a str,
    pub tx_type: TxType,
    pub tontine: Uuid,
    pub description: &'a str,
    pub debit: Account,
    pub credit: Account,
    pub amount: i64,
    pub reverses: Option<Uuid>,
}

async fn account_id(conn: &mut PgConnection, account: Account) -> AppResult<Uuid> {
    let (code, name, kind, tontine) = match account {
        Account::Psp => ("psp:clearing".to_owned(), "Compte prestataire (simulé)", "asset", None),
        Account::Escrow(t) => (format!("escrow:{t}"), "Séquestre virtuel du groupe", "liability", Some(t)),
        Account::Payable(t) => (format!("payable:{t}"), "Versements à effectuer", "liability", Some(t)),
    };
    sqlx::query(
        "INSERT INTO ledger_accounts (id, code, name, kind, tontine_id) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (code) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(&code)
    .bind(name)
    .bind(kind)
    .bind(tontine)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_scalar("SELECT id FROM ledger_accounts WHERE code = $1").bind(code).fetch_one(conn).await?)
}

/// Enregistre une écriture équilibrée dans la transaction SQL de l'appelant.
pub async fn post(conn: &mut PgConnection, p: Posting<'_>) -> AppResult<Uuid> {
    if p.amount <= 0 {
        return Err(AppError::internal("écriture de montant non positif"));
    }
    let debit = account_id(conn, p.debit).await?;
    let credit = account_id(conn, p.credit).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO journal_transactions (id, reference, tx_type, tontine_id, description, reverses_id)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(id)
    .bind(p.reference)
    .bind(p.tx_type.as_str())
    .bind(p.tontine)
    .bind(p.description)
    .bind(p.reverses)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO ledger_entries (transaction_id, account_id, direction, amount)
         VALUES ($1,$2,'debit',$4), ($1,$3,'credit',$4)",
    )
    .bind(id)
    .bind(debit)
    .bind(credit)
    .bind(p.amount)
    .execute(conn)
    .await?;
    Ok(id)
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Movement {
    pub id: Uuid,
    pub reference: String,
    pub tx_type: String,
    pub description: String,
    pub amount: i64,
    pub reverses_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct MovementPage {
    pub items: Vec<Movement>,
    pub has_more: bool,
}

#[derive(Deserialize, IntoParams)]
pub struct Page {
    pub page: Option<i64>,
}

async fn fetch_movements(db: &PgPool, tontine: Uuid, limit: i64, offset: i64) -> AppResult<Vec<Movement>> {
    Ok(sqlx::query_as::<_, Movement>(
        "SELECT j.id, j.reference, j.tx_type, j.description,
                (SELECT sum(amount)::bigint FROM ledger_entries e WHERE e.transaction_id = j.id AND e.direction = 'debit') AS amount,
                j.reverses_id, j.created_at
         FROM journal_transactions j WHERE j.tontine_id = $1 ORDER BY j.seq DESC LIMIT $2 OFFSET $3",
    )
    .bind(tontine)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await?)
}

#[utoipa::path(get, path = "/tontines/{id}/movements", tag = "accounting", params(("id" = Uuid, Path), Page),
    responses((status = 200, body = MovementPage)))]
async fn movements(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<Page>,
) -> AppResult<Json<MovementPage>> {
    tontines::require_member(&state.db, id, user.id).await?;
    let offset = (q.page.unwrap_or(1).clamp(1, 10_000) - 1) * 30;
    let mut items = fetch_movements(&state.db, id, 31, offset).await?;
    let has_more = items.len() > 30;
    items.truncate(30);
    Ok(Json(MovementPage { items, has_more }))
}

/// Neutralise les formules de tableur et échappe le champ.
fn csv_field(value: &str) -> String {
    let guarded =
        if value.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{value}") } else { value.to_owned() };
    format!("\"{}\"", guarded.replace('"', "\"\""))
}

#[utoipa::path(get, path = "/tontines/{id}/export.csv", tag = "accounting", params(("id" = Uuid, Path)),
    responses((status = 200, content_type = "text/csv")))]
async fn export(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<impl IntoResponse> {
    tontines::require_member(&state.db, id, user.id).await?;
    let mut csv = String::from("date;reference;type;description;montant_xof\r\n");
    for m in fetch_movements(&state.db, id, 10_000, 0).await? {
        csv.push_str(&format!(
            "{};{};{};{};{}\r\n",
            m.created_at.to_rfc3339(),
            csv_field(&m.reference),
            m.tx_type,
            csv_field(&m.description),
            m.amount
        ));
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"mouvements.csv\""),
        ],
        csv,
    ))
}

#[derive(Serialize, ToSchema)]
pub struct Check {
    pub name: String,
    /// Nombre d'anomalies détectées (0 = conforme).
    pub anomalies: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Reconciliation {
    pub ok: bool,
    pub checks: Vec<Check>,
    pub psp_balance: i64,
}

/// Rapprochement : recoupe le grand livre avec les paiements, versements et cotisations.
pub async fn reconcile(db: &PgPool) -> AppResult<Reconciliation> {
    let mut tx = db.begin().await?;
    // Instantané cohérent pour l'ensemble des contrôles.
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY").execute(&mut *tx).await?;
    let queries: [(&str, &'static str); 6] = [
        ("Écritures non équilibrées",
         "SELECT count(*) FROM (SELECT transaction_id FROM ledger_entries GROUP BY transaction_id
          HAVING sum(CASE direction WHEN 'debit' THEN amount ELSE -amount END) <> 0) x"),
        ("Paiements encaissés sans écriture conforme",
         "SELECT count(*) FROM payments p WHERE p.status IN ('succeeded','refunded','review') AND NOT EXISTS (
            SELECT 1 FROM journal_transactions j JOIN ledger_entries e ON e.transaction_id = j.id
            WHERE j.reference = 'payment:' || p.id AND e.direction = 'debit' AND e.amount = coalesce(p.received_amount, p.amount))"),
        ("Cotisations payées sans paiement réussi",
         "SELECT count(*) FROM contributions c WHERE c.status = 'paid' AND NOT EXISTS (
            SELECT 1 FROM payments p WHERE p.contribution_id = c.id AND p.status = 'succeeded')"),
        ("Versements confirmés sans écriture",
         "SELECT count(*) FROM payouts p WHERE p.status = 'succeeded' AND NOT EXISTS (
            SELECT 1 FROM journal_transactions j WHERE j.reference = 'payout:' || p.id)"),
        ("Comptes de groupe à solde négatif",
         "SELECT count(*) FROM (SELECT a.id FROM ledger_accounts a JOIN ledger_entries e ON e.account_id = a.id
          WHERE a.kind = 'liability' GROUP BY a.id
          HAVING sum(CASE e.direction WHEN 'credit' THEN e.amount ELSE -e.amount END) < 0) x"),
        ("Écart actif / passif",
         "SELECT (CASE WHEN coalesce(sum(CASE e.direction WHEN 'debit' THEN e.amount ELSE -e.amount END)
            FILTER (WHERE a.kind = 'asset'), 0) = coalesce(sum(CASE e.direction WHEN 'credit' THEN e.amount ELSE -e.amount END)
            FILTER (WHERE a.kind = 'liability'), 0) THEN 0 ELSE 1 END)::bigint
          FROM ledger_entries e JOIN ledger_accounts a ON a.id = e.account_id"),
    ];
    let mut checks = Vec::new();
    for (name, sql) in queries {
        let anomalies: i64 = sqlx::query_scalar(sql).fetch_one(&mut *tx).await?;
        checks.push(Check { name: name.into(), anomalies });
    }
    let psp_balance: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(CASE e.direction WHEN 'debit' THEN e.amount ELSE -e.amount END), 0)::bigint
         FROM ledger_entries e JOIN ledger_accounts a ON a.id = e.account_id WHERE a.code = 'psp:clearing'",
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Reconciliation { ok: checks.iter().all(|c| c.anomalies == 0), checks, psp_balance })
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(movements)).routes(routes!(export))
}

#[cfg(test)]
mod tests {
    use super::csv_field;

    #[test]
    fn csv_injection_is_neutralised() {
        assert_eq!(csv_field("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(csv_field("Cotisation"), "\"Cotisation\"");
    }
}
