//! Scénarios d'abus et de blocage des fonds (issus de la relecture indépendante).
mod common;
use common::{app, device, TestApp, User, PIN};
use serde_json::{json, Value};

async fn started(t: &TestApp) -> (User, User, User, String) {
    let (a, b, c) = (t.user("Awa").await, t.user("Binta").await, t.user("Cheikh").await);
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    (a, b, c, id)
}

async fn fill_cycle(t: &TestApp, payers: &[&User], id: &str) {
    for u in payers {
        let contribution = t.payable(u, id).await.unwrap();
        t.pay(u, &contribution).await;
    }
}

async fn cycle(t: &TestApp, u: &User, id: &str, n: usize) -> Value {
    t.get(u, &format!("/tontines/{id}/cycles")).await.1[n].clone()
}

fn sandbox_path(released: &Value) -> String {
    released["simulation_url"].as_str().unwrap().strip_prefix("http://test.local").unwrap().to_owned()
}

#[tokio::test]
async fn organizer_cannot_take_the_pot_then_cancel() {
    let t = app().await;
    let (a, b, c, id) = started(&t).await;
    fill_cycle(&t, &[&a, &b, &c], &id).await;
    let release = format!("/cycles/{}/release", cycle(&t, &a, &id, 0).await["id"].as_str().unwrap());
    let (_, released) = t.post(&a, &release, json!({})).await;
    assert_eq!(t.call("POST", &sandbox_path(&released), None, None).await.0, 200);
    let (s, e) = t.post(&a, &format!("/tontines/{id}/cancel"), json!({})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("already_paid_out")));
    let admin = t.user("Admin").await;
    t.set_role(&admin, "admin").await;
    assert_eq!(t.post(&admin, &format!("/tontines/{id}/cancel"), json!({})).await.0, 204);
    let (_, wallet) = t.get(&b, "/me/wallet").await;
    assert_eq!(wallet["contributed"], 10_000, "l'historique reste visible");
}

#[tokio::test]
async fn a_failed_payout_is_reversed_and_can_be_retried_by_the_beneficiary() {
    let t = app().await;
    let (a, b, c, id) = started(&t).await;
    fill_cycle(&t, &[&a, &b, &c], &id).await;
    let release = format!("/cycles/{}/release", cycle(&t, &a, &id, 0).await["id"].as_str().unwrap());
    assert_eq!(t.post(&b, &release, json!({})).await.0, 403, "ni organisateur ni bénéficiaire");
    let (_, released) = t.post(&a, &release, json!({})).await;
    let path = sandbox_path(&released);
    assert_eq!(t.call("POST", &format!("{path}/fail"), None, None).await.0, 200);
    assert_eq!(cycle(&t, &a, &id, 0).await["status"], "funded");
    t.assert_books_balanced().await;

    // Organisateur suspendu : la plateforme peut encore libérer.
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1").bind(a.id).execute(&t.db).await.unwrap();
    let admin = t.user("Admin").await;
    t.set_role(&admin, "admin").await;
    let (s, again) = t.post(&admin, &release, json!({})).await;
    assert_eq!(s, 201, "{again}");
    assert_eq!(t.call("POST", &sandbox_path(&again), None, None).await.0, 200);
    assert_eq!(cycle(&t, &b, &id, 0).await["status"], "paid");
    t.assert_books_balanced().await;
}

#[tokio::test]
async fn a_defaulting_member_does_not_freeze_the_pot() {
    let t = app().await;
    let (a, b, c, id) = started(&t).await;
    fill_cycle(&t, &[&a, &b], &id).await;
    let first = cycle(&t, &a, &id, 0).await;
    let release = format!("/cycles/{}/release", first["id"].as_str().unwrap());
    assert_eq!(t.post(&a, &release, json!({})).await.0, 409, "trop tôt");
    sqlx::query("UPDATE cycles SET due_date = due_date - 30 WHERE number = 1").execute(&t.db).await.unwrap();
    let (_, funds) = t.get(&a, &format!("/tontines/{id}/funds")).await;
    assert_eq!((funds["releasable_cycle"]["partial"].as_bool(), funds["available"].as_i64()), (Some(true), Some(20_000)));
    let (s, released) = t.post(&a, &release, json!({})).await;
    assert_eq!((s, released["amount"].as_i64()), (201, Some(20_000)), "{released}");
    assert_eq!(t.call("POST", &sandbox_path(&released), None, None).await.0, 200);

    // Le retardataire régularise : sa part, pénalité comprise, revient au bénéficiaire.
    fill_cycle(&t, &[&c], &id).await;
    let (_, rest) = t.post(&a, &release, json!({})).await;
    assert_eq!(rest["amount"], 10_500, "{rest}");
    assert_eq!(t.call("POST", &sandbox_path(&rest), None, None).await.0, 200);
    let (_, wallet) = t.get(&a, "/me/wallet").await;
    assert_eq!(wallet["received"], 30_500);
    t.assert_books_balanced().await;
}

#[tokio::test]
async fn deactivated_applicants_cannot_be_approved() {
    let t = app().await;
    let (a, b) = (t.user("Awa").await, t.user("Binta").await);
    let id = t.group(&a, &[], json!({})).await;
    let (_, inv) = t.post(&a, &format!("/tontines/{id}/invitations"), json!({})).await;
    let token = inv["token"].as_str().unwrap();
    assert_eq!(t.post(&b, &format!("/invitations/{token}/join"), json!({})).await.0, 200);
    let member = t.member_id(&id, &b).await;
    assert_eq!(t.post(&b, "/me/deactivate", json!({"pin": PIN})).await.0, 204);
    assert_eq!(t.post(&a, &format!("/tontines/{id}/members/{member}/approve"), json!({})).await.0, 409);
}

