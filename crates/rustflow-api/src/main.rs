mod database;

use axum::{routing::get, Json, Router};
use serde::Serialize;
use sqlx::PgPool;
use std::net::SocketAddr;

#[derive(Clone)]
struct AppState {
    db: PgPool,
}

#[derive(Serialize)]
struct HealthResponse {
    status: String,
    service: String,
}

async fn health_check() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: "rustflow-api".to_string(),
    })
}

async fn database_check(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> Json<HealthResponse> {
    let result = sqlx::query("SELECT 1")
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => Json(HealthResponse {
            status: "connected".to_string(),
            service: "postgresql".to_string(),
        }),
        Err(_) => Json(HealthResponse {
            status: "disconnected".to_string(),
            service: "postgresql".to_string(),
        }),
    }
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set");

    let db = database::create_pool(&database_url)
        .await
        .expect("Database connection failed");

    println!("Connected to PostgreSQL!");

    let state = AppState { db };

    let app = Router::new()
        .route("/health", get(health_check))
        .route("/health/database", get(database_check))
        .with_state(state);

    let address = SocketAddr::from(([127, 0, 0, 1], 3000));

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("Failed to bind address");

    println!("RustFlow API running at http://{}", address);

    axum::serve(listener, app)
        .await
        .expect("Server failed");
}