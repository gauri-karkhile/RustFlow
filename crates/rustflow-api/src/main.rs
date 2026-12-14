mod database;
mod handlers;
mod models;
mod queue;

use axum::{
    Router,
    routing::{get, patch, post},
};
use database::create_pool;
use handlers::jobs::{create_job, get_job, list_jobs, update_job_status};
use sqlx::PgPool;
use std::net::SocketAddr;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub redis: redis::Client,
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    // 1. Connect to PostgreSQL
    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    let db = create_pool(&database_url)
        .await
        .expect("Failed to connect to PostgreSQL");

    println!("Connected to PostgreSQL!");

    // 2. Run database migrations
    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Failed to run migrations");

    println!("Migrations completed!");

    // 3. Connect to Redis
    let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");

    let redis = redis::Client::open(redis_url).expect("Invalid Redis URL");

    let mut redis_connection = redis
        .get_multiplexed_async_connection()
        .await
        .expect("Redis connection failed");

    let _: String = redis::cmd("PING")
        .query_async(&mut redis_connection)
        .await
        .expect("Redis ping failed");

    println!("Connected to Redis!");

    // 4. Create application state
    let state = AppState { db, redis };

    // 5. Configure routes
    let app = Router::new()
        .route("/health", get(|| async { "RustFlow API is running!" }))
        .route("/api/v1/jobs", post(create_job).get(list_jobs))
        .route("/api/v1/jobs/{id}", get(get_job))
        .route("/api/v1/jobs/{id}/status", patch(update_job_status))
        .with_state(state);

    // 6. Start server
    let address = SocketAddr::from(([127, 0, 0, 1], 3000));

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("Failed to bind server");

    println!("RustFlow API running at http://127.0.0.1:3000");

    axum::serve(listener, app).await.expect("Server failed");
}
