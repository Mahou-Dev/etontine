//! Tontines : création, règles, cycle de vie, exploration, ordre des bénéficiaires.
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult, Body},
    modules::{audit, beneficiaries, notifications, notifications::Notice},
    security::{format_xof, random_token},
    state::AppState,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow, Clone)]
pub struct Tontine {
    pub id: Uuid,
    pub organizer_id: Uuid,
    pub organizer_name: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub visibility: String,
    pub contribution_amount: i64,
    pub frequency: String,
    pub max_members: i32,
    pub member_count: i64,
    pub start_date: NaiveDate,
    pub rules: String,
    pub penalty_type: String,
    pub penalty_value: i64,
    pub grace_days: i32,
    pub allocation_method: String,
    pub status: String,
    pub rules_version: i32,
    /// Empreinte SHA-256 de la graine du tirage, publiée avant le démarrage.
    pub draw_commitment: Option<String>,
    /// Graine révélée au démarrage.
    pub draw_seed: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow, Clone)]
pub struct MyMembership {
    pub id: Uuid,
    pub role: String,
    pub status: String,
    pub accepted_rules_version: i32,
    pub payout_position: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct TontineDetail {
    pub tontine: Tontine,
    pub my_membership: Option<MyMembership>,
    pub pending_requests: i64,
}

#[derive(Serialize, ToSchema)]
pub struct TontinePage {
    pub items: Vec<Tontine>,
    pub has_more: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct TontineInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub category: String,
    pub visibility: String,
    pub contribution_amount: i64,
    pub frequency: String,
    pub max_members: i32,
    pub start_date: NaiveDate,
    #[serde(default)]
    pub rules: String,
    pub penalty_type: String,
    #[serde(default)]
    pub penalty_value: i64,
    pub grace_days: i32,
    pub allocation_method: String,
}

#[derive(Deserialize, IntoParams)]
pub struct ExploreQuery {
    pub search: Option<String>,
    pub category: Option<String>,
    pub frequency: Option<String>,
    pub max_amount: Option<i64>,
    pub page: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct RulesConsent {
    /// Version du règlement affichée à l'utilisateur au moment de son accord.
    pub rules_version: i32,
}

#[derive(Deserialize, ToSchema)]
pub struct ManualOrder {
    /// Identifiants d'adhésion, du premier au dernier bénéficiaire.
    pub membership_ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct OrderEntry {
    pub membership_id: Uuid,
    pub full_name: String,
    pub position: i32,
    #[sqlx(default)]
    pub draw_ticket: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct AllocationOrder {
    pub method: String,
    pub commitment: Option<String>,
    pub seed: Option<String>,
    pub entries: Vec<OrderEntry>,
}

const SELECT: &str = "SELECT t.id, t.organizer_id, u.full_name AS organizer_name, t.name, t.description, t.category,
    t.visibility, t.contribution_amount, t.frequency, t.max_members,
    (SELECT count(*) FROM memberships m WHERE m.tontine_id = t.id AND m.status = 'active') AS member_count,
    t.start_date, t.rules, t.penalty_type, t.penalty_value, t.grace_days, t.allocation_method, t.status,
    t.rules_version, t.draw_commitment, t.draw_seed, t.created_at
    FROM tontines t JOIN users u ON u.id = t.organizer_id";

fn select(suffix: &str) -> sqlx::AssertSqlSafe<String> {
    // `suffix` est toujours une constante du code ; les valeurs passent par des paramètres.
    sqlx::AssertSqlSafe(format!("{SELECT} {suffix}"))
}

pub async fn load(db: &PgPool, id: Uuid) -> AppResult<Tontine> {
    sqlx::query_as::<_, Tontine>(select("WHERE t.id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(AppError::not_found)
}

pub async fn membership(db: &PgPool, tontine: Uuid, user: Uuid) -> AppResult<Option<MyMembership>> {
    Ok(sqlx::query_as::<_, MyMembership>(
        "SELECT id, role, status, accepted_rules_version, payout_position FROM memberships
         WHERE tontine_id = $1 AND user_id = $2",
    )
    .bind(tontine)
    .bind(user)
    .fetch_optional(db)
    .await?)
}

/// Accès réservé aux membres actifs. 404 pour ne pas révéler l'existence d'un groupe.
pub async fn require_member(db: &PgPool, tontine: Uuid, user: Uuid) -> AppResult<MyMembership> {
    membership(db, tontine, user).await?.filter(|m| m.status == "active").ok_or_else(AppError::not_found)
}

pub async fn require_organizer(db: &PgPool, tontine: Uuid, user: Uuid) -> AppResult<MyMembership> {
    let m = require_member(db, tontine, user).await?;
    if m.role == "organizer" { Ok(m) } else { Err(AppError::forbidden()) }
}

/// Verrouille la ligne de la tontine : toutes les transitions d'état passent par ici.
pub async fn lock(conn: &mut PgConnection, id: Uuid) -> AppResult<(String, i32)> {
    sqlx::query_as("SELECT status, max_members FROM tontines WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(AppError::not_found)
}

pub fn due_date(start: NaiveDate, frequency: &str, index: u32) -> Option<NaiveDate> {
    match frequency {
        "weekly" => start.checked_add_days(Days::new(u64::from(index) * 7)),
        "biweekly" => start.checked_add_days(Days::new(u64::from(index) * 14)),
        "monthly" => start.checked_add_months(Months::new(index)),
        _ => None,
    }
}

async fn validate(db: &PgPool, input: &TontineInput) -> AppResult<()> {
    let err = |m: &str| Err(AppError::invalid(m));
    let name = input.name.trim().chars().count();
    if !(3..=80).contains(&name) {
        return err("Le nom doit contenir 3 à 80 caractères.");
    }
    if input.description.chars().count() > 1000 || input.rules.chars().count() > 4000 {
        return err("Description ou règlement trop long.");
    }
    if !["famille", "association", "professionnel", "communaute"].contains(&input.category.as_str()) {
        return err("Catégorie inconnue.");
    }
    if !["private", "public"].contains(&input.visibility.as_str()) {
        return err("Visibilité inconnue.");
    }
    if !["weekly", "biweekly", "monthly"].contains(&input.frequency.as_str()) {
        return err("Fréquence inconnue.");
    }
    if !["draw", "manual", "seniority"].contains(&input.allocation_method.as_str()) {
        return err("Méthode d'attribution inconnue.");
    }
    if !(2..=50).contains(&input.max_members) {
        return err("Une tontine compte entre 2 et 50 membres.");
    }
    if !(0..=30).contains(&input.grace_days) {
        return err("Le délai de grâce va de 0 à 30 jours.");
    }
    let max: i64 = sqlx::query_scalar("SELECT value FROM platform_settings WHERE key = 'max_contribution_amount'")
        .fetch_one(db)
        .await?;
    if input.contribution_amount < 500 || input.contribution_amount > max {
        return Err(AppError::invalid(format!("La cotisation va de 500 à {}.", format_xof(max))));
    }
    let penalty_ok = match input.penalty_type.as_str() {
        "none" => input.penalty_value == 0,
        "fixed" => (1..=input.contribution_amount).contains(&input.penalty_value),
        "percent" => (1..=5000).contains(&input.penalty_value),
        _ => false,
    };
    if !penalty_ok {
        return err("Pénalité invalide (montant ≤ cotisation, ou pourcentage ≤ 50 %).");
    }
    let today = Utc::now().date_naive();
    if input.start_date < today || input.start_date > today + Days::new(366) {
        return err("La date de démarrage doit être dans les 12 prochains mois.");
    }
    Ok(())
}

async fn ensure_seed(conn: &mut PgConnection, tontine: Uuid) -> AppResult<()> {
    let seed = random_token();
    let inserted: Option<String> = sqlx::query_scalar(
        "INSERT INTO draw_secrets (tontine_id, seed) VALUES ($1,$2) ON CONFLICT DO NOTHING RETURNING seed",
    )
    .bind(tontine)
    .bind(&seed)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(seed) = inserted {
        sqlx::query("UPDATE tontines SET draw_commitment = $2 WHERE id = $1")
            .bind(tontine)
            .bind(beneficiaries::commitment(&seed))
            .execute(conn)
            .await?;
    }
    Ok(())
}

#[utoipa::path(post, path = "/tontines", tag = "tontines", request_body = TontineInput,
    responses((status = 201, body = Tontine)))]
async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Body(input): Body<TontineInput>,
) -> AppResult<(StatusCode, Json<Tontine>)> {
    validate(&state.db, &input).await?;
    let id = Uuid::new_v4();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO tontines (id, organizer_id, name, description, category, visibility, contribution_amount,
            frequency, max_members, start_date, rules, penalty_type, penalty_value, grace_days, allocation_method)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
    )
    .bind(id)
    .bind(user.id)
    .bind(input.name.trim())
    .bind(input.description.trim())
    .bind(&input.category)
    .bind(&input.visibility)
    .bind(input.contribution_amount)
    .bind(&input.frequency)
    .bind(input.max_members)
    .bind(input.start_date)
    .bind(input.rules.trim())
    .bind(&input.penalty_type)
    .bind(input.penalty_value)
    .bind(input.grace_days)
    .bind(&input.allocation_method)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO memberships (id, tontine_id, user_id, role, status, accepted_rules_version, joined_at)
         VALUES ($1,$2,$3,'organizer','active',1, now())",
    )
    .bind(Uuid::new_v4())
    .bind(id)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.id), "tontine.create", "tontine", id, json!({"name": input.name})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(load(&state.db, id).await?)))
}

