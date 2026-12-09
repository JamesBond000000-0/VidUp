#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeCheckResult {
    Failed,
    Resume,
    Completed,
    Stopped,
}

pub fn evaluate_resume(
    status: u16,
    range_header: Option<&str>,
    content: Option<&str>,
    file_length: u64,
) -> (ResumeCheckResult, u64, Option<String>) {
    if status == 200 || status == 201 {
        if let Some(content) = content {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(content) {
                if let Some(id) = value.get("id").and_then(|v| v.as_str()) {
                    if !id.trim().is_empty() {
                        return (
                            ResumeCheckResult::Completed,
                            file_length,
                            Some(id.to_string()),
                        );
                    }
                }
            }
        }
        return (ResumeCheckResult::Failed, 0, None);
    }

    if status == 308 {
        let mut bytes_sent: u64 = 0;
        if let Some(range) = range_header {
            if !range.trim().is_empty() {
                let parts: Vec<&str> = range.split('-').collect();
                if parts.len() == 2 {
                    if let Ok(last) = parts[1].trim().parse::<i64>() {
                        if last >= 0 {
                            bytes_sent = last.saturating_add(1) as u64;
                        }
                    }
                }
            }
        }
        return (ResumeCheckResult::Resume, bytes_sent, None);
    }

    (ResumeCheckResult::Failed, 0, None)
}

pub struct SpikeUploadOutcome {
    pub video_id: String,
    pub bytes_sent: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum SpikeUploadError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unexpected status: {0}")]
    FailedStatus(u16),
    #[error("upload incomplete at end of file")]
    Incomplete,
}

pub async fn send_file_chunked(
    client: &reqwest::Client,
    session_uri: &str,
    path: &std::path::Path,
    bytes_per_sec: u64,
    chunk_size: usize,
) -> Result<SpikeUploadOutcome, SpikeUploadError> {
    use std::io::Read;

    if chunk_size == 0 {
        return Err(SpikeUploadError::Incomplete);
    }

    let mut file = std::fs::File::open(path)?;
    let total = file.metadata()?.len();
    if total == 0 {
        return Err(SpikeUploadError::Incomplete);
    }

    let start_time = std::time::Instant::now();
    let mut offset: u64 = 0;
    let mut buf = vec![0u8; chunk_size];

    loop {
        // Fill the buffer (or hit EOF) so short reads do not split a chunk.
        let mut filled: usize = 0;
        while filled < buf.len() {
            match file.read(&mut buf[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        if filled == 0 {
            break;
        }

        let start = offset;
        let end = offset + filled as u64 - 1;
        let content_range = format!("bytes {}-{}/{}", start, end, total);

        let response = client
            .put(session_uri)
            .header("Content-Range", content_range)
            .body(buf[..filled].to_vec())
            .send()
            .await?;

        let status = response.status().as_u16();
        offset += filled as u64;

        match status {
            200 | 201 => {
                let text = response.text().await?;
                let video_id = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(|s| s.to_string()))
                    .filter(|id| !id.trim().is_empty())
                    .ok_or(SpikeUploadError::Incomplete)?;
                return Ok(SpikeUploadOutcome {
                    video_id,
                    bytes_sent: offset,
                });
            }
            308 => {
                if offset >= total {
                    return Err(SpikeUploadError::Incomplete);
                }
                if bytes_per_sec > 0 {
                    let target =
                        std::time::Duration::from_secs_f64(offset as f64 / bytes_per_sec as f64);
                    let elapsed = start_time.elapsed();
                    if target > elapsed {
                        tokio::time::sleep(target - elapsed).await;
                    }
                }
            }
            _ => return Err(SpikeUploadError::FailedStatus(status)),
        }
    }

    Err(SpikeUploadError::Incomplete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect308_with_range_resumes_after_last_received_byte() {
        let (result, bytes_sent, video_id) =
            evaluate_resume(308, Some("bytes=0-999"), None, 5000);
        assert_eq!(result, ResumeCheckResult::Resume);
        assert_eq!(bytes_sent, 1000);
        assert_eq!(video_id, None);
    }

    #[test]
    fn redirect308_without_range_resumes_from_beginning() {
        let (result, bytes_sent, _) = evaluate_resume(308, None, None, 5000);
        assert_eq!(result, ResumeCheckResult::Resume);
        assert_eq!(bytes_sent, 0);
    }

    #[test]
    fn redirect308_with_malformed_range_resumes_from_beginning() {
        let (result, bytes_sent, _) = evaluate_resume(308, Some("garbage"), None, 5000);
        assert_eq!(result, ResumeCheckResult::Resume);
        assert_eq!(bytes_sent, 0);
    }

    #[test]
    fn ok200_with_video_resource_is_completed() {
        let (result, bytes_sent, video_id) =
            evaluate_resume(200, None, Some("{\"id\": \"abc123\"}"), 5000);
        assert_eq!(result, ResumeCheckResult::Completed);
        assert_eq!(bytes_sent, 5000);
        assert_eq!(video_id.as_deref(), Some("abc123"));
    }

    #[test]
    fn created201_with_video_resource_is_completed() {
        let (result, _, video_id) =
            evaluate_resume(201, None, Some("{\"id\": \"xyz789\"}"), 5000);
        assert_eq!(result, ResumeCheckResult::Completed);
        assert_eq!(video_id.as_deref(), Some("xyz789"));
    }

    #[test]
    fn ok200_without_video_id_is_failed() {
        let (result, _, video_id) = evaluate_resume(200, None, Some("{}"), 5000);
        assert_eq!(result, ResumeCheckResult::Failed);
        assert_eq!(video_id, None);
    }

    #[test]
    fn ok200_with_malformed_content_is_failed() {
        let (result, _, _) = evaluate_resume(200, None, Some("not json"), 5000);
        assert_eq!(result, ResumeCheckResult::Failed);
    }

    #[test]
    fn error_status_is_failed() {
        let (result, _, _) = evaluate_resume(404, None, Some("session gone"), 5000);
        assert_eq!(result, ResumeCheckResult::Failed);
    }

    #[tokio::test]
    async fn chunked_send_throttles_and_completes() {
        use wiremock::matchers::{header, method};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let total: usize = 3 * 1024 * 1024;
        Mock::given(method("PUT"))
            .and(header("Content-Range", "bytes 0-1048575/3145728"))
            .respond_with(ResponseTemplate::new(308))
            .mount(&server)
            .await;
        Mock::given(method("PUT"))
            .and(header("Content-Range", "bytes 1048576-2097151/3145728"))
            .respond_with(ResponseTemplate::new(308))
            .mount(&server)
            .await;
        Mock::given(method("PUT"))
            .and(header("Content-Range", "bytes 2097152-3145727/3145728"))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": "abc123"})))
            .mount(&server)
            .await;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dummy.bin");
        std::fs::write(&path, vec![7u8; total]).unwrap();

        let start = std::time::Instant::now();
        let outcome =
            send_file_chunked(&reqwest::Client::new(), &server.uri(), &path, 1024 * 1024, 1024 * 1024)
                .await
                .unwrap();
        let elapsed = start.elapsed();

        assert_eq!(outcome.video_id, "abc123");
        assert_eq!(outcome.bytes_sent, total as u64);
        // 1MiB/s × 3MiBでは2秒以上のスロットルが効く（下限のみを検証しフレークを避ける）
        assert!(elapsed >= std::time::Duration::from_millis(1800), "elapsed: {:?}", elapsed);
    }
}