#[tokio::test]
async fn disputes_cannot_block_funds_forever() {
    let t = app().await;
    let (a, b, c, id) = started(&t).await;
    fill_cycle(&t, &[&a, &b, &c], &id).await;
    let release = format!("/cycles/{}/release", cycle(&t, &a, &id, 0).await["id"].as_str().unwrap());
    let claim = json!({"kind": "other", "title": "Contestation", "description": "Je conteste ce cycle."});
    let (_, first) = t.post(&b, &format!("/tontines/{id}/disputes"), claim.clone()).await;
    let first = first["id"].as_str().unwrap().to_owned();

    // Arbitre défaillant : l'administration reprend le dossier.
    let (arbiter, admin) = (t.user("Arbitre").await, t.user("Admin").await);
    t.set_role(&arbiter, "arbiter").await;
    t.set_role(&admin, "admin").await;
    assert_eq!(t.post(&arbiter, &format!("/disputes/{first}/take"), json!({})).await.0, 204);
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1").bind(arbiter.id).execute(&t.db).await.unwrap();
    assert_eq!(t.post(&admin, &format!("/disputes/{first}/take"), json!({})).await.0, 204);
    let no = json!({"outcome": "rejected", "reason": "Aucun élément ne vient étayer la contestation."});
    assert_eq!(t.post(&admin, &format!("/disputes/{first}/decision"), no).await.0, 204);

    // Rouvrir après un rejet ne gèle plus les fonds, sauf prise en charge par un arbitre.
    assert_eq!(t.post(&b, &format!("/tontines/{id}/disputes"), claim).await.0, 201);
    assert_eq!(t.post(&a, &release, json!({})).await.0, 201);
}

#[tokio::test]
async fn strangers_cannot_lock_the_owner_out_or_probe_numbers() {
    let t = app().await;
    let u = t.user("Awa").await;
    let attempt = |phone: &str, uid: &str, pin: &str| json!({"phone": phone, "pin": pin, "device": device(uid)});
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for _ in 0..6 {
        let call = |body| t.call("POST", "/api/v1/auth/login", None, Some(body));
        known.push(call(attempt(&u.phone, "intrus", "908172")).await.0);
        unknown.push(call(attempt("+221781112233", "intrus", "908172")).await.0);
    }
    assert_eq!(known, unknown, "réponses identiques, numéro inscrit ou non");
    assert_eq!(known.last(), Some(&429));
    let owner = attempt(&u.phone, "phone-a", PIN);
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(owner)).await.0, 200, "appareil reconnu");

    // Les essais d'un tiers sur son propre code ne consomment pas celui du titulaire.
    let request = json!({"phone": u.phone, "purpose": "recovery"});
    let (_, mine) = t.call("POST", "/api/v1/auth/otp/request", None, Some(request.clone())).await;
    let (_, theirs) = t.call("POST", "/api/v1/auth/otp/request", None, Some(request)).await;
    let verify = |c: &Value, code: &Value| json!({"challenge_id": c["challenge_id"], "phone": u.phone, "purpose": "recovery", "code": code});
    for _ in 0..5 {
        let wrong = json!("abc");
        assert_eq!(t.call("POST", "/api/v1/auth/otp/verify", None, Some(verify(&theirs, &wrong))).await.0, 401);
    }
    assert_eq!(t.call("POST", "/api/v1/auth/otp/verify", None, Some(verify(&mine, &mine["dev_code"]))).await.0, 200);
}

#[tokio::test]
async fn refunds_and_suspensions_do_not_create_penalties() {
    let t = app().await;
    let (_a, b, c, id) = started(&t).await;
    let admin = t.user("Admin").await;
    t.set_role(&admin, "admin").await;
    let contribution = t.payable(&b, &id).await.unwrap();
    let payment = t.pay(&b, &contribution).await;
    assert_eq!(t.post(&admin, &format!("/admin/payments/{payment}/refund"), json!({})).await.0, 204);
    sqlx::query("UPDATE cycles SET due_date = due_date - 10 WHERE number = 1").execute(&t.db).await.unwrap();
    let (_, p) = t.initiate(&b, &contribution, "apres-remboursement").await;
    assert_eq!((p["amount"].as_i64(), p["penalty_amount"].as_i64()), (Some(10_000), Some(0)), "{p}");

    // Suspension de 20 jours : les échéances encore dans les temps sont repoussées d'autant.
    sqlx::query("UPDATE cycles SET due_date = (now() AT TIME ZONE 'UTC')::date - 19 WHERE number = 1").execute(&t.db).await.unwrap();
    assert_eq!(t.post(&admin, &format!("/tontines/{id}/suspend"), json!({})).await.0, 204);
    sqlx::query("UPDATE tontines SET suspended_at = now() - interval '20 days'").execute(&t.db).await.unwrap();
    assert_eq!(t.post(&admin, &format!("/tontines/{id}/resume"), json!({})).await.0, 204);
    let pending = t.payable(&c, &id).await.unwrap();
    let (_, p) = t.initiate(&c, &pending, "apres-suspension-1").await;
    assert_eq!(p["penalty_amount"], 0, "{p}");
}
