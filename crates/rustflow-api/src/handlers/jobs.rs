use axum::{
    extract::State,
    http::StatusCode,
    Json,
};

use crate::models::job::{CreateJobRequest, Job};
use crate::AppState;

pub async fn create_job(
    State(state): State<AppState>,
    Json(request): Json<CreateJobRequest>,
) -> Result<(StatusCode, Json<Job>), (StatusCode, String)> {

    if request.job_type.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Job type cannot be empty".to_string(),
        ));
    }

    let max_attempts = request.max_attempts.unwrap_or(3);

    if !(1..=10).contains(&max_attempts) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Max attempts must be between 1 and 10".to_string(),
        ));
    }

    let priority = request.priority.unwrap_or(0);

    let job = sqlx::query_as::<_, Job>(
        r#"
        INSERT INTO jobs (
            job_type,
            payload,
            priority,
            max_attempts
        )
        VALUES ($1, $2, $3, $4)
        RETURNING
            id,
            job_type,
            payload,
            status,
            priority,
            attempts,
            max_attempts,
            scheduled_at,
            created_at
        "#
    )
    .bind(request.job_type)
    .bind(request.payload)
    .bind(priority)
    .bind(max_attempts)
    .fetch_one(&state.db)
    .await
    .map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            error.to_string(),
        )
    })?;

    Ok((StatusCode::CREATED, Json(job)))
}
