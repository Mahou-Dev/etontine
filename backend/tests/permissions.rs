mod common;
use common::{app, tontine_input, TestApp, User, PIN};
use serde_json::json;

async fn started(t: &TestApp) -> (User, User, User, String) {
    let (a, b, c) = (t.user("Awa").await, t.user("Binta").await, t.user("Cheikh").await);
    let id = t.group(&a, &[&b, &c], json!({})).await;
    t.start(&a, &id).await;
    (a, b, c, id)
}

#[tokio::test]
async fn outsiders_see_nothing_and_members_cannot_manage() {
    let t = app().await;
    let (a, b, _c, id) = started(&t).await;
    let outsider = t.user("Intrus").await;
    let contribution = t.payable(&b, &id).await.unwrap();
    let payment = t.pay(&b, &contribution).await;
    let (_, cycles) = t.get(&a, &format!("/tontines/{id}/cycles")).await;
    let cycle = cycles[0]["id"].as_str().unwrap().to_owned();

    for path in [
        format!("/tontines/{id}"),
        format!("/tontines/{id}/members"),
        format!("/tontines/{id}/cycles"),
        format!("/tontines/{id}/funds"),
        format!("/tontines/{id}/movements"),
        format!("/tontines/{id}/export.csv"),
        format!("/tontines/{id}/order"),
        format!("/tontines/{id}/history"),
        format!("/cycles/{cycle}"),
        format!("/payments/{payment}"),
        format!("/payments/{payment}/receipt"),
    ] {
        assert_eq!(t.get(&outsider, &path).await.0, 404, "{path}");
    }
    assert_eq!(t.initiate(&outsider, &contribution, "intrusion-0001").await.0, 404);
    assert_eq!(t.initiate(&a, &contribution, "intrusion-0002").await.0, 404, "même l'organisateur");
    assert_eq!(t.get(&a, &format!("/payments/{payment}")).await.0, 404);
    assert_eq!(t.post(&outsider, &format!("/cycles/{cycle}/release"), json!({})).await.0, 404);

    let member = t.member_id(&id, &b).await;
    for path in [
        format!("/tontines/{id}/start"),
        format!("/tontines/{id}/suspend"),
        format!("/tontines/{id}/cancel"),
        format!("/tontines/{id}/invitations"),
        format!("/tontines/{id}/members/{member}/remove"),
        format!("/cycles/{cycle}/release"),
    ] {
        assert_eq!(t.post(&b, &path, json!({})).await.0, 403, "{path}");
    }
    let admin_paths = ["/admin/stats", "/admin/users", "/admin/audit", "/admin/reconciliation", "/admin/settings"];
    for path in admin_paths {
        assert_eq!(t.get(&a, path).await.0, 403, "{path}");
    }
    let (s, csv) = t
        .raw(
            axum::http::Request::get(format!("/api/v1/tontines/{id}/export.csv"))
                .header("authorization", format!("Bearer {}", b.access))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, 200);
    let csv = String::from_utf8(csv).unwrap();
    assert!(csv.starts_with("date;reference;type") && csv.contains("Cotisation reçue"), "{csv}");
}