#[utoipa::path(get, path = "/tontines", tag = "tontines", responses((status = 200, body = Vec<Tontine>)))]
async fn mine(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Tontine>>> {
    let rows = sqlx::query_as::<_, Tontine>(select(
        "WHERE EXISTS (SELECT 1 FROM memberships x WHERE x.tontine_id = t.id AND x.user_id = $1
                       AND x.status IN ('active','pending'))
         ORDER BY t.created_at DESC LIMIT 100",
    ))
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[utoipa::path(get, path = "/explore", tag = "tontines", params(ExploreQuery), responses((status = 200, body = TontinePage)))]
async fn explore(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(q): Query<ExploreQuery>,
) -> AppResult<Json<TontinePage>> {
    const PER_PAGE: i64 = 10;
    let offset = (q.page.unwrap_or(1).clamp(1, 1000) - 1) * PER_PAGE;
    // Les jokers saisis par l'utilisateur sont neutralisés.
    let search = q
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let mut items = sqlx::query_as::<_, Tontine>(select(
        "WHERE t.visibility = 'public' AND t.status = 'pending'
           AND ($1::text IS NULL OR t.name ILIKE $1 OR t.description ILIKE $1)
           AND ($2::text IS NULL OR t.category = $2)
           AND ($3::text IS NULL OR t.frequency = $3)
           AND ($4::bigint IS NULL OR t.contribution_amount <= $4)
           AND (SELECT count(*) FROM memberships m WHERE m.tontine_id = t.id AND m.status = 'active') < t.max_members
         ORDER BY t.created_at DESC, t.id LIMIT $5 OFFSET $6",
    ))
    .bind(search)
    .bind(q.category.filter(|s| !s.is_empty()))
    .bind(q.frequency.filter(|s| !s.is_empty()))
    .bind(q.max_amount)
    .bind(PER_PAGE + 1)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let has_more = items.len() as i64 > PER_PAGE;
    items.truncate(PER_PAGE as usize);
    Ok(Json(TontinePage { items, has_more }))
}

#[utoipa::path(get, path = "/tontines/{id}", tag = "tontines", params(("id" = Uuid, Path)),
    responses((status = 200, body = TontineDetail), (status = 404)))]
