//! Limitation de débit en mémoire, par adresse IP, sur une fenêtre d'une minute.
//! Suffisante pour une instance unique ; à externaliser si plusieurs instances.
use crate::{error::AppError, state::AppState};
use axum::{
    extract::{ConnectInfo, Request, State},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{collections::HashMap, net::SocketAddr, sync::Mutex, time::Instant};

#[derive(Default)]
pub struct RateLimiter {
    windows: Mutex<HashMap<(String, bool), (Instant, u32)>>,
}

impl RateLimiter {
    pub fn allow(&self, key: &str, auth: bool, limit: u32) -> bool {
        let mut map = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if map.len() > 10_000 {
            map.retain(|_, (start, _)| now.duration_since(*start).as_secs() < 60);
        }
        let entry = map.entry((key.to_owned(), auth)).or_insert((now, 0));
        if now.duration_since(entry.0).as_secs() >= 60 {
            *entry = (now, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 <= limit
    }
}

/// Adresse de la connexion, jamais un en-tête falsifiable.
pub struct ClientIp(pub String);

fn ip_of(extensions: &axum::http::Extensions) -> String {
    extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string()).unwrap_or_else(|| "local".into())
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(ClientIp(ip_of(&parts.extensions)))
    }
}

pub async fn limit(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let ip = ip_of(request.extensions());
    let auth = request.uri().path().starts_with("/api/v1/auth/");
    let max = if auth { state.config.auth_rate_limit_per_minute } else { state.config.rate_limit_per_minute };
    if !state.limiter.allow(&ip, auth, max) {
        return AppError::too_many("Trop de requêtes. Patientez une minute.").into_response();
    }
    next.run(request).await
}