#[tokio::test]
async fn invitations_capacity_and_rules_consent() {
    let t = app().await;
    let a = t.user("Awa").await;
    let (b, c, d) = (t.user("Binta").await, t.user("Cheikh").await, t.user("Demba").await);
    let id = t.group(&a, &[], json!({"max_members": 2})).await;

    let (_, inv) = t.post(&a, &format!("/tontines/{id}/invitations"), json!({"max_uses": 5})).await;
    let token = inv["token"].as_str().unwrap();
    for u in [&b, &c, &d] {
        assert_eq!(t.post(u, &format!("/invitations/{token}/join"), json!({})).await.0, 200);
    }
    assert_eq!(t.post(&b, &format!("/invitations/{token}/join"), json!({})).await.0, 409, "doublon");
    // Une demande en attente n'ouvre aucun accès aux données du groupe.
    assert_eq!(t.get(&b, &format!("/tontines/{id}/members")).await.0, 404);

    // Une seule place : trois acceptations simultanées, une seule passe.
    let mut set = tokio::task::JoinSet::new();
    for u in [&b, &c, &d] {
        let member = t.member_id(&id, u).await;
        let request = axum::http::Request::post(format!("/api/v1/tontines/{id}/members/{member}/approve"))
            .header("authorization", format!("Bearer {}", a.access))
            .body(axum::body::Body::empty())
            .unwrap();
        let router = t.router.clone();
        set.spawn(async move { tower::ServiceExt::oneshot(router, request).await.unwrap().status().as_u16() });
    }
    let statuses = set.join_all().await;
    assert_eq!(statuses.iter().filter(|s| **s == 204).count(), 1, "{statuses:?}");

    // Changer les règles exige un nouvel accord avant le démarrage.
    let joined: uuid::Uuid = sqlx::query_scalar(
        "SELECT user_id FROM memberships WHERE tontine_id = $1 AND status = 'active' AND role = 'member'",
    )
    .bind(id.parse::<uuid::Uuid>().unwrap())
    .fetch_one(&t.db)
    .await
    .unwrap();
    let joined = [&b, &c, &d].into_iter().find(|u| u.id == joined).unwrap();
    let changed = tontine_input(json!({"max_members": 2, "contribution_amount": 20000}));
    let (s, body) = t.call("PATCH", &format!("/api/v1/tontines/{id}"), Some(&a.access), Some(changed)).await;
    assert_eq!((s, body["rules_version"].as_i64()), (200, Some(2)), "{body}");
    let (s, e) = t.post(&a, &format!("/tontines/{id}/start"), json!({})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("rules_not_accepted")));
    let accept = format!("/tontines/{id}/accept-rules");
    let (s, e) = t.post(joined, &accept, json!({"rules_version": 1})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("rules_changed")), "version périmée");
    assert_eq!(t.post(joined, &accept, json!({"rules_version": 2})).await.0, 204);
    t.start(&a, &id).await;
    let (s, e) = t.post(joined, &format!("/tontines/{id}/leave"), json!({})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("engaged")));
}

#[tokio::test]
async fn invitation_exhaustion_manual_order_and_explore() {
    let t = app().await;
    let (a, b, c) = (t.user("Awa").await, t.user("Binta").await, t.user("Cheikh").await);
    let id = t.group(&a, &[&b], json!({"allocation_method": "manual", "visibility": "public", "name": "Caisse Médina"})).await;
    let (_, page) = t.get(&c, "/explore?search=m%C3%A9dina&max_amount=10000").await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(t.get(&c, "/explore?search=%25").await.1["items"].as_array().unwrap().len(), 0, "joker neutralisé");
    assert_eq!(t.post(&c, &format!("/tontines/{id}/join"), json!({})).await.0, 204);

    let (_, inv) = t.post(&a, &format!("/tontines/{id}/invitations"), json!({"max_uses": 1})).await;
    let token = inv["token"].as_str().unwrap().to_owned();
    let d = t.user("Demba").await;
    assert_eq!(t.post(&d, &format!("/invitations/{token}/join"), json!({})).await.0, 200);
    let e = t.user("Elou").await;
    assert_eq!(t.post(&e, &format!("/invitations/{token}/join"), json!({})).await.0, 409, "épuisée");

    let (s, err) = t.post(&a, &format!("/tontines/{id}/start"), json!({})).await;
    assert_eq!((s, err["error"]["code"].as_str()), (409, Some("order_missing")));
    let (ma, mb) = (t.member_id(&id, &a).await, t.member_id(&id, &b).await);
    let url = format!("/api/v1/tontines/{id}/order");
    let order = |ids: serde_json::Value| t.call("PUT", &url, Some(&a.access), Some(json!({"membership_ids": ids})));
    assert_eq!(order(json!([mb, mb])).await.0, 422);
    assert_eq!(order(json!([mb, ma])).await.0, 204);
    // L'ordre publié doit être accepté par chacun avant le démarrage.
    let (s, err) = t.post(&a, &format!("/tontines/{id}/start"), json!({})).await;
    assert_eq!((s, err["error"]["code"].as_str()), (409, Some("rules_not_accepted")));
    assert_eq!(t.post(&b, &format!("/tontines/{id}/accept-rules"), json!({"rules_version": 2})).await.0, 204);
    t.start(&a, &id).await;
    let (_, cycles) = t.get(&a, &format!("/tontines/{id}/cycles")).await;
    assert_eq!(cycles[0]["beneficiary_name"], "Binta");
}

