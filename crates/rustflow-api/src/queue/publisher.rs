use uuid::Uuid;

pub const JOB_STREAM: &str = "rustflow:jobs";

pub async fn publish_job(
    client: &redis::Client,
    job_id: Uuid,
    job_type: &str,
) -> Result<String, redis::RedisError> {
    let mut connection = client.get_multiplexed_async_connection().await?;

    let stream_id: String = redis::cmd("XADD")
        .arg(JOB_STREAM)
        .arg("*")
        .arg("job_id")
        .arg(job_id.to_string())
        .arg("job_type")
        .arg(job_type)
        .query_async(&mut connection)
        .await?;

    Ok(stream_id)
}
