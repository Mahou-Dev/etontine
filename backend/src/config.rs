use std::env;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Test,
    Production,
}

#[derive(Clone)]
pub struct Config {
    pub env: AppEnv,
    pub database_url: String,
    pub bind_addr: String,
    pub public_base_url: String,
    pub jwt_secret: String,
    pub wave_webhook_secret: String,
    /// Renvoie le code OTP dans la réponse (développement uniquement).
    pub otp_dev_echo: bool,
    pub rate_limit_per_minute: u32,
    pub auth_rate_limit_per_minute: u32,
    pub access_ttl_secs: i64,
    pub refresh_ttl_days: i64,
}

fn required(name: &str) -> Result<String, String> {
    env::var(name).ok().filter(|v| !v.is_empty()).ok_or(format!("variable {name} manquante"))
}

fn number<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match env::var(name) {
        Ok(v) => v.parse().map_err(|_| format!("variable {name} invalide")),
        Err(_) => Ok(default),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let env_name = env::var("APP_ENV").unwrap_or_else(|_| "production".into());
        let app_env = match env_name.as_str() {
            "development" => AppEnv::Development,
            "test" => AppEnv::Test,
            "production" => AppEnv::Production,
            other => return Err(format!("APP_ENV inconnu : {other}")),
        };
        let config = Config {
            database_url: required("DATABASE_URL")?,
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into()),
            public_base_url: env::var("PUBLIC_BASE_URL").unwrap_or_else(|_| "http://localhost:8080".into()),
            jwt_secret: required("JWT_SECRET")?,
            wave_webhook_secret: required("WAVE_WEBHOOK_SECRET")?,
            otp_dev_echo: env::var("OTP_DEV_ECHO").is_ok_and(|v| v == "true"),
            rate_limit_per_minute: number("RATE_LIMIT_PER_MINUTE", 300)?,
            auth_rate_limit_per_minute: number("AUTH_RATE_LIMIT_PER_MINUTE", 30)?,
            access_ttl_secs: number("ACCESS_TTL_SECS", 900)?,
            refresh_ttl_days: number("REFRESH_TTL_DAYS", 30)?,
            env: app_env,
        };
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.jwt_secret.len() < 32 || self.wave_webhook_secret.len() < 32 {
            return Err("JWT_SECRET et WAVE_WEBHOOK_SECRET doivent faire au moins 32 caractères".into());
        }
        if self.env == AppEnv::Production {
            // Ni fournisseur de paiement réel ni passerelle SMS ne sont branchés :
            // refuser de démarrer plutôt que simuler de l'argent en production.
            return Err("mode production indisponible : aucun fournisseur de paiement réel ni SMS n'est intégré".into());
        }
        Ok(())
    }
}