async fn detail(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TontineDetail>> {
    let tontine = load(&state.db, id).await?;
    let mine = membership(&state.db, id, user.id).await?;
    let public = tontine.visibility == "public" && tontine.status == "pending";
    let related = mine.as_ref().is_some_and(|m| m.status == "active" || m.status == "pending");
    if !public && !related && !user.is_admin() {
        return Err(AppError::not_found());
    }
    let is_organizer = mine.as_ref().is_some_and(|m| m.role == "organizer");
    let pending_requests = if is_organizer {
        sqlx::query_scalar("SELECT count(*) FROM memberships WHERE tontine_id = $1 AND status = 'pending'")
            .bind(id)
            .fetch_one(&state.db)
            .await?
    } else {
        0
    };
    Ok(Json(TontineDetail { tontine, my_membership: mine, pending_requests }))
}

#[utoipa::path(patch, path = "/tontines/{id}", tag = "tontines", params(("id" = Uuid, Path)), request_body = TontineInput,
    responses((status = 200, body = Tontine), (status = 409)))]
async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(input): Body<TontineInput>,
) -> AppResult<Json<Tontine>> {
    require_organizer(&state.db, id, user.id).await?;
    let current = load(&state.db, id).await?;
    let mut tx = state.db.begin().await?;
    let (status, _) = lock(&mut tx, id).await?;
    match status.as_str() {
        "draft" | "pending" => {}
        "active" | "suspended" => {
            // Après le démarrage, seules les informations de présentation évoluent.
            sqlx::query("UPDATE tontines SET description = $2 WHERE id = $1")
                .bind(id)
                .bind(input.description.trim())
                .execute(&mut *tx)
                .await?;
            audit::record(&mut tx, Some(user.id), "tontine.update", "tontine", id, json!({"field": "description"})).await?;
            tx.commit().await?;
            return Ok(Json(load(&state.db, id).await?));
        }
        _ => return Err(AppError::conflict("tontine_closed", "Cette tontine ne peut plus être modifiée.")),
    }
    validate(&state.db, &input).await?;
    if i64::from(input.max_members) < current.member_count {
        return Err(AppError::conflict("too_many_members", "Le nombre de places est inférieur au nombre de membres."));
    }
    let rules_changed = input.contribution_amount != current.contribution_amount
        || input.frequency != current.frequency
        || input.max_members != current.max_members
        || input.start_date != current.start_date
        || input.rules.trim() != current.rules
        || input.penalty_type != current.penalty_type
        || input.penalty_value != current.penalty_value
        || input.grace_days != current.grace_days
        || input.allocation_method != current.allocation_method;
    let version = current.rules_version + i32::from(rules_changed);
    sqlx::query(
        "UPDATE tontines SET name=$2, description=$3, category=$4, visibility=$5, contribution_amount=$6, frequency=$7,
            max_members=$8, start_date=$9, rules=$10, penalty_type=$11, penalty_value=$12, grace_days=$13,
            allocation_method=$14, rules_version=$15 WHERE id=$1",
    )
    .bind(id)
    .bind(input.name.trim())
    .bind(input.description.trim())
    .bind(&input.category)
    .bind(&input.visibility)
    .bind(input.contribution_amount)
    .bind(&input.frequency)
    .bind(input.max_members)
    .bind(input.start_date)
    .bind(input.rules.trim())
    .bind(&input.penalty_type)
    .bind(input.penalty_value)
    .bind(input.grace_days)
    .bind(&input.allocation_method)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    if rules_changed {
        sqlx::query("UPDATE memberships SET accepted_rules_version = $2 WHERE tontine_id = $1 AND user_id = $3")
            .bind(id)
            .bind(version)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
        if status == "pending" {
            if input.allocation_method == "draw" {
                ensure_seed(&mut tx, id).await?;
            }
            let body = format!("Le règlement de « {} » a changé. Relisez-le et confirmez.", input.name.trim());
            let dedupe = format!("rules:{id}:{version}");
            let notice =
                Notice { kind: "rules_changed", title: "Règles modifiées", body: &body, tontine: Some(id), dedupe: &dedupe };
            notifications::send_members(&mut tx, id, &notice).await?;
        }
    }
    audit::record(&mut tx, Some(user.id), "tontine.update", "tontine", id, json!({"rules_version": version})).await?;
    tx.commit().await?;
    Ok(Json(load(&state.db, id).await?))
}

#[utoipa::path(post, path = "/tontines/{id}/publish", tag = "tontines", params(("id" = Uuid, Path)),
    responses((status = 200, body = Tontine)))]
async fn publish(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Tontine>> {
    require_organizer(&state.db, id, user.id).await?;
    let method = load(&state.db, id).await?.allocation_method;
    let mut tx = state.db.begin().await?;
    if lock(&mut tx, id).await?.0 != "draft" {
        return Err(AppError::conflict("bad_status", "Seul un brouillon peut être ouvert aux adhésions."));
    }
    sqlx::query("UPDATE tontines SET status = 'pending' WHERE id = $1").bind(id).execute(&mut *tx).await?;
    if method == "draw" {
        ensure_seed(&mut tx, id).await?;
    }
    audit::record(&mut tx, Some(user.id), "tontine.publish", "tontine", id, json!({})).await?;
    tx.commit().await?;
    Ok(Json(load(&state.db, id).await?))
}

#[utoipa::path(put, path = "/tontines/{id}/order", tag = "beneficiaries", params(("id" = Uuid, Path)),
    request_body = ManualOrder, responses((status = 204)))]
async fn set_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<ManualOrder>,
) -> AppResult<StatusCode> {
    require_organizer(&state.db, id, user.id).await?;
    let t = load(&state.db, id).await?;
    let mut tx = state.db.begin().await?;
    let (status, _) = lock(&mut tx, id).await?;
    if status != "pending" || t.allocation_method != "manual" {
        return Err(AppError::conflict("bad_status", "L'ordre manuel se fixe avant le démarrage."));
    }
    let members: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM memberships WHERE tontine_id = $1 AND status = 'active'")
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
    if !beneficiaries::is_permutation(&req.membership_ids, &members) {
        return Err(AppError::invalid("L'ordre doit contenir chaque membre une seule fois."));
    }
    sqlx::query("UPDATE memberships SET payout_position = NULL WHERE tontine_id = $1").bind(id).execute(&mut *tx).await?;
    for (position, member) in (1i32..).zip(&req.membership_ids) {
        sqlx::query("UPDATE memberships SET payout_position = $2 WHERE id = $1")
            .bind(member)
            .bind(position)
            .execute(&mut *tx)
            .await?;
    }
    audit::record(&mut tx, Some(user.id), "beneficiaries.manual_order", "tontine", id, json!({"order": req.membership_ids}))
        .await?;
    // Publier ou changer l'ordre exige un nouvel accord de chaque membre.
    let version: i32 = sqlx::query_scalar("UPDATE tontines SET rules_version = rules_version + 1 WHERE id = $1 RETURNING rules_version")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("UPDATE memberships SET accepted_rules_version = $2 WHERE tontine_id = $1 AND user_id = $3")
        .bind(id)
        .bind(version)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    let body = format!("« {} » : l'ordre des bénéficiaires est publié. Consultez-le et confirmez.", t.name);
    let dedupe = format!("order:{id}:{}", Uuid::new_v4());
    let notice = Notice { kind: "beneficiary", title: "Ordre publié", body: &body, tontine: Some(id), dedupe: &dedupe };
    notifications::send_members(&mut tx, id, &notice).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/tontines/{id}/order", tag = "beneficiaries", params(("id" = Uuid, Path)),
    responses((status = 200, body = AllocationOrder)))]
async fn order(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<AllocationOrder>> {
    require_member(&state.db, id, user.id).await?;
    let t = load(&state.db, id).await?;
    let mut entries = sqlx::query_as::<_, OrderEntry>(
        "SELECT m.id AS membership_id, u.full_name, m.payout_position AS position
         FROM memberships m JOIN users u ON u.id = m.user_id
         WHERE m.tontine_id = $1 AND m.status = 'active' AND m.payout_position IS NOT NULL
         ORDER BY m.payout_position",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    if let Some(seed) = &t.draw_seed {
        for e in &mut entries {
            e.draw_ticket = Some(beneficiaries::draw_ticket(seed, e.membership_id));
        }
    }
    Ok(Json(AllocationOrder { method: t.allocation_method, commitment: t.draw_commitment, seed: t.draw_seed, entries }))
}

#[utoipa::path(post, path = "/tontines/{id}/start", tag = "tontines", params(("id" = Uuid, Path)),
    responses((status = 200, body = Tontine), (status = 409)))]
async fn start(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<Tontine>> {
    require_organizer(&state.db, id, user.id).await?;
    let t = load(&state.db, id).await?;
    let mut tx = state.db.begin().await?;
    if lock(&mut tx, id).await?.0 != "pending" {
        return Err(AppError::conflict("bad_status", "La tontine n'est pas en attente de démarrage."));
    }
    let members: Vec<(Uuid, i32, Option<i32>)> = sqlx::query_as(
        "SELECT id, accepted_rules_version, payout_position FROM memberships
         WHERE tontine_id = $1 AND status = 'active' ORDER BY joined_at, id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    if members.len() < 2 {
        return Err(AppError::conflict("not_enough_members", "Il faut au moins 2 membres pour démarrer."));
    }
    let inactive: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM memberships m JOIN users u ON u.id = m.user_id
                        WHERE m.tontine_id = $1 AND m.status = 'active' AND u.status <> 'active')",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if inactive {
        return Err(AppError::conflict("account_inactive", "Retirez les membres dont le compte n'est plus actif."));
    }
    // La version est relue sous verrou : une modification concurrente ne passe pas.
    let version: i32 = sqlx::query_scalar("SELECT rules_version FROM tontines WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if members.iter().any(|m| m.1 != version) {
        return Err(AppError::conflict("rules_not_accepted", "Tous les membres doivent accepter le règlement actuel."));
    }
    let ids: Vec<Uuid> = members.iter().map(|m| m.0).collect();
    let mut seed = None;
    let order = match t.allocation_method.as_str() {
        "draw" => {
            let s: String = sqlx::query_scalar("SELECT seed FROM draw_secrets WHERE tontine_id = $1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            let order = beneficiaries::draw_order(&s, &ids);
            seed = Some(s);
            order
        }
        "manual" => {
            let mut positioned: Vec<(i32, Uuid)> = members.iter().filter_map(|m| m.2.map(|p| (p, m.0))).collect();
            if positioned.len() != members.len() {
                return Err(AppError::conflict("order_missing", "Publiez l'ordre complet des bénéficiaires avant de démarrer."));
            }
            positioned.sort();
            positioned.into_iter().map(|p| p.1).collect()
        }
        _ => ids.clone(),
    };
    sqlx::query("UPDATE memberships SET payout_position = NULL WHERE tontine_id = $1").bind(id).execute(&mut *tx).await?;
    let today = Utc::now().date_naive();
    let first_due = t.start_date.max(today);
    for (index, member) in (0u32..).zip(&order) {
        let number = index as i32 + 1;
        sqlx::query("UPDATE memberships SET payout_position = $2 WHERE id = $1")
            .bind(member)
            .bind(number)
            .execute(&mut *tx)
            .await?;
        let cycle = Uuid::new_v4();
        let due = due_date(first_due, &t.frequency, index).ok_or_else(|| AppError::internal("échéance"))?;
        sqlx::query("INSERT INTO cycles (id, tontine_id, number, due_date, beneficiary_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(cycle)
            .bind(id)
            .bind(number)
            .bind(due)
            .bind(member)
            .execute(&mut *tx)
            .await?;
        // Chaque membre cotise à chaque cycle, y compris le bénéficiaire.
        for payer in &ids {
            sqlx::query(
                "INSERT INTO contributions (id, cycle_id, tontine_id, membership_id, amount_due) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(cycle)
            .bind(id)
            .bind(payer)
            .bind(t.contribution_amount)
            .execute(&mut *tx)
            .await?;
        }
    }
    sqlx::query("UPDATE memberships SET status = 'rejected' WHERE tontine_id = $1 AND status = 'pending'")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE tontines SET status = 'active', started_at = now(), draw_seed = $2 WHERE id = $1")
        .bind(id)
        .bind(seed)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "tontine.start", "tontine", id, json!({"order": order})).await?;
    let body = format!("« {} » démarre. Consultez le calendrier et votre tour.", t.name);
    let dedupe = format!("start:{id}");
    let notice = Notice { kind: "beneficiary", title: "Tontine démarrée", body: &body, tontine: Some(id), dedupe: &dedupe };
    notifications::send_members(&mut tx, id, &notice).await?;
    tx.commit().await?;
    Ok(Json(load(&state.db, id).await?))
}

#[utoipa::path(post, path = "/tontines/{id}/accept-rules", tag = "membership", params(("id" = Uuid, Path)),
    request_body = RulesConsent, responses((status = 204), (status = 409)))]
async fn accept_rules(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Body(req): Body<RulesConsent>,
) -> AppResult<StatusCode> {
    let m = require_member(&state.db, id, user.id).await?;
    let mut tx = state.db.begin().await?;
    lock(&mut tx, id).await?;
    let done = sqlx::query(
        "UPDATE memberships SET accepted_rules_version = $3
         WHERE id = $1 AND (SELECT rules_version FROM tontines WHERE id = $2) = $3",
    )
    .bind(m.id)
    .bind(id)
    .bind(req.rules_version)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() != 1 {
        return Err(AppError::conflict("rules_changed", "Le règlement vient de changer. Relisez la nouvelle version."));
    }
    audit::record(&mut tx, Some(user.id), "rules.accept", "tontine", id, json!({"version": req.rules_version})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Organisateur membre ou administrateur.
async fn require_manager(db: &PgPool, id: Uuid, user: &AuthUser) -> AppResult<()> {
    if user.is_admin() {
        load(db, id).await.map(|_| ())
    } else {
        require_organizer(db, id, user.id).await.map(|_| ())
    }
}

#[utoipa::path(post, path = "/tontines/{id}/suspend", tag = "tontines", params(("id" = Uuid, Path)), responses((status = 204)))]
async fn suspend(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    require_manager(&state.db, id, &user).await?;
    let mut tx = state.db.begin().await?;
    if lock(&mut tx, id).await?.0 != "active" {
        return Err(AppError::conflict("bad_status", "Seule une tontine active peut être suspendue."));
    }
    sqlx::query("UPDATE tontines SET status = 'suspended', suspended_by_admin = $2, suspended_at = now() WHERE id = $1")
        .bind(id)
        .bind(user.is_admin())
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "tontine.suspend", "tontine", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/tontines/{id}/resume", tag = "tontines", params(("id" = Uuid, Path)), responses((status = 204)))]
async fn resume(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    require_manager(&state.db, id, &user).await?;
    let mut tx = state.db.begin().await?;
    if lock(&mut tx, id).await?.0 != "suspended" {
        return Err(AppError::conflict("bad_status", "La tontine n'est pas suspendue."));
    }
    let by_admin: bool = sqlx::query_scalar("SELECT suspended_by_admin FROM tontines WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if by_admin && !user.is_admin() {
        return Err(AppError::forbidden_code("admin_suspension", "Suspension décidée par la plateforme."));
    }
    // Le temps de suspension ne compte pas comme un retard : les échéances sont décalées d'autant.
    sqlx::query(
        "UPDATE cycles cy SET due_date = cy.due_date + ((now() AT TIME ZONE 'UTC')::date - (t.suspended_at AT TIME ZONE 'UTC')::date)
         FROM tontines t WHERE t.id = cy.tontine_id AND t.id = $1 AND cy.status = 'collecting'
           AND cy.due_date + t.grace_days >= (t.suspended_at AT TIME ZONE 'UTC')::date",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE tontines SET status = 'active', suspended_by_admin = false, suspended_at = NULL WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.id), "tontine.resume", "tontine", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/tontines/{id}/cancel", tag = "tontines", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, description = "Des fonds sont encore détenus")))]
async fn cancel(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    require_manager(&state.db, id, &user).await?;
    let t = load(&state.db, id).await?;
    let mut tx = state.db.begin().await?;
    let (status, _) = lock(&mut tx, id).await?;
    if status == "closed" || status == "cancelled" {
        return Err(AppError::conflict("bad_status", "Cette tontine est déjà terminée."));
    }
    if !user.is_admin() {
        // Une fois qu'un membre a reçu la cagnotte, l'organisateur ne peut plus effacer la dette des autres.
        let (paid_out, by_admin): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM payouts WHERE tontine_id = $1 AND status <> 'failed'), suspended_by_admin
             FROM tontines WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if paid_out {
            return Err(AppError::conflict(
                "already_paid_out",
                "Des fonds ont déjà été versés : seule la plateforme peut annuler cette tontine.",
            ));
        }
        if by_admin {
            return Err(AppError::forbidden_code("admin_suspension", "Suspension décidée par la plateforme."));
        }
    }
    let engaged: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payments WHERE tontine_id = $1 AND status = 'pending' AND expires_at > now())
             OR EXISTS (SELECT 1 FROM payouts WHERE tontine_id = $1 AND status = 'pending')
             OR coalesce((SELECT sum(CASE e.direction WHEN 'credit' THEN e.amount ELSE -e.amount END)
                  FROM ledger_entries e JOIN ledger_accounts a ON a.id = e.account_id
                  WHERE a.tontine_id = $1), 0) <> 0",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if engaged {
        return Err(AppError::conflict(
            "funds_held",
            "Des fonds ou paiements sont en cours : ils doivent être reversés ou remboursés d'abord.",
        ));
    }
    sqlx::query("UPDATE tontines SET status = 'cancelled', closed_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
    // Trace des positions de chacun au moment de l'annulation.
    let positions: serde_json::Value = sqlx::query_scalar(
        "SELECT coalesce(jsonb_agg(jsonb_build_object(
            'user_id', m.user_id,
            'contributed', (SELECT coalesce(sum(amount),0) FROM payments p WHERE p.tontine_id = $1 AND p.user_id = m.user_id AND p.status = 'succeeded'),
            'received', (SELECT coalesce(sum(amount),0) FROM payouts o WHERE o.tontine_id = $1 AND o.beneficiary_user_id = m.user_id AND o.status = 'succeeded'))), '[]'::jsonb)
         FROM memberships m WHERE m.tontine_id = $1 AND m.status = 'active'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.id), "tontine.cancel", "tontine", id, json!({"positions": positions})).await?;
    let body = format!("« {} » a été annulée.", t.name);
    let dedupe = format!("cancel:{id}");
    let notice = Notice { kind: "rules_changed", title: "Tontine annulée", body: &body, tontine: Some(id), dedupe: &dedupe };
    notifications::send_members(&mut tx, id, &notice).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create, mine))
        .routes(routes!(explore))
        .routes(routes!(detail, update))
        .routes(routes!(publish))
        .routes(routes!(set_order, order))
        .routes(routes!(start))
        .routes(routes!(accept_rules))
        .routes(routes!(suspend))
        .routes(routes!(resume))
        .routes(routes!(cancel))
}
