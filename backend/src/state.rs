use crate::{config::Config, rate_limit::RateLimiter};
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub limiter: Arc<RateLimiter>,
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self {
        Self { db, config: Arc::new(config), limiter: Arc::new(RateLimiter::default()) }
    }
}
