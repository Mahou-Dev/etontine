//! Assemblage des modules en une application HTTP.
use crate::{modules, rate_limit, state::AppState};
use axum::{
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{header, HeaderValue},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
    Json, Router,
};
use utoipa::{
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
    OpenApi,
};
use utoipa_axum::router::OpenApiRouter;

#[derive(OpenApi)]
#[openapi(info(
    title = "E-Tontine Sénégal API",
    version = "0.1.0",
    description = "Montants en francs CFA (entiers). Authentification : Bearer <access_token>. Paiements simulés."
))]
struct ApiDoc;

fn api_router() -> OpenApiRouter<AppState> {
    let v1 = OpenApiRouter::new()
        .merge(modules::identity::router())
        .merge(modules::users::router())
        .merge(modules::tontines::router())
        .merge(modules::membership::router())
        .merge(modules::cycles::router())
        .merge(modules::contributions::router())
        .merge(modules::payments::router())
        .merge(modules::escrow::router())
        .merge(modules::accounting::router())
        .merge(modules::disputes::router())
        .merge(modules::notifications::router())
        .merge(modules::admin::router());
    OpenApiRouter::with_openapi(ApiDoc::openapi()).nest("/api/v1", v1)
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    let mut doc = api_router().split_for_parts().1;
    doc.components.get_or_insert_default().add_security_scheme(
        "bearer",
        SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).bearer_format("JWT").build()),
    );
    doc
}

async fn security_headers(request: Request, next: Next) -> Response {
    let api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; \
             form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
    );
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    if api {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, content_type)], body)
}

/// Page d'atterrissage d'un lien d'invitation : ouvre l'application ou affiche le code.
async fn invitation_page(Path(token): Path<String>) -> Response {
    // Seuls des caractères hexadécimaux sont réinjectés dans la page.
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return (axum::http::StatusCode::NOT_FOUND, "Invitation introuvable").into_response();
    }
    Html(format!(
        "<!doctype html><html lang=fr><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>Invitation E-Tontine</title><link rel=stylesheet href=/assets/sandbox.css>\
         <main><h1>Vous êtes invité à une tontine</h1>\
         <p><a class=button href='etontine://app/i/{token}'>Ouvrir E-Tontine</a></p>\
         <p>Sinon, copiez ce code dans « Rejoindre avec un code » :</p><p class=code>{token}</p></main>"
    ))
    .into_response()
}

async fn health(State(state): State<AppState>) -> Response {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(_) => (axum::http::StatusCode::SERVICE_UNAVAILABLE, "base indisponible").into_response(),
    }
}

pub fn build(state: AppState) -> Router {
    let (router, _) = api_router().split_for_parts();
    router
        .merge(modules::payments::sandbox_router())
        .route("/api/openapi.json", get(|| async { Json(openapi()) }))
        .route("/health", get(health))
        .route("/i/{token}", get(invitation_page))
        .route("/admin", get(|| async { Html(include_str!("../static/admin.html")) }))
        .route("/assets/admin.js", get(|| async { asset("text/javascript; charset=utf-8", include_str!("../static/admin.js")) }))
        .route("/assets/admin.css", get(|| async { asset("text/css; charset=utf-8", include_str!("../static/admin.css")) }))
        .route("/assets/sandbox.css", get(|| async { asset("text/css; charset=utf-8", include_str!("../static/sandbox.css")) }))
        // Marge pour l'encodage multipart autour d'un justificatif de 5 Mo.
        .layer(DefaultBodyLimit::max(modules::disputes::MAX_EVIDENCE_BYTES + 64 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), rate_limit::limit))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}
