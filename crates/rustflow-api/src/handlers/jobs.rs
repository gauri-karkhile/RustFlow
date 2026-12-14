use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::models::job::{CreateJobRequest, Job};
use crate::models::status::JobStatus;
use crate::queue::publisher::publish_job;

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
        "#,
    )
    .bind(request.job_type)
    .bind(request.payload)
    .bind(priority)
    .bind(max_attempts)
    .fetch_one(&state.db)
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    let stream_id = publish_job(&state.redis, job.id, &job.job_type)
        .await
        .map_err(|error| {
            eprintln!("Redis publishing failed: {}", error);

            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Job was saved, but publishing to Redis failed".to_string(),
            )
        })?;

    println!(
        "Job {} published to Redis with stream ID {}",
        job.id, stream_id
    );

    Ok((StatusCode::CREATED, Json(job)))
}

#[derive(Debug, Deserialize)]
pub struct Pagination {
    pub page: Option<i64>,
    pub limit: Option<i64>,
}

pub async fn list_jobs(
    State(state): State<AppState>,
    Query(params): Query<Pagination>,
) -> Result<Json<Vec<Job>>, (StatusCode, String)> {
    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(10).clamp(1, 100);

    let offset = (page - 1) * limit;

    let jobs = sqlx::query_as::<_, Job>(
        r#"
        SELECT
            id,
            job_type,
            payload,
            status,
            priority,
            attempts,
            max_attempts,
            scheduled_at,
            created_at
        FROM jobs
        ORDER BY created_at DESC
        LIMIT $1 OFFSET $2
        "#,
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    Ok(Json(jobs))
}

pub async fn get_job(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Job>, (StatusCode, String)> {
    let job = sqlx::query_as::<_, Job>(
        r#"
        SELECT
            id,
            job_type,
            payload,
            status,
            priority,
            attempts,
            max_attempts,
            scheduled_at,
            created_at
        FROM jobs
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    match job {
        Some(job) => Ok(Json(job)),
        None => Err((StatusCode::NOT_FOUND, "Job not found".to_string())),
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateJobStatus {
    pub status: JobStatus,
}

pub async fn update_job_status(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateJobStatus>,
) -> Result<Json<Job>, (StatusCode, String)> {
    let mut tx = state
        .db
        .begin()
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    let current_status =
        sqlx::query_scalar::<_, String>("SELECT status FROM jobs WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    let current_status =
        current_status.ok_or((StatusCode::NOT_FOUND, "Job not found".to_string()))?;

    let current: JobStatus = match current_status.as_str() {
        "PENDING" => JobStatus::Pending,
        "QUEUED" => JobStatus::Queued,
        "RUNNING" => JobStatus::Running,
        "COMPLETED" => JobStatus::Completed,
        "FAILED" => JobStatus::Failed,
        "CANCELLED" => JobStatus::Cancelled,
        _ => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unknown job status".to_string(),
            ));
        }
    };

    if !current.can_transition_to(&request.status) {
        return Err((
            StatusCode::CONFLICT,
            format!(
                "Invalid transition from {} to {}",
                current.as_str(),
                request.status.as_str()
            ),
        ));
    }

    let job = sqlx::query_as::<_, Job>(
        r#"
        UPDATE jobs
        SET status = $1, updated_at = NOW()
        WHERE id = $2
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
        "#,
    )
    .bind(request.status.as_str())
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    tx.commit()
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    Ok(Json(job))
}
