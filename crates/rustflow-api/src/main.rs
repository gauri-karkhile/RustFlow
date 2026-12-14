mod database;
mod handlers;
mod models;

use axum::{routing::{get, post, patch}, Router};

use handlers::jobs::{
    create_job,
    get_job,
    list_jobs,
    update_job_status,
};
use sqlx::PgPool;
use std::net::SocketAddr;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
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

    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Database migration failed");

    println!("Database migrations completed!");

    let state = AppState { db };

    let app = Router::new()
    .route("/health", get(|| async { "RustFlow API is running" }))
    .route(
        "/api/v1/jobs",
        post(create_job).get(list_jobs),
    )
    .route(
        "/api/v1/jobs/{id}",
        get(get_job),
    )
    .route(
        "/api/v1/jobs/{id}/status",
        patch(update_job_status),
    )
    .with_state(state);

    let address = SocketAddr::from(([127, 0, 0, 1], 3000));

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("Failed to bind address");

    println!("RustFlow running at http://{}", address);

    axum::serve(listener, app)
        .await
        .expect("Server failed");
}