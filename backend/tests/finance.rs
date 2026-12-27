mod common;
use common::{app, TestApp, User};
use etontine_api::modules::{beneficiaries, notifications, payments};
use serde_json::{json, Value};
use uuid::Uuid;

async fn trio(t: &TestApp) -> (User, User, User) {
    (t.user("Awa").await, t.user("Binta").await, t.user("Cheikh").await)
}

async fn cycles(t: &TestApp, u: &User, id: &str) -> Vec<Value> {
    t.get(u, &format!("/tontines/{id}/cycles")).await.1.as_array().unwrap().clone()
}

fn reference(payment: &Value) -> String {
    payment["checkout_url"].as_str().unwrap().rsplit('/').next().unwrap().to_owned()
}

#[tokio::test]
async fn full_rotation_with_verifiable_draw_until_closure() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({"allocation_method": "draw"})).await;

    // Engagement publié avant le démarrage, graine encore secrète.
    let (_, before) = t.get(&a, &format!("/tontines/{id}")).await;
    let commitment = before["tontine"]["draw_commitment"].as_str().unwrap().to_owned();
    assert!(before["tontine"]["draw_seed"].is_null());
    t.start(&a, &id).await;

    let (_, order) = t.get(&b, &format!("/tontines/{id}/order")).await;
    let seed = order["seed"].as_str().unwrap();
    assert_eq!(beneficiaries::commitment(seed), commitment);
    let published: Vec<Uuid> =
        order["entries"].as_array().unwrap().iter().map(|e| e["membership_id"].as_str().unwrap().parse().unwrap()).collect();
    assert_eq!(published, beneficiaries::draw_order(seed, &published), "ordre recalculable");

    for (index, cycle) in cycles(&t, &a, &id).await.iter().enumerate() {
        let cycle_id = cycle["id"].as_str().unwrap();
        let release = format!("/cycles/{cycle_id}/release");
        assert_eq!(t.post(&a, &release, json!({})).await.0, 409, "cycle incomplet");
        for u in [&a, &b, &c] {
            let contribution = t.payable(u, &id).await.unwrap();
            t.pay(u, &contribution).await;
        }
        let (_, funds) = t.get(&a, &format!("/tontines/{id}/funds")).await;
        assert_eq!((funds["available"].as_i64(), funds["blocked"].as_i64()), (Some(30_000), Some(0)));
        let (s, released) = t.post(&a, &release, json!({})).await;
        assert_eq!((s, released["amount"].as_i64()), (201, Some(30_000)), "{released}");
        assert_eq!(t.post(&a, &release, json!({})).await.0, 409, "double libération");
        let path = released["simulation_url"].as_str().unwrap().strip_prefix("http://test.local").unwrap().to_owned();
        assert_eq!(t.call("POST", &path, None, None).await.0, 200);
        assert_eq!(t.call("POST", &path, None, None).await.0, 200, "rejeu sans effet");
        assert_eq!(cycles(&t, &a, &id).await[index]["status"], "paid");
        t.assert_books_balanced().await;
    }
    let (_, detail) = t.get(&a, &format!("/tontines/{id}")).await;
    assert_eq!(detail["tontine"]["status"], "closed");
    let (_, wallet) = t.get(&b, "/me/wallet").await;
    assert_eq!((wallet["contributed"].as_i64(), wallet["received"].as_i64()), (Some(30_000), Some(30_000)));
    assert_eq!(wallet["groups"][0]["held"].as_i64(), Some(0));
    assert_eq!(t.scalar("SELECT count(*) FROM journal_transactions WHERE tx_type = 'payout'").await, 3);
}

#[tokio::test]
async fn payments_are_idempotent_and_only_signed_webhooks_count() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    let contribution = t.payable(&b, &id).await.unwrap();

    let (s, p) = t.initiate(&b, &contribution, "cle-unique-0001").await;
    assert_eq!((s, p["amount"].as_i64(), p["status"].as_str()), (201, Some(10_000), Some("pending")));
    let (s, replay) = t.initiate(&b, &contribution, "cle-unique-0001").await;
    assert_eq!((s, &replay["id"]), (200, &p["id"]));
    let (s, other_key) = t.initiate(&b, &contribution, "cle-unique-0002").await;
    assert_eq!((s, &other_key["id"]), (200, &p["id"]), "un seul paiement en cours");
    let second = sqlx::query_scalar::<_, Uuid>(
        "SELECT c.id FROM contributions c JOIN memberships m ON m.id = c.membership_id WHERE m.user_id = $1 AND c.id <> $2 LIMIT 1",
    )
    .bind(b.id)
    .bind(contribution.parse::<Uuid>().unwrap())
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!(t.initiate(&b, &second.to_string(), "cle-unique-0001").await.0, 422, "clé réutilisée ailleurs");
    assert_eq!(t.initiate(&b, &second.to_string(), "cle-unique-0003").await.0, 409, "plus ancienne d'abord");
    assert_eq!(t.initiate(&b, &contribution, "court").await.0, 422);

    let (header, body) = t.signed_event("EV_1", &reference(&p), 10_000);
    assert_eq!(t.webhook("t=1,v1=00", &body).await.0, 401);
    assert_eq!(t.webhook(&header, &body.replace("10000", "1")).await.0, 401, "corps altéré");
    let stale = payments::signature_header(common::SECRET, chrono::Utc::now().timestamp() - 3600, body.as_bytes());
    assert_eq!(t.webhook(&stale, &body).await.0, 401, "horodatage périmé");
    assert_eq!(t.scalar("SELECT count(*) FROM ledger_entries").await, 0);
    assert_eq!(t.get(&b, &format!("/payments/{}/receipt", p["id"].as_str().unwrap())).await.0, 404);

    // Huit livraisons simultanées du même événement : une seule écriture.
    let mut set = tokio::task::JoinSet::new();
    for i in 0..8 {
        let router = t.router.clone();
        // La moitié avec le même identifiant, la moitié avec des identifiants différents.
        let (h, b) = t.signed_event(&format!("EV_{}", i % 2 * i), &reference(&p), 10_000);
        set.spawn(async move {
            let request = axum::http::Request::post("/api/v1/webhooks/wave")
                .header("content-type", "application/json")
                .header("wave-signature", h)
                .body(axum::body::Body::from(b))
                .unwrap();
            tower::ServiceExt::oneshot(router, request).await.unwrap().status().as_u16()
        });
    }
    assert!(set.join_all().await.iter().all(|s| *s == 200));
    assert_eq!(t.scalar("SELECT count(*) FROM journal_transactions").await, 1);
    assert_eq!(t.scalar("SELECT sum(amount)::bigint FROM ledger_entries WHERE direction = 'debit'").await, 10_000);
    let (s, receipt) = t.get(&b, &format!("/payments/{}/receipt", p["id"].as_str().unwrap())).await;
    assert_eq!((s, receipt["amount"].as_i64()), (200, Some(10_000)));
    t.assert_books_balanced().await;
}

#[tokio::test]
async fn concurrent_initiations_create_one_payment() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    let contribution = t.payable(&b, &id).await.unwrap();
    let mut set = tokio::task::JoinSet::new();
    for i in 0..6 {
        let router = t.router.clone();
        let request = axum::http::Request::post(format!("/api/v1/contributions/{contribution}/pay"))
            .header("authorization", format!("Bearer {}", b.access))
            .header("idempotency-key", format!("concurrent-{i:04}"))
            .body(axum::body::Body::empty())
            .unwrap();
        set.spawn(async move { tower::ServiceExt::oneshot(router, request).await.unwrap().status().as_u16() });
    }
    let statuses = set.join_all().await;
    assert_eq!(statuses.iter().filter(|s| **s == 201).count(), 1, "{statuses:?}");
    assert_eq!(statuses.iter().filter(|s| **s == 200).count(), 5, "{statuses:?}");
    assert_eq!(t.scalar("SELECT count(*) FROM payments").await, 1);
}

#[tokio::test]
async fn failures_move_nothing_and_mismatched_money_is_held_for_refund() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    let contribution = t.payable(&b, &id).await.unwrap();

    let (_, p) = t.initiate(&b, &contribution, "echec-000001").await;
    let fail = format!("/sandbox/wave/checkout/{}/fail", reference(&p));
    assert_eq!(t.call("POST", &fail, None, None).await.0, 200);
    let (_, state) = t.get(&b, &format!("/payments/{}", p["id"].as_str().unwrap())).await;
    assert_eq!(state["status"], "failed");

    let (s, p2) = t.initiate(&b, &contribution, "echec-000002").await;
    assert_eq!(s, 201);
    let (h, body) = t.signed_event("EV_bad", &reference(&p2), 100);
    // L'argent reçu est comptabilisé mais la cotisation reste due, à rembourser.
    assert_eq!(t.webhook(&h, &body).await.1["outcome"], "needs_refund");
    let (h, body) = t.signed_event("EV_unknown", "cos-sandbox-inconnu", 100);
    assert_eq!(t.webhook(&h, &body).await.1["outcome"], "unknown_reference");
    assert_eq!(t.scalar("SELECT sum(amount)::bigint FROM ledger_entries WHERE direction = 'debit'").await, 100);
    assert_eq!(t.payable(&b, &id).await, Some(contribution));
    let admin = t.user("Admin").await;
    t.set_role(&admin, "admin").await;
    let p2_id = p2["id"].as_str().unwrap();
    assert_eq!(t.post(&admin, &format!("/admin/payments/{p2_id}/refund"), json!({})).await.0, 204);
    t.assert_books_balanced().await;
}

