//! Harnais d'intégration : une base PostgreSQL neuve par test, l'application appelée en mémoire.
#![allow(dead_code)]
use axum::{body::Body, http::Request, Router};
use etontine_api::{
    app,
    config::{AppEnv, Config},
    state::AppState,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, AssertSqlSafe, Connection, PgConnection, PgPool};
use std::sync::atomic::{AtomicU32, Ordering};
use tower::ServiceExt;
use uuid::Uuid;

pub const SECRET: &str = "test-webhook-secret-0123456789abcdef";
pub const PIN: &str = "274913";
static PHONES: AtomicU32 = AtomicU32::new(1);

pub struct TestApp {
    pub router: Router,
    pub db: PgPool,
    pub state: AppState,
}

pub struct User {
    pub id: Uuid,
    pub phone: String,
    pub access: String,
    pub refresh: String,
}

fn server_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://etontine:etontine_dev@localhost:5432/postgres".into())
}

pub async fn app() -> TestApp {
    app_with(|_| {}).await
}

pub async fn app_with(tune: impl FnOnce(&mut Config)) -> TestApp {
    let base = server_url();
    let name = format!("etontine_test_{}", Uuid::new_v4().simple());
    let mut admin = PgConnection::connect(&base).await.expect("PostgreSQL de test injoignable");
    sqlx::query(AssertSqlSafe(format!("CREATE DATABASE {name}"))).execute(&mut admin).await.unwrap();
    let url = format!("{}/{name}", base.rsplit_once('/').unwrap().0);
    let db = PgPoolOptions::new().max_connections(8).connect(&url).await.unwrap();
    sqlx::migrate!("./migrations").run(&db).await.unwrap();
    let mut config = Config {
        env: AppEnv::Test,
        database_url: url,
        bind_addr: "127.0.0.1:0".into(),
        public_base_url: "http://test.local".into(),
        jwt_secret: "test-jwt-secret-0123456789abcdefghij".into(),
        wave_webhook_secret: SECRET.into(),
        otp_dev_echo: true,
        rate_limit_per_minute: 100_000,
        auth_rate_limit_per_minute: 100_000,
        access_ttl_secs: 900,
        refresh_ttl_days: 30,
    };
    tune(&mut config);
    let state = AppState::new(db.clone(), config);
    TestApp { router: app::build(state.clone()), db, state }
}