#[tokio::test]
async fn disputes_block_releases_until_a_neutral_arbiter_decides() {
    let t = app().await;
    let (a, b, c, id) = started(&t).await;
    for u in [&a, &b, &c] {
        let contribution = t.payable(u, &id).await.unwrap();
        t.pay(u, &contribution).await;
    }
    let against = t.member_id(&id, &a).await;
    let (s, d) = t
        .post(&b, &format!("/tontines/{id}/disputes"), json!({"kind": "behaviour", "title": "Ordre contesté",
            "description": "Je conteste le déroulement annoncé.", "against_membership_id": against}))
        .await;
    assert_eq!(s, 201, "{d}");
    let dispute = d["id"].as_str().unwrap().to_owned();
    let (_, cycles) = t.get(&a, &format!("/tontines/{id}/cycles")).await;
    let release = format!("/cycles/{}/release", cycles[0]["id"].as_str().unwrap());
    let (s, e) = t.post(&a, &release, json!({})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("release_blocked")));

    // Pièces : type réel contrôlé, accès réservé.
    let upload = |content: &'static str, user: &User| {
        let body = format!(
            "--X\r\nContent-Disposition: form-data; name=\"file\"; filename=\"../../x.pdf\"\r\nContent-Type: application/pdf\r\n\r\n{content}\r\n--X--\r\n"
        );
        axum::http::Request::post(format!("/api/v1/disputes/{dispute}/evidence"))
            .header("authorization", format!("Bearer {}", user.access))
            .header("content-type", "multipart/form-data; boundary=X")
            .body(axum::body::Body::from(body))
            .unwrap()
    };
    assert_eq!(t.raw(upload("<script>alert(1)</script>", &b)).await.0, 422);
    assert_eq!(t.raw(upload("%PDF-1.4 preuve", &b)).await.0, 201);
    let outsider = t.user("Intrus").await;
    assert_eq!(t.raw(upload("%PDF-1.4 preuve", &outsider)).await.0, 404);
    let (_, detail) = t.get(&c, &format!("/disputes/{dispute}")).await;
    assert_eq!(detail["evidence"][0]["filename"], "piece-1.pdf");
    let evidence = format!("/disputes/{dispute}/evidence/{}", detail["evidence"][0]["id"].as_str().unwrap());
    assert_eq!(t.get(&outsider, &evidence).await.0, 404);
    assert_eq!(t.get(&outsider, &format!("/disputes/{dispute}")).await.0, 404);

    // L'organisateur ne peut pas trancher ; un arbitre membre du groupe non plus.
    let decision = json!({"outcome": "resolved", "reason": "Après examen des pièces, le grief est fondé.", "fault_confirmed": true});
    assert_eq!(t.post(&a, &format!("/disputes/{dispute}/decision"), decision.clone()).await.0, 403);
    t.set_role(&c, "arbiter").await;
    assert_eq!(t.post(&c, &format!("/disputes/{dispute}/take"), json!({})).await.0, 403);
    let arbiter = t.user("Arbitre").await;
    t.set_role(&arbiter, "arbiter").await;
    assert_eq!(t.post(&b, &format!("/disputes/{dispute}/escalate"), json!({})).await.0, 204);
    assert_eq!(t.post(&arbiter, &format!("/disputes/{dispute}/decision"), decision.clone()).await.0, 403, "non saisi");
    assert_eq!(t.post(&arbiter, &format!("/disputes/{dispute}/take"), json!({})).await.0, 204);
    let short = json!({"outcome": "resolved", "reason": "oui"});
    assert_eq!(t.post(&arbiter, &format!("/disputes/{dispute}/decision"), short).await.0, 422);
    assert_eq!(t.post(&arbiter, &format!("/disputes/{dispute}/decision"), decision).await.0, 204);

    assert_eq!(t.post(&a, &release, json!({})).await.0, 201);
    let (_, rep) = t.get(&a, "/me/reputation").await;
    assert_eq!(rep["incidents"], 1);
}