#[tokio::test]
async fn late_penalty_reminders_and_reputation() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({"penalty_type": "percent", "penalty_value": 500})).await;
    t.start(&a, &id).await;
    sqlx::query("UPDATE cycles SET due_date = due_date - 10 WHERE number = 1").execute(&t.db).await.unwrap();

    let today = chrono::Utc::now().date_naive();
    assert_eq!(notifications::run_daily_jobs(&t.db, today).await.unwrap(), 3);
    assert_eq!(notifications::run_daily_jobs(&t.db, today).await.unwrap(), 0, "aucun doublon");
    assert_eq!(t.scalar("SELECT sum(penalty_due)::bigint FROM contributions").await, 1_500);
    let (_, rep) = t.get(&b, "/me/reputation").await;
    assert_eq!((rep["overdue"].as_i64(), rep["score"].as_i64()), (Some(1), Some(80)));

    let contribution = t.payable(&b, &id).await.unwrap();
    let (_, p) = t.initiate(&b, &contribution, "retard-000001").await;
    assert_eq!((p["amount"].as_i64(), p["penalty_amount"].as_i64()), (Some(10_500), Some(500)));
    let confirm = format!("/sandbox/wave/checkout/{}/confirm", reference(&p));
    assert_eq!(t.call("POST", &confirm, None, None).await.0, 200);
    let (_, rep) = t.get(&b, "/me/reputation").await;
    assert_eq!((rep["late"].as_i64(), rep["overdue"].as_i64()), (Some(1), Some(0)));
    t.assert_books_balanced().await;
}

#[tokio::test]
async fn reminders_follow_the_calendar() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    sqlx::query("UPDATE cycles SET due_date = due_date + 10 WHERE number = 1").execute(&t.db).await.unwrap();
    let due: chrono::NaiveDate = sqlx::query_scalar("SELECT due_date FROM cycles WHERE number = 1").fetch_one(&t.db).await.unwrap();
    for (before, expected) in [(5, 0), (3, 3), (2, 0), (1, 3), (0, 3)] {
        let sent = notifications::run_daily_jobs(&t.db, due - chrono::Days::new(before)).await.unwrap();
        assert_eq!(sent, expected, "J-{before}");
    }
}

#[tokio::test]
async fn refund_is_a_compensating_entry_and_late_money_is_never_lost() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let admin = t.user("Admin").await;
    t.set_role(&admin, "admin").await;
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    let contribution = t.payable(&b, &id).await.unwrap();
    let payment = t.pay(&b, &contribution).await;
    let refund = format!("/admin/payments/{payment}/refund");
    assert_eq!(t.post(&a, &refund, json!({})).await.0, 403);
    assert_eq!(t.post(&admin, &refund, json!({})).await.0, 204);
    assert_eq!(t.post(&admin, &refund, json!({})).await.0, 409);
    assert_eq!(t.payable(&b, &id).await, Some(contribution.clone()));
    assert_eq!(t.scalar("SELECT count(*) FROM journal_transactions WHERE reverses_id IS NOT NULL").await, 1);
    t.assert_books_balanced().await;

    // Un succès tardif sur un ancien paiement, alors que la cotisation est déjà réglée : à rembourser.
    let (_, old) = t.initiate(&b, &contribution, "tardif-000001").await;
    sqlx::query("UPDATE payments SET expires_at = now() - interval '1 minute' WHERE status = 'pending'")
        .execute(&t.db)
        .await
        .unwrap();
    t.pay(&b, &contribution).await;
    let (h, body) = t.signed_event("EV_late", &reference(&old), 10_000);
    assert_eq!(t.webhook(&h, &body).await.1["outcome"], "needs_refund");
    t.assert_books_balanced().await;
    let cancel = format!("/tontines/{id}/cancel");
    let (s, e) = t.post(&a, &cancel, json!({})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("funds_held")));
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM payments WHERE status IN ('succeeded','review')")
        .fetch_all(&t.db)
        .await
        .unwrap();
    for p in ids {
        assert_eq!(t.post(&admin, &format!("/admin/payments/{p}/refund"), json!({})).await.0, 204);
    }
    assert_eq!(t.post(&a, &cancel, json!({})).await.0, 204);
    t.assert_books_balanced().await;
}

#[tokio::test]
async fn the_ledger_refuses_mutation_and_imbalance() {
    let t = app().await;
    let (a, b, c) = trio(&t).await;
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    let contribution = t.payable(&b, &id).await.unwrap();
    t.pay(&b, &contribution).await;
    for sql in [
        "UPDATE ledger_entries SET amount = 1",
        "DELETE FROM ledger_entries",
        "TRUNCATE ledger_entries",
        "UPDATE journal_transactions SET description = 'x'",
        "DELETE FROM audit_log",
        "INSERT INTO ledger_entries (transaction_id, account_id, direction, amount)
         SELECT transaction_id, account_id, direction, amount FROM ledger_entries",
    ] {
        assert!(sqlx::query(sql).execute(&t.db).await.is_err(), "{sql}");
    }
    // Écriture à une seule jambe : rejetée au COMMIT.
    let mut tx = t.db.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO journal_transactions (id, reference, tx_type, tontine_id, description)
         VALUES (gen_random_uuid(), 'bancale', 'refund', $1, 'x')",
    )
    .bind(id.parse::<Uuid>().unwrap())
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ledger_entries (transaction_id, account_id, direction, amount)
         SELECT j.id, a.id, 'debit', 5 FROM journal_transactions j, ledger_accounts a WHERE j.reference = 'bancale' LIMIT 1",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    assert!(tx.commit().await.is_err());
    t.assert_books_balanced().await;
}