impl TestApp {
    pub async fn raw(&self, request: Request<Body>) -> (u16, Vec<u8>) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        (status, response.into_body().collect().await.unwrap().to_bytes().to_vec())
    }

    pub async fn call(&self, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (u16, Value) {
        self.call_with(method, path, token, body, &[]).await
    }

    pub async fn call_with(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> (u16, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(t) = token {
            request = request.header("authorization", format!("Bearer {t}"));
        }
        for (k, v) in headers {
            request = request.header(*k, *v);
        }
        let body = match body {
            Some(v) => {
                request = request.header("content-type", "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let (status, bytes) = self.raw(request.body(body).unwrap()).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    pub async fn get(&self, user: &User, path: &str) -> (u16, Value) {
        self.call("GET", &format!("/api/v1{path}"), Some(&user.access), None).await
    }

    pub async fn post(&self, user: &User, path: &str, body: Value) -> (u16, Value) {
        self.call("POST", &format!("/api/v1{path}"), Some(&user.access), Some(body)).await
    }

    /// Demande puis vérifie un OTP, renvoie le jeton de vérification.
    pub async fn verification(&self, phone: &str, purpose: &str) -> String {
        let (s, otp) = self
            .call("POST", "/api/v1/auth/otp/request", None, Some(json!({"phone": phone, "purpose": purpose})))
            .await;
        assert_eq!(s, 200, "{otp}");
        let (s, v) = self
            .call(
                "POST",
                "/api/v1/auth/otp/verify",
                None,
                Some(json!({"challenge_id": otp["challenge_id"], "phone": phone, "purpose": purpose, "code": otp["dev_code"]})),
            )
            .await;
        assert_eq!(s, 200, "{v}");
        v["verification_token"].as_str().unwrap().to_owned()
    }

    pub async fn user(&self, name: &str) -> User {
        let phone = format!("+22177{:07}", PHONES.fetch_add(1, Ordering::SeqCst));
        let token = self.verification(&phone, "register").await;
        let (s, t) = self
            .call(
                "POST",
                "/api/v1/auth/register",
                None,
                Some(json!({"verification_token": token, "full_name": name, "pin": PIN, "device": device("phone-a")})),
            )
            .await;
        assert_eq!(s, 201, "{t}");
        User {
            id: t["user_id"].as_str().unwrap().parse().unwrap(),
            phone,
            access: t["access_token"].as_str().unwrap().into(),
            refresh: t["refresh_token"].as_str().unwrap().into(),
        }
    }

    pub async fn set_role(&self, user: &User, role: &str) {
        sqlx::query("UPDATE users SET role = $2 WHERE id = $1").bind(user.id).bind(role).execute(&self.db).await.unwrap();
    }

    /// Tontine ouverte aux adhésions, avec `others` acceptés.
    pub async fn group(&self, organizer: &User, others: &[&User], extra: Value) -> String {
        let (s, t) = self.post(organizer, "/tontines", tontine_input(extra)).await;
        assert_eq!(s, 201, "{t}");
        let id = t["id"].as_str().unwrap().to_owned();
        assert_eq!(self.post(organizer, &format!("/tontines/{id}/publish"), json!({})).await.0, 200);
        for other in others {
            self.join(organizer, other, &id).await;
        }
        id
    }

    pub async fn join(&self, organizer: &User, other: &User, id: &str) -> String {
        let (s, inv) = self.post(organizer, &format!("/tontines/{id}/invitations"), json!({"max_uses": 1})).await;
        assert_eq!(s, 201, "{inv}");
        let token = inv["token"].as_str().unwrap();
        let (s, r) = self.post(other, &format!("/invitations/{token}/join"), json!({})).await;
        assert_eq!(s, 200, "{r}");
        let member = self.member_id(id, other).await;
        assert_eq!(self.post(organizer, &format!("/tontines/{id}/members/{member}/approve"), json!({})).await.0, 204);
        member
    }

    pub async fn member_id(&self, tontine: &str, user: &User) -> String {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM memberships WHERE tontine_id = $1 AND user_id = $2")
            .bind(tontine.parse::<Uuid>().unwrap())
            .bind(user.id)
            .fetch_one(&self.db)
            .await
            .unwrap()
            .to_string()
    }

    pub async fn start(&self, organizer: &User, id: &str) {
        let (s, t) = self.post(organizer, &format!("/tontines/{id}/start"), json!({})).await;
        assert_eq!(s, 200, "{t}");
    }

    /// Cotisation que l'utilisateur doit régler maintenant.
    pub async fn payable(&self, user: &User, tontine: &str) -> Option<String> {
        let (s, list) = self.get(user, "/me/contributions?status=due").await;
        assert_eq!(s, 200, "{list}");
        list.as_array()
            .unwrap()
            .iter()
            .find(|c| c["tontine_id"] == tontine && c["payable"] == true)
            .map(|c| c["id"].as_str().unwrap().to_owned())
    }

    pub async fn initiate(&self, user: &User, contribution: &str, key: &str) -> (u16, Value) {
        self.call_with(
            "POST",
            &format!("/api/v1/contributions/{contribution}/pay"),
            Some(&user.access),
            None,
            &[("idempotency-key", key)],
        )
        .await
    }

    /// Paie de bout en bout par la page du simulateur.
    pub async fn pay(&self, user: &User, contribution: &str) -> String {
        let (s, p) = self.initiate(user, contribution, &Uuid::new_v4().to_string()).await;
        assert_eq!(s, 201, "{p}");
        let path = p["checkout_url"].as_str().unwrap().strip_prefix("http://test.local").unwrap().to_owned();
        assert_eq!(self.call("POST", &format!("{path}/confirm"), None, None).await.0, 200);
        p["id"].as_str().unwrap().to_owned()
    }

    pub async fn webhook(&self, signature: &str, body: &str) -> (u16, Value) {
        let request = Request::builder()
            .method("POST")
            .uri("/api/v1/webhooks/wave")
            .header("content-type", "application/json")
            .header("wave-signature", signature)
            .body(Body::from(body.to_owned()))
            .unwrap();
        let (s, b) = self.raw(request).await;
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    /// Événement signé comme le ferait le prestataire.
    pub fn signed_event(&self, event_id: &str, reference: &str, amount: i64) -> (String, String) {
        let body = json!({"id": event_id, "type": "checkout.session.completed",
            "data": {"id": reference, "amount": amount.to_string(), "currency": "XOF"}})
        .to_string();
        let header = etontine_api::modules::payments::signature_header(SECRET, chrono::Utc::now().timestamp(), body.as_bytes());
        (header, body)
    }

    pub async fn scalar(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub async fn assert_books_balanced(&self) {
        let r = etontine_api::modules::accounting::reconcile(&self.db).await.unwrap();
        let problems: Vec<_> = r.checks.iter().filter(|c| c.anomalies != 0).map(|c| c.name.as_str()).collect();
        assert!(r.ok, "rapprochement en échec : {problems:?}");
    }
}

pub fn device(uid: &str) -> Value {
    json!({"uid": format!("device-{uid}"), "name": "Android de test", "platform": "android"})
}

pub fn tontine_input(extra: Value) -> Value {
    let mut v = json!({
        "name": "Tontine des voisins", "description": "Épargne du quartier", "category": "communaute",
        "visibility": "private", "contribution_amount": 10000, "frequency": "monthly", "max_members": 10,
        "start_date": chrono::Utc::now().date_naive(), "rules": "Chacun cotise avant l'échéance.",
        "penalty_type": "fixed", "penalty_value": 500, "grace_days": 2, "allocation_method": "seniority"
    });
    for (k, val) in extra.as_object().cloned().unwrap_or_default() {
        v[k] = val;
    }
    v
}