#[tokio::test]
async fn administration_suspension_and_moderation() {
    let t = app().await;
    let (a, b, _c, id) = started(&t).await;
    let admin = t.user("Admin").await;
    t.set_role(&admin, "admin").await;

    assert_eq!(t.post(&admin, &format!("/tontines/{id}/suspend"), json!({})).await.0, 204);
    let contribution = sqlx::query_scalar::<_, uuid::Uuid>(
        "SELECT c.id FROM contributions c JOIN memberships m ON m.id = c.membership_id WHERE m.user_id = $1 LIMIT 1",
    )
    .bind(b.id)
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!(t.initiate(&b, &contribution.to_string(), "suspendue-001").await.0, 409);
    let (s, e) = t.post(&a, &format!("/tontines/{id}/resume"), json!({})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (403, Some("admin_suspension")));
    assert_eq!(t.post(&admin, &format!("/tontines/{id}/resume"), json!({})).await.0, 204);

    let report = json!({"reason": "Comportement suspect de l'organisateur."});
    assert_eq!(t.post(&b, &format!("/tontines/{id}/report"), report.clone()).await.0, 201);
    let (_, reports) = t.get(&admin, "/admin/reports").await;
    let rid = reports[0]["id"].as_str().unwrap();
    assert_eq!(t.post(&admin, &format!("/admin/reports/{rid}/close"), report).await.0, 204);

    // L'administration voit les litiges dès leur ouverture, avant toute demande d'arbitrage.
    let claim = json!({"kind": "other", "title": "Question", "description": "Un point reste à clarifier."});
    assert_eq!(t.post(&b, &format!("/tontines/{id}/disputes"), claim).await.0, 201);
    assert_eq!(t.get(&admin, "/disputes").await.1.as_array().unwrap().len(), 1);

    let (s, users) = t.get(&admin, "/admin/users?search=Binta").await;
    assert_eq!(s, 200);
    assert!(users[0]["phone"].as_str().unwrap().contains('•'), "numéro masqué");
    let patch = format!("/api/v1/admin/users/{}", b.id);
    assert_eq!(t.call("PATCH", &patch, Some(&admin.access), Some(json!({"status": "suspended"}))).await.0, 204);
    assert_eq!(t.get(&b, "/me").await.0, 401, "accès coupé immédiatement");
    let login = json!({"phone": b.phone, "pin": PIN, "device": common::device("phone-a")});
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(login)).await.0, 403);

    let (s, stats) = t.get(&admin, "/admin/stats").await;
    assert_eq!((s, stats["active_tontines"].as_i64()), (200, Some(1)));
    assert!(t.get(&admin, "/admin/reconciliation").await.1["ok"].as_bool().unwrap());
    assert!(t.get(&admin, "/admin/audit").await.1.as_array().unwrap().len() > 5);

    let setting = json!({"value": 5000});
    let url = "/api/v1/admin/settings/max_contribution_amount";
    assert_eq!(t.call("PUT", url, Some(&admin.access), Some(setting)).await.0, 204);
    assert_eq!(t.post(&a, "/tontines", tontine_input(json!({}))).await.0, 422);
}

#[tokio::test]
async fn every_api_route_is_documented_and_protected() {
    let t = app().await;
    let doc = serde_json::to_value(etontine_api::app::openapi()).unwrap();
    let public = ["/api/v1/auth/otp/request", "/api/v1/auth/otp/verify", "/api/v1/auth/register", "/api/v1/auth/login",
        "/api/v1/auth/recover", "/api/v1/auth/refresh", "/api/v1/webhooks/wave"];
    let paths = doc["paths"].as_object().unwrap();
    assert!(paths.len() > 55, "{}", paths.len());
    let mut checked = 0;
    for (path, methods) in paths {
        if public.contains(&path.as_str()) {
            continue;
        }
        let mut url = path.clone();
        for name in ["{id}", "{member_id}", "{invitation_id}", "{evidence_id}"] {
            url = url.replace(name, "00000000-0000-4000-8000-000000000000");
        }
        url = url.replace("{token}", "x").replace("{decision}", "approve").replace("{step}", "take").replace("{key}", "k");
        for method in methods.as_object().unwrap().keys() {
            let request = axum::http::Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(&url)
                .header("content-type", if url.ends_with("/evidence") { "multipart/form-data; boundary=X" } else { "application/json" })
                .body(axum::body::Body::from("{}"))
                .unwrap();
            assert_eq!(t.raw(request).await.0, 401, "{method} {path}");
            checked += 1;
        }
    }
    assert!(checked > 60, "{checked}");
}
