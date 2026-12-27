mod common;
use common::{app, app_with, device, PIN};
use serde_json::json;

#[tokio::test]
async fn registration_login_and_device_verification() {
    let t = app().await;
    let u = t.user("Awa Ndiaye").await;
    let (s, me) = t.get(&u, "/me").await;
    assert_eq!((s, me["full_name"].as_str()), (200, Some("Awa Ndiaye")));

    // Un second compte sur le même numéro est refusé après preuve OTP.
    let v = t.verification(&u.phone, "register").await;
    let body = json!({"verification_token": v, "full_name": "Autre", "pin": PIN, "device": device("x-new")});
    let (s, e) = t.call("POST", "/api/v1/auth/register", None, Some(body)).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("phone_taken")));

    // Appareil connu : connexion directe. Appareil inconnu : OTP exigé.
    let login = |uid: &str, token: Option<String>| json!({"phone": u.phone, "pin": PIN, "device": device(uid), "verification_token": token});
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(login("phone-a", None))).await.0, 200);
    let (s, e) = t.call("POST", "/api/v1/auth/login", None, Some(login("phone-b", None))).await;
    assert_eq!((s, e["error"]["code"].as_str()), (403, Some("device_verification_required")));
    let proof = t.verification(&u.phone, "device").await;
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(login("phone-b", Some(proof.clone())))).await.0, 200);
    // La preuve ne se rejoue pas.
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(login("phone-c", Some(proof)))).await.0, 401);
}

#[tokio::test]
async fn refresh_rotates_and_reuse_kills_the_session() {
    let t = app().await;
    let u = t.user("Moussa Fall").await;
    let body = json!({"refresh_token": u.refresh});
    let (s, next) = t.call("POST", "/api/v1/auth/refresh", None, Some(body.clone())).await;
    assert_eq!(s, 200, "{next}");
    assert_ne!(next["refresh_token"], json!(u.refresh));
    assert_eq!(t.call("POST", "/api/v1/auth/refresh", None, Some(body)).await.0, 401, "rejeu");
    // Toute la session est révoquée, y compris le nouveau jeton et l'accès.
    let again = json!({"refresh_token": next["refresh_token"]});
    assert_eq!(t.call("POST", "/api/v1/auth/refresh", None, Some(again)).await.0, 401);
    assert_eq!(t.get(&u, "/me").await.0, 401);
}

#[tokio::test]
async fn logout_and_session_revocation_are_owner_only() {
    let t = app().await;
    let (a, b) = (t.user("Awa").await, t.user("Binta").await);
    let (_, sessions) = t.get(&a, "/auth/sessions").await;
    let sid = sessions[0]["id"].as_str().unwrap();
    let path = format!("/api/v1/auth/sessions/{sid}");
    assert_eq!(t.call("DELETE", &path, Some(&b.access), None).await.0, 404, "session d'autrui");
    assert_eq!(t.post(&a, "/auth/logout", json!({})).await.0, 204);
    assert_eq!(t.get(&a, "/me").await.0, 401);
}

#[tokio::test]
async fn pin_lockout_survives_parallel_guessing_and_recovery_resets_it() {
    let t = app().await;
    let u = t.user("Cheikh").await;
    let guess = |pin: &str| json!({"phone": u.phone, "pin": pin, "device": device("phone-a")});
    let mut set = tokio::task::JoinSet::new();
    for i in 0..15 {
        let router = t.router.clone();
        let body = guess(&format!("90817{}", i % 10)).to_string();
        set.spawn(async move {
            let request = axum::http::Request::post("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body))
                .unwrap();
            tower::ServiceExt::oneshot(router, request).await.unwrap().status().as_u16()
        });
    }
    let statuses = set.join_all().await;
    assert!(statuses.iter().filter(|s| **s == 401).count() <= 4, "{statuses:?}");
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(guess(PIN))).await.0, 429, "verrouillé");

    let v = t.verification(&u.phone, "recovery").await;
    let body = json!({"verification_token": v, "new_pin": "582047", "device": device("phone-z")});
    assert_eq!(t.call("POST", "/api/v1/auth/recover", None, Some(body)).await.0, 200);
    assert_eq!(t.get(&u, "/me").await.0, 401, "anciennes sessions révoquées");
    let login = json!({"phone": u.phone, "pin": "582047", "device": device("phone-z")});
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(login)).await.0, 200);
}

#[tokio::test]
async fn otp_limits_and_input_validation() {
    let t = app().await;
    let request = |phone: &str| json!({"phone": phone, "purpose": "register"});
    for _ in 0..3 {
        assert_eq!(t.call("POST", "/api/v1/auth/otp/request", None, Some(request("76 000 11 22"))).await.0, 200);
    }
    assert_eq!(t.call("POST", "/api/v1/auth/otp/request", None, Some(request("76 000 11 22"))).await.0, 429);
    assert_eq!(t.call("POST", "/api/v1/auth/otp/request", None, Some(request("33 800 00 00"))).await.0, 422);

    // Cinq codes faux : le bon ne passe plus.
    let (_, otp) = t.call("POST", "/api/v1/auth/otp/request", None, Some(request("78 000 11 22"))).await;
    let code = otp["dev_code"].as_str().unwrap();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    let challenge = otp["challenge_id"].clone();
    let verify = |c: &str| json!({"challenge_id": challenge, "phone": "78 000 11 22", "purpose": "register", "code": c});
    for _ in 0..5 {
        assert_eq!(t.call("POST", "/api/v1/auth/otp/verify", None, Some(verify(wrong))).await.0, 401);
    }
    assert_eq!(t.call("POST", "/api/v1/auth/otp/verify", None, Some(verify(code))).await.0, 401);
    // Jeton forgé ou absent.
    assert_eq!(t.call("GET", "/api/v1/me", Some("abc.def.ghi"), None).await.0, 401);
    assert_eq!(t.call("GET", "/api/v1/me", None, None).await.0, 401);
}

#[tokio::test]
async fn auth_endpoints_are_rate_limited() {
    let t = app_with(|c| c.auth_rate_limit_per_minute = 3).await;
    let body = json!({"phone": "77 999 88 77", "pin": "000000", "device": device("phone-a")});
    for _ in 0..3 {
        assert_ne!(t.call("POST", "/api/v1/auth/login", None, Some(body.clone())).await.0, 429);
    }
    assert_eq!(t.call("POST", "/api/v1/auth/login", None, Some(body)).await.0, 429);
}

#[tokio::test]
async fn deactivation_requires_no_commitment() {
    let t = app().await;
    let (a, b) = (t.user("Awa").await, t.user("Binta").await);
    t.group(&a, &[&b], json!({})).await;
    let (s, e) = t.post(&b, "/me/deactivate", json!({"pin": PIN})).await;
    assert_eq!((s, e["error"]["code"].as_str()), (409, Some("active_commitments")));
    let c = t.user("Coumba").await;
    assert_eq!(t.post(&c, "/me/deactivate", json!({"pin": PIN})).await.0, 204);
    assert_eq!(t.get(&c, "/me").await.0, 401);
}
