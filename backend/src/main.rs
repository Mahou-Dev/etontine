use etontine_api::{app, config::{AppEnv, Config}, modules::notifications, security, state::AppState};
use sqlx::postgres::PgPoolOptions;
use std::{net::SocketAddr, time::Duration};

const USAGE: &str = "usage : etontine-api [serve | migrate | openapi | create-admin <téléphone> <nom> | create-arbiter <téléphone> <nom> | seed-demo]";

async fn create_staff(state: &AppState, role: &str, phone: &str, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let phone = security::normalize_phone(phone).map_err(|e| e.message)?;
    // Jamais de code par défaut : il est fourni par l'environnement, pas par la ligne de commande.
    let pin = std::env::var("STAFF_PIN").map_err(|_| "définissez STAFF_PIN (6 chiffres)")?;
    security::check_pin_strength(&pin).map_err(|e| e.message)?;
    let hash = security::hash_pin(pin).await.map_err(|e| e.message)?;
    sqlx::query(
        "INSERT INTO users (id, phone, full_name, pin_hash, role) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (phone) DO UPDATE SET role = excluded.role",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(phone)
    .bind(name)
    .bind(hash)
    .bind(role)
    .execute(&state.db)
    .await?;
    println!("Compte {role} prêt. Un compte existant conserve son code secret.");
    Ok(())
}

/// Comptes fictifs, réservés au développement.
async fn seed_demo(state: &AppState) -> Result<(), Box<dyn std::error::Error>> {
    if state.config.env != AppEnv::Development {
        return Err("seed-demo est réservé à APP_ENV=development".into());
    }
    let hash = security::hash_pin("274913".into()).await.map_err(|e| e.message)?;
    for (phone, name, city) in [
        ("+221770000001", "Awa Démo", "Dakar"),
        ("+221770000002", "Moussa Démo", "Thiès"),
        ("+221770000003", "Fatou Démo", "Saint-Louis"),
    ] {
        sqlx::query("INSERT INTO users (id, phone, full_name, city, pin_hash) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (phone) DO NOTHING")
            .bind(uuid::Uuid::new_v4())
            .bind(phone)
            .bind(name)
            .bind(city)
            .bind(&hash)
            .execute(&state.db)
            .await?;
    }
    println!("Comptes de démonstration : 77 000 00 01 à 03, code 274913 (OTP affiché par l'API en développement).");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.first() == Some(&"openapi") {
        println!("{}", app::openapi().to_pretty_json()?);
        return Ok(());
    }
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let config = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    let state = AppState::new(db, config);
    match args.as_slice() {
        [] | ["serve"] => {}
        ["migrate"] => return Ok(()),
        ["create-admin", phone, name] => return create_staff(&state, "admin", phone, name).await,
        ["create-arbiter", phone, name] => return create_staff(&state, "arbiter", phone, name).await,
        ["seed-demo"] => return seed_demo(&state).await,
        _ => return Err(USAGE.into()),
    }

    let jobs_db = state.db.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = notifications::run_daily_jobs(&jobs_db, chrono::Utc::now().date_naive()).await {
                tracing::error!(error = %e.message, "rappels en échec");
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(&state.config.bind_addr).await?;
    tracing::info!(addr = %state.config.bind_addr, "API E-Tontine démarrée (paiements SIMULÉS)");
    axum::serve(listener, app::build(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
