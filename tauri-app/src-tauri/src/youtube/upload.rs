//! Upload session initiation, resume-position query, and the
//! chunked resumable sender.
//!
//! Ports `VidUp.Youtube/VideoUploadService/YoutubeVideoUploadService.cs`
//! (`requestNewUploadAsync` session initiation,
//! `getResumePositionAsync` resume query, and the `UploadAsync`
//! body-send loop adapted to per-chunk PUTs) and
//! `VidUp.Youtube/VideoUploadService/ResumePositionEvaluator.cs` (the
//! Phase 0 spike's `evaluate_resume` port, migrated here with its
//! tests; Task 9 deleted `upload_spike.rs` once the evaluator tests
//! passed from this home and the real sender landed). The
//! initiation and resume-query calls used `HttpHelper.StandardClient`
//! in C#, so both go through [`TokenService::build_authenticated_request`]
//! (bound to the shared standard client); chunk PUTs use the upload
//! client (infinite timeout, no redirects).
//!
//! Binding semantics / documented deviations from C#:
//!
//! - **Initiation request:** `POST {UPLOAD_VIDEOS_ENDPOINT}` with
//!   `part=snippet,status&uploadType=resumable`, JSON body built by
//!   [`initiation_request`] from [`UploadSessionView`]: snippet
//!   `title`/`description`/`tags` (the domain `Vec`, empty when no
//!   tags — C# mapped a null `Tags` to an empty array),
//!   `defaultAudioLanguage`/`defaultLanguage` with every `-` replaced
//!   by `_` (`null` stays `null`), `categoryId` numeric or `null`;
//!   status `privacyStatus` is the visibility name lowercased and
//!   `publishAt` is present only when a publish time is set, formatted
//!   `yyyy-MM-ddTHH:mm:ss.ffffzzz` (4-digit fraction, system-local
//!   offset for that wall time). Headers: `Slug` (see
//!   [`sanitize_slug_for_path`]), `X-Upload-Content-Length`,
//!   `X-Upload-Content-Type` with the caller-supplied MIME type, and
//!   `Content-Type: application/json`. A success response's `Location`
//!   header value is the resumable session URI, returned to the
//!   caller — the engine (Task 10) persists it immediately, before
//!   the first chunk PUT (deviation 6); this service does not persist.
//! - **Slug:** the file-name component of the upload path, keeping
//!   every char in `0x20..=0x7E` and tab, replacing each other char
//!   with `_` (deviation: supplementary-plane characters yield one
//!   `_` per Rust `char`, where C# iterating UTF-16 code units yielded
//!   two).
//! - **Resume query:** an empty PUT to the session URI with
//!   `Content-Range: bytes */{file_length}` (C#'s
//!   `GetStreamContentContentRangeOnly`), classified by
//!   [`evaluate_resume`]: 308 → [`ResumeOutcome::Resume`] with the
//!   byte offset after the last received byte, 200/201 with a video
//!   `id` → [`ResumeOutcome::Completed`] carrying the video id.
//! - **Retries (both calls, C# loop shape):** at most 3 sends (tries
//!   1–3); a failed try `n < 3` waits 5 s (cancellable) before try
//!   `n+1`; after the third failure the exhausted record is added
//!   (ERR0029 initiation / ERR0022 resume). Per-attempt failures are
//!   classified by typed error (deviation 1 pattern): auth
//!   (`Auth`/`ApiResponse` from the token fetch) records ERR0030 /
//!   ERR0025 and retries; HTTP error responses record ERR0031 /
//!   ERR0026 and retry, except a quota body (`quotaExceeded`) which
//!   fails immediately with no exhausted record; every other failure
//!   (transport, parse — including a token-endpoint parse failure,
//!   which C# wrapped into an `AuthenticationException`, and a
//!   missing `Location` header, which C# threw on) records ERR0032
//!   on initiation and retries, while on the resume query generic
//!   failures add **no** per-attempt record: their messages
//!   accumulate into the errors builder that ERR0022 embeds. A
//!   200/201 resume response without a video id takes the HTTP path
//!   (ERR0026) exactly like C#'s `HttpStatusException` throw from the
//!   `Failed` evaluation.
//! - **Chunked sender ([`send_chunks`], plan deviation 5):**
//!   sequential 1 MiB PUTs with `Content-Range` on every chunk;
//!   per-chunk 308 resync via [`evaluate_resume`]; 200/201 without
//!   an id resolves through the resume query. Body-send record
//!   codes mirror C#: auth ERR0023, HTTP ERR0024, generic ERR0027,
//!   timeout ERR0021, exhausted ERR0021, resume INF0017; quota
//!   fails immediately. Full semantics and the remaining
//!   deviations (single-query no-id resolution, no-progress 308
//!   budget, fail-fast local IO, server-confirmed stopped offset)
//!   are documented on [`send_chunks`]. Pre-send throttling is
//!   [`Throttle`](super::throttle::Throttle)'s 3-second window.
//! - **Cancellation** (before a try, during the retry wait, while
//!   fetching a token, sending, or reading) returns
//!   [`UploadFailureKind::Stopped`] with the records accumulated so
//!   far and no record for the cancelled try — C#'s `stoppedAsync`
//!   added none either (its upload-status side effect is the
//!   caller's, driven by the failure kind).
//! - **Failure representation:** [`UploadFailure`] carries the
//!   `StatusInformation` records in the order C# added them to the
//!   upload, plus the terminal kind; the engine appends the records
//!   and sets the upload status from the kind.
//! - **URLs** are built with reqwest query encoding (documented
//!   deviation from C#'s unencoded interpolation): the decoded query
//!   pairs match C#'s (`part=snippet,status`, `uploadType=resumable`).
//! - **`publishAt` wall-time resolution:** an ambiguous local wall
//!   time (fall-back) uses the earliest occurrence; a nonexistent
//!   wall time (spring-forward gap) steps forward minute-by-minute
//!   to the first valid local time, mirroring
//!   `domain::quarter_hour`'s resolution rules.

use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Local, LocalResult, NaiveDateTime, TimeZone, Timelike};
use reqwest::header::{
    AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HeaderValue, LOCATION, RANGE,
};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::domain::{StatusInformation, StatusInformationType, Upload, Visibility};
use crate::youtube::error::{HttpStatusError, YoutubeError};
use crate::youtube::throttle::Throttle;
use crate::youtube::playlists::build_get_url;
use crate::youtube::token_cache::TokenService;

/// Production initiation endpoint (C# `videoUploadEndpoint`).
pub const UPLOAD_VIDEOS_ENDPOINT: &str = "https://www.googleapis.com/upload/youtube/v3/videos";

/// Delay between retry attempts (C# `Task.Delay(TimeSpan.FromSeconds(5))`).
pub const RETRY_DELAY: Duration = Duration::from_secs(5);

const INITIATION_MESSAGE: &str = "Could not request new upload.";
const RESUME_MESSAGE: &str = "Could not get resume position.";

/// Classification of a resume-position answer, ported from C#
/// `ResumeCheckResult` (`ResumePositionEvaluator.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeCheckResult {
    Failed,
    Resume,
    Completed,
    Stopped,
}

/// Port of `ResumePositionEvaluator.Evaluate`, migrated from the
/// Phase 0 spike (`upload_spike.rs::evaluate_resume`) with its exact
/// semantics: 200/201 with a non-blank JSON `id` is `Completed` at
/// `file_length` bytes; 308 is `Resume` at last-received-byte + 1
/// parsed from the second `-`-separated `Range` field (a missing or
/// malformed range resumes at 0; a negative last byte also resumes
/// at 0 — the spike's guard, where C# produced a negative offset);
/// anything else is `Failed`.
pub fn evaluate_resume(
    status: u16,
    range_header: Option<&str>,
    content: Option<&str>,
    file_length: u64,
) -> (ResumeCheckResult, u64, Option<String>) {
    if status == 200 || status == 201 {
        if let Some(content) = content
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(content)
            && let Some(id) = value.get("id").and_then(|v| v.as_str())
            && !id.trim().is_empty()
        {
            return (
                ResumeCheckResult::Completed,
                file_length,
                Some(id.to_string()),
            );
        }
        return (ResumeCheckResult::Failed, 0, None);
    }

    if status == 308 {
        let mut bytes_sent: u64 = 0;
        if let Some(range) = range_header
            && !range.trim().is_empty()
        {
            let parts: Vec<&str> = range.split('-').collect();
            if parts.len() == 2
                && let Ok(last) = parts[1].trim().parse::<i64>()
                && last >= 0
            {
                bytes_sent = last.saturating_add(1) as u64;
            }
        }
        return (ResumeCheckResult::Resume, bytes_sent, None);
    }

    (ResumeCheckResult::Failed, 0, None)
}

/// Successful outcome of [`query_resume_position`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeOutcome {
    /// The server already has the whole file; carries the video id.
    Completed { video_id: String },
    /// Upload incomplete; resume sending at this byte offset.
    Resume { bytes_sent: u64 },
}

/// Terminal kind of an [`UploadFailure`]: the upload is marked
/// `Failed` (C#'s `UplStatus.Failed` sets) or `Stopped` (C#'s
/// `stoppedAsync`) by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadFailureKind {
    Failed,
    Stopped,
}

/// A failed initiation/query, mirroring C#'s record-then-return flow:
/// `records` are the `StatusInformation`s to append to the upload, in
/// the order C# added them; `kind` is the terminal outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadFailure {
    pub records: Vec<StatusInformation>,
    pub kind: UploadFailureKind,
}

impl UploadFailure {
    fn failed(records: Vec<StatusInformation>) -> Self {
        Self {
            records,
            kind: UploadFailureKind::Failed,
        }
    }

    fn stopped(records: Vec<StatusInformation>) -> Self {
        Self {
            records,
            kind: UploadFailureKind::Stopped,
        }
    }
}

/// The upload fields session initiation reads (the C# `Upload`
/// properties `requestNewUploadAsync` consumed). Account identity,
/// refresh token, and credentials travel separately, exactly like
/// the other query services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadSessionView {
    pub title: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category_id: Option<i32>,
    pub visibility: Visibility,
    pub publish_at: Option<NaiveDateTime>,
    pub file_path: String,
}

impl UploadSessionView {
    /// Builds the view from a domain [`Upload`] (the engine's path).
    pub fn from_upload(upload: &Upload) -> Self {
        Self {
            title: upload.title.clone(),
            description: upload.description.clone(),
            tags: upload.tags.clone(),
            video_language: upload.video_language.clone(),
            description_language: upload.description_language.clone(),
            category_id: upload.category_id,
            visibility: upload.visibility,
            publish_at: upload.publish_at,
            file_path: upload.file_path.clone(),
        }
    }
}

/// Initiation request body, porting `YoutubeVideoPostRequest*` under
/// `VideoUploadService/Data/` (field order mirrors the C# DTOs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubeVideoPostRequest {
    #[serde(rename = "snippet")]
    pub snippet: YoutubeVideoPostRequestSnippet,
    #[serde(rename = "status")]
    pub status: YoutubeVideoPostRequestStatus,
}

/// The video resource returned by a completed resumable upload
/// (`YoutubeVideoPostResponse`); consumed by the evaluator/sender.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct YoutubeVideoPostResponse {
    #[serde(rename = "id")]
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubeVideoPostRequestSnippet {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
    #[serde(rename = "tags")]
    pub tags: Vec<String>,
    #[serde(rename = "defaultAudioLanguage")]
    pub video_language: Option<String>,
    #[serde(rename = "defaultLanguage")]
    pub description_language: Option<String>,
    #[serde(rename = "categoryId")]
    pub category_id: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubeVideoPostRequestStatus {
    /// Omitted entirely when absent (C#'s `ShouldSerializePublishAt`).
    #[serde(rename = "publishAt", skip_serializing_if = "Option::is_none")]
    pub publish_at: Option<String>,
    #[serde(rename = "privacyStatus")]
    pub privacy_status: String,
}

/// C# `Language.Name.Replace('-', '_')`: every `-` becomes `_`; a
/// missing language stays `null`.
fn underscore_language(language: &Option<String>) -> Option<String> {
    language.as_ref().map(|name| name.replace('-', "_"))
}

/// Resolves a naive wall time in the system local zone: unambiguous
/// as itself, ambiguous (fall-back) to the earliest occurrence,
/// nonexistent (spring-forward gap) stepped forward minute-by-minute
/// to the first valid wall time. See the module docs.
fn resolve_local(wall_time: NaiveDateTime) -> Option<DateTime<Local>> {
    let mut cursor = wall_time;
    for _ in 0..2 * 24 * 60 {
        match Local.from_local_datetime(&cursor) {
            LocalResult::Single(dt) => return Some(dt),
            LocalResult::Ambiguous(first, _) => return Some(first),
            LocalResult::None => cursor += chrono::Duration::minutes(1),
        }
    }
    None
}

/// Formats `publish_at` the way C# `ToString("yyyy-MM-ddTHH:mm:ss.ffffzzz")`
/// did: wall time, a 4-digit fraction, and the system local offset
/// for that wall time (`+HH:MM`).
fn format_publish_at(wall_time: NaiveDateTime) -> String {
    match resolve_local(wall_time) {
        Some(dt) => format!(
            "{}.{:04}{}",
            dt.format("%Y-%m-%dT%H:%M:%S"),
            dt.nanosecond() / 100_000,
            dt.format("%:z")
        ),
        // Unreachable in real zones (no valid local time within 48h);
        // keep the wall fields and the current local offset.
        None => format!(
            "{}.{:04}{}",
            wall_time.format("%Y-%m-%dT%H:%M:%S"),
            wall_time.nanosecond() / 100_000,
            Local::now().format("%:z")
        ),
    }
}

/// Builds the initiation DTO from the view (C# `requestNewUploadAsync`
/// lines building `YoutubeVideoPostRequest`).
pub(crate) fn initiation_request(view: &UploadSessionView) -> YoutubeVideoPostRequest {
    YoutubeVideoPostRequest {
        snippet: YoutubeVideoPostRequestSnippet {
            title: view.title.clone(),
            description: view.description.clone(),
            tags: view.tags.clone(),
            video_language: underscore_language(&view.video_language),
            description_language: underscore_language(&view.description_language),
            category_id: view.category_id,
        },
        status: YoutubeVideoPostRequestStatus {
            publish_at: view.publish_at.map(format_publish_at),
            privacy_status: view.visibility.name().to_lowercase(),
        },
    }
}

/// C# slug filter: keep chars in `0x20..=0x7E` and tab, replace every
/// other char with `_`.
pub(crate) fn sanitize_slug(file_name: &str) -> String {
    file_name
        .chars()
        .map(|c| {
            if (' '..='~').contains(&c) || c == '\t' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The `Slug` header value for an upload path: the sanitized
/// file-name component (C# `Path.GetFileName(upload.FilePath)`); a
/// path with no file-name component sanitizes whole.
pub(crate) fn sanitize_slug_for_path(file_path: &str) -> String {
    let file_name = Path::new(file_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_path.to_string());
    sanitize_slug(&file_name)
}

/// The no-exception `StatusInformation` C# created via
/// `StatusInformationCreator.Create(code, message)` (type `Other`,
/// message verbatim) — used for the exhausted records.
fn plain_status_information(code: &str, message: String) -> StatusInformation {
    StatusInformation {
        date_time: Local::now().naive_local(),
        code: code.to_string(),
        message,
        status_information_type: StatusInformationType::Other,
    }
}

/// One try's classified failure, mirroring the C# catch arms in order:
/// authentication, HTTP status, cancellation, generic.
enum AttemptError {
    Auth(YoutubeError),
    Http(HttpStatusError),
    Generic(YoutubeError),
    Stopped,
}

fn classify(error: YoutubeError) -> AttemptError {
    match error {
        YoutubeError::Cancelled => AttemptError::Stopped,
        YoutubeError::Auth { .. } | YoutubeError::ApiResponse(_) => AttemptError::Auth(error),
        YoutubeError::Http(http) => AttemptError::Http(http),
        other => AttemptError::Generic(other),
    }
}

fn header_value(value: &str) -> Result<HeaderValue, AttemptError> {
    HeaderValue::try_from(value).map_err(|e| {
        AttemptError::Generic(YoutubeError::Parse(format!(
            "Invalid upload header value: {e}"
        )))
    })
}

/// A response with the headers the upload flows need captured before
/// the body is consumed (the shared authenticated-request helper
/// discards headers and treats non-2xx as errors, neither of which
/// works for 308/`Location` handling).
struct RawResponse {
    status: u16,
    reason: String,
    range: Option<String>,
    location: Option<String>,
    body: String,
}

fn header_string(
    headers: &reqwest::header::HeaderMap,
    name: reqwest::header::HeaderName,
) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

/// Sanitizes a reqwest transport failure for persistence: reqwest's
/// `Display` embeds the request URL ("error sending request for url
/// (...)"), and for chunk/resume PUTs that URL is the resumable
/// session URI (secret-bearing). Persisted `StatusInformation`
/// messages must never contain it, so only a URL-free category
/// derived from the error kind is kept.
fn sanitize_transport_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "request timed out".to_string()
    } else if error.is_connect() {
        "connection failed".to_string()
    } else if error.is_request() {
        "request failed".to_string()
    } else if error.is_body() {
        "reading response body failed".to_string()
    } else if error.is_redirect() {
        "redirect failed".to_string()
    } else if error.is_status() {
        "HTTP status error".to_string()
    } else if error.is_decode() {
        "decoding response failed".to_string()
    } else {
        "transport error".to_string()
    }
}

async fn execute_raw(
    builder: reqwest::RequestBuilder,
    cancel: &CancellationToken,
) -> Result<RawResponse, YoutubeError> {
    let send = builder.send();
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
        result = send => result,
    }
    .map_err(|e| YoutubeError::Transport(sanitize_transport_error(&e)))?;

    let status = response.status();
    let headers = response.headers();
    let range = header_string(headers, RANGE);
    let location = header_string(headers, LOCATION);
    let reason = status.canonical_reason().unwrap_or_default().to_string();

    let body = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
        result = response.text() => result,
    }
    .map_err(|e| YoutubeError::Transport(sanitize_transport_error(&e)))?;

    Ok(RawResponse {
        status: status.as_u16(),
        reason,
        range,
        location,
        body,
    })
}

/// The cancellable 5-second retry wait; `true` when cancelled.
async fn retry_wait(delay: Duration, cancel: &CancellationToken) -> bool {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => true,
        _ = tokio::time::sleep(delay) => false,
    }
}

/// One initiation try: build the authenticated POST with the slug /
/// content-length / content-type headers and return the `Location`
/// session URI on a 2xx response.
#[allow(clippy::too_many_arguments)]
async fn initiate_attempt(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    view: &UploadSessionView,
    body: &str,
    file_length: u64,
    mime: &str,
    endpoint: &str,
    cancel: &CancellationToken,
) -> Result<String, AttemptError> {
    let url = build_get_url(
        endpoint,
        &[("part", "snippet,status"), ("uploadType", "resumable")],
    )
    .map_err(classify)?;
    let builder = token_service
        .build_authenticated_request(
            reqwest::Method::POST,
            url,
            account_id,
            refresh_token,
            credentials,
            cancel.clone(),
        )
        .await
        .map_err(classify)?;

    let slug_header = header_value(&sanitize_slug_for_path(&view.file_path))?;
    let length_header = header_value(&file_length.to_string())?;
    let mime_header = header_value(mime)?;
    let builder = builder
        .header(CONTENT_TYPE, "application/json")
        .header("Slug", slug_header)
        .header("X-Upload-Content-Length", length_header)
        .header("X-Upload-Content-Type", mime_header)
        .body(body.to_string());

    let response = execute_raw(builder, cancel).await.map_err(classify)?;
    if !(200..300).contains(&response.status) {
        return Err(AttemptError::Http(HttpStatusError::new(
            response.status,
            response.reason,
            Some(response.body),
        )));
    }
    match response.location {
        Some(location) => Ok(location),
        None => Err(AttemptError::Generic(YoutubeError::Parse(
            "Initiation response contained no Location header.".to_string(),
        ))),
    }
}

/// Requests a new resumable upload session for `view` and returns the
/// session URI from the response `Location` header. `file_length` is
/// the upload file's length and `mime` its MIME type (the caller
/// resolves both; C# read the length from the file and mapped the
/// type from the path). The caller must persist the returned URI
/// immediately, before the first chunk PUT (deviation 6).
///
/// Retries mirror C# `requestNewUploadAsync`: at most 3 sends with
/// 5-second cancellable waits between them; auth records ERR0030,
/// HTTP records ERR0031 (quota fails immediately), generic failures
/// record ERR0032, exhaustion records ERR0029, and cancellation
/// yields [`UploadFailureKind::Stopped`] with the records so far. See
/// the module docs.
#[allow(clippy::too_many_arguments)]
pub async fn initiate_session(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    view: &UploadSessionView,
    file_length: u64,
    mime: &str,
    cancel: CancellationToken,
) -> Result<String, UploadFailure> {
    initiate_session_with_endpoint(
        token_service,
        account_id,
        refresh_token,
        credentials,
        view,
        file_length,
        mime,
        UPLOAD_VIDEOS_ENDPOINT,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn initiate_session_with_endpoint(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    view: &UploadSessionView,
    file_length: u64,
    mime: &str,
    endpoint: &str,
    cancel: CancellationToken,
) -> Result<String, UploadFailure> {
    initiate_session_impl(
        token_service,
        account_id,
        refresh_token,
        credentials,
        view,
        file_length,
        mime,
        endpoint,
        RETRY_DELAY,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn initiate_session_impl(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    view: &UploadSessionView,
    file_length: u64,
    mime: &str,
    endpoint: &str,
    retry_delay: Duration,
    cancel: CancellationToken,
) -> Result<String, UploadFailure> {
    // C# serialized the DTO once, before the retry loop. A failure
    // here is unreachable for plain string/number fields; it is
    // recorded as a single generic ERR0032 (documented deviation).
    let body = match serde_json::to_string(&initiation_request(view)) {
        Ok(body) => body,
        Err(e) => {
            return Err(UploadFailure::failed(vec![
                YoutubeError::Parse(e.to_string())
                    .to_status_information("ERR0032", INITIATION_MESSAGE),
            ]));
        }
    };

    let mut records: Vec<StatusInformation> = Vec::new();
    let mut request_try: u32 = 1;
    let mut error = false;
    loop {
        if error {
            if request_try > 3 {
                records.push(plain_status_information(
                    "ERR0029",
                    "Requesting new upload failed 3 times.".to_string(),
                ));
                return Err(UploadFailure::failed(records));
            }
            if retry_wait(retry_delay, &cancel).await {
                return Err(UploadFailure::stopped(records));
            }
        }
        if cancel.is_cancelled() {
            return Err(UploadFailure::stopped(records));
        }

        match initiate_attempt(
            token_service,
            account_id,
            refresh_token,
            credentials,
            view,
            &body,
            file_length,
            mime,
            endpoint,
            &cancel,
        )
        .await
        {
            Ok(uri) => return Ok(uri),
            Err(AttemptError::Stopped) => return Err(UploadFailure::stopped(records)),
            Err(AttemptError::Auth(e)) => {
                records.push(e.to_status_information("ERR0030", INITIATION_MESSAGE));
                error = true;
                request_try += 1;
            }
            Err(AttemptError::Http(http)) => {
                let quota = http.is_quota();
                records.push(
                    YoutubeError::Http(http).to_status_information("ERR0031", INITIATION_MESSAGE),
                );
                if quota {
                    return Err(UploadFailure::failed(records));
                }
                error = true;
                request_try += 1;
            }
            Err(AttemptError::Generic(e)) => {
                records.push(e.to_status_information("ERR0032", INITIATION_MESSAGE));
                error = true;
                request_try += 1;
            }
        }
    }
}

/// One resume-query try: the empty `Content-Range: bytes */{len}` PUT,
/// classified by [`evaluate_resume`]. A `Failed` evaluation becomes
/// the HTTP error C# threw, so the caller's ERR0026/quota arm applies.
#[allow(clippy::too_many_arguments)]
async fn query_attempt(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    session_uri: &str,
    file_length: u64,
    cancel: &CancellationToken,
) -> Result<ResumeOutcome, AttemptError> {
    let url = reqwest::Url::parse(session_uri).map_err(|e| {
        AttemptError::Generic(YoutubeError::Parse(format!(
            "Invalid resumable session URI: {e}"
        )))
    })?;
    let builder = token_service
        .build_authenticated_request(
            reqwest::Method::PUT,
            url,
            account_id,
            refresh_token,
            credentials,
            cancel.clone(),
        )
        .await
        .map_err(classify)?;
    let builder = builder
        .header("Content-Range", format!("bytes */{file_length}"))
        .body(Vec::<u8>::new());

    let response = execute_raw(builder, cancel).await.map_err(classify)?;
    let (result, bytes_sent, video_id) = evaluate_resume(
        response.status,
        response.range.as_deref(),
        Some(&response.body),
        file_length,
    );
    match result {
        ResumeCheckResult::Completed => Ok(ResumeOutcome::Completed {
            video_id: video_id.unwrap_or_default(),
        }),
        ResumeCheckResult::Resume => Ok(ResumeOutcome::Resume { bytes_sent }),
        // The evaluator never returns Stopped; C# threw an
        // HttpStatusException for every Failed evaluation.
        ResumeCheckResult::Failed | ResumeCheckResult::Stopped => Err(AttemptError::Http(
            HttpStatusError::new(response.status, response.reason, Some(response.body)),
        )),
    }
}

/// Queries the resumable session at `session_uri` for how many bytes
/// the server already holds (`Content-Range: bytes */{file_length}`).
/// Returns [`ResumeOutcome::Completed`] with the video id when the
/// server already has the whole file, or [`ResumeOutcome::Resume`]
/// with the byte offset to resume from.
///
/// Retries mirror C# `getResumePositionAsync`: at most 3 sends with
/// 5-second cancellable waits between them; auth records ERR0025,
/// HTTP records ERR0026 (quota fails immediately), generic failures
/// only accumulate into the ERR0022 builder text, exhaustion records
/// ERR0022, and cancellation yields [`UploadFailureKind::Stopped`]
/// with the records so far. See the module docs.
#[allow(clippy::too_many_arguments)]
pub async fn query_resume_position(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    session_uri: &str,
    file_length: u64,
    cancel: CancellationToken,
) -> Result<ResumeOutcome, UploadFailure> {
    query_resume_position_impl(
        token_service,
        account_id,
        refresh_token,
        credentials,
        session_uri,
        file_length,
        RETRY_DELAY,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn query_resume_position_impl(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    session_uri: &str,
    file_length: u64,
    retry_delay: Duration,
    cancel: CancellationToken,
) -> Result<ResumeOutcome, UploadFailure> {
    let mut records: Vec<StatusInformation> = Vec::new();
    // C#'s StringBuilder: only generic catches append to it (auth and
    // HTTP record instead); the Resume-without-range append is
    // discarded with the immediate return, so it has no counterpart.
    let mut errors = String::new();
    let mut request_try: u32 = 1;
    let mut error = false;
    loop {
        if error {
            if request_try > 3 {
                records.push(plain_status_information(
                    "ERR0022",
                    format!("Getting resume position failed 3 times. Errors: {errors}."),
                ));
                return Err(UploadFailure::failed(records));
            }
            if retry_wait(retry_delay, &cancel).await {
                return Err(UploadFailure::stopped(records));
            }
        }
        if cancel.is_cancelled() {
            return Err(UploadFailure::stopped(records));
        }

        match query_attempt(
            token_service,
            account_id,
            refresh_token,
            credentials,
            session_uri,
            file_length,
            &cancel,
        )
        .await
        {
            Ok(outcome) => return Ok(outcome),
            Err(AttemptError::Stopped) => return Err(UploadFailure::stopped(records)),
            Err(AttemptError::Auth(e)) => {
                records.push(e.to_status_information("ERR0025", RESUME_MESSAGE));
                error = true;
                request_try += 1;
            }
            Err(AttemptError::Http(http)) => {
                let quota = http.is_quota();
                records.push(
                    YoutubeError::Http(http).to_status_information("ERR0026", RESUME_MESSAGE),
                );
                if quota {
                    return Err(UploadFailure::failed(records));
                }
                error = true;
                request_try += 1;
            }
            Err(AttemptError::Generic(e)) => {
                // Windows `StringBuilder.AppendLine` terminator.
                errors.push_str(&format!(
                    "YoutubeVideoUploadService.getResumePositionAsync: \
                     Getting upload index failed: {e}.\r\n"
                ));
                error = true;
                request_try += 1;
            }
        }
    }
}

/// Sequential chunk size for [`send_chunks`] (1 MiB).
pub const CHUNK_SIZE: u64 = 1024 * 1024;

/// C# `UploadResult` (`UploadResult.cs`): terminal upload outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UploadResult {
    FailedWithoutDataSent,
    FailedWithDataSent,
    StoppedWithoutDataSent,
    StoppedWithDataSent,
    Finished,
}

/// Port of C# `getResult`: the `WithDataSent` variants require
/// `final_bytes - initial_bytes > 1 MiB` strictly; `stopped`
/// selects the stopped variants. A final behind the initial
/// saturates to a zero delta (documented deviation from C#'s
/// signed subtraction, which could only go negative through a
/// stream-position regression).
pub fn get_result(initial_bytes: u64, final_bytes: u64, stopped: bool) -> UploadResult {
    if final_bytes.saturating_sub(initial_bytes) > CHUNK_SIZE {
        if stopped {
            UploadResult::StoppedWithDataSent
        } else {
            UploadResult::FailedWithDataSent
        }
    } else if stopped {
        UploadResult::StoppedWithoutDataSent
    } else {
        UploadResult::FailedWithoutDataSent
    }
}

/// Successful/terminal outcome of [`send_chunks`]: the engine
/// appends `records` to the upload and applies `result` (mirroring
/// how C# added records and returned `UploadResult` from
/// `UploadAsync`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendOutcome {
    pub result: UploadResult,
    pub video_id: Option<String>,
    /// Last server-confirmed byte offset (total when finished).
    pub bytes_sent: u64,
    pub records: Vec<StatusInformation>,
}

fn send_outcome(
    result: UploadResult,
    video_id: Option<String>,
    bytes_sent: u64,
    records: Vec<StatusInformation>,
) -> SendOutcome {
    SendOutcome {
        result,
        video_id,
        bytes_sent,
        records,
    }
}

/// C# `ToString("N0")`: digit groups of three separated by commas.
fn format_grouped(value: u64) -> String {
    let digits = value.to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in bytes.iter().enumerate() {
        if index > 0 && (bytes.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(*digit as char);
    }
    out
}

/// One chunk PUT attempt, classified like the C# body-send catch
/// arms (`UploadAsync` :310-382) plus the chunked-strategy
/// outcomes (308 resync, completed, no-id).
enum ChunkAttempt {
    Completed(String),
    /// Server-confirmed resume offset from a 308 answer.
    Resume(u64),
    /// 200/201 without a readable video id (C# BUG-17 path).
    NoId,
    Auth(YoutubeError),
    Http(HttpStatusError),
    /// Transport timeout (C# `TaskCanceledException` wrapping a
    /// `TimeoutException`): ERR0021, distinct from user cancellation.
    Timeout,
    Generic(YoutubeError),
    Stopped,
}

fn map_attempt_error(error: AttemptError) -> ChunkAttempt {
    match error {
        AttemptError::Auth(e) => ChunkAttempt::Auth(e),
        AttemptError::Http(http) => ChunkAttempt::Http(http),
        AttemptError::Generic(e) => ChunkAttempt::Generic(e),
        AttemptError::Stopped => ChunkAttempt::Stopped,
    }
}

/// Sends one chunk (or the finalizing empty PUT) on the upload
/// client. The token fetch is the only standard-client step; the
/// PUT itself mirrors C# `UploadClient` (infinite timeout, no
/// redirects — 308 must reach the caller).
#[allow(clippy::too_many_arguments)]
async fn chunk_attempt(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    session_url: &reqwest::Url,
    content_range: &str,
    body: Vec<u8>,
    file_length: u64,
    cancel: &CancellationToken,
) -> ChunkAttempt {
    let access_token = match token_service
        .ensure_access_token(account_id, refresh_token, credentials, cancel.clone())
        .await
    {
        Ok(token) => token,
        Err(e) => return map_attempt_error(classify(e)),
    };
    let bearer = match TokenService::bearer_header(&access_token) {
        Ok(value) => value,
        Err(e) => return ChunkAttempt::Generic(e),
    };
    let content_length = body.len();
    let builder = token_service
        .upload_client()
        .request(reqwest::Method::PUT, session_url.clone())
        .header(AUTHORIZATION, bearer)
        .header("Content-Range", content_range)
        .header(CONTENT_LENGTH, content_length.to_string())
        .body(body);

    let send = builder.send();
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => return ChunkAttempt::Stopped,
        result = send => result,
    };
    let response = match response {
        Ok(response) => response,
        Err(e) if e.is_timeout() => return ChunkAttempt::Timeout,
        Err(e) => {
            return ChunkAttempt::Generic(YoutubeError::Transport(sanitize_transport_error(&e)));
        }
    };

    let status = response.status();
    let headers = response.headers();
    let range = header_string(headers, RANGE);
    let reason = status.canonical_reason().unwrap_or_default().to_string();
    let text = tokio::select! {
        biased;
        _ = cancel.cancelled() => return ChunkAttempt::Stopped,
        result = response.text() => result,
    };
    let text = match text {
        Ok(text) => text,
        Err(e) if e.is_timeout() => return ChunkAttempt::Timeout,
        Err(e) => {
            return ChunkAttempt::Generic(YoutubeError::Transport(sanitize_transport_error(&e)));
        }
    };

    match status.as_u16() {
        308 => {
            let (_, bytes_sent, _) =
                evaluate_resume(308, range.as_deref(), Some(&text), file_length);
            ChunkAttempt::Resume(bytes_sent.min(file_length))
        }
        200 | 201 => {
            let (result, _, video_id) =
                evaluate_resume(status.as_u16(), None, Some(&text), file_length);
            match result {
                ResumeCheckResult::Completed => {
                    ChunkAttempt::Completed(video_id.unwrap_or_default())
                }
                _ => ChunkAttempt::NoId,
            }
        }
        other => ChunkAttempt::Http(HttpStatusError::new(
            other,
            reason,
            Some(text),
        )),
    }
}

async fn read_chunk(
    file: &mut tokio::fs::File,
    offset: u64,
    length: usize,
) -> Result<Vec<u8>, String> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    file.seek(std::io::SeekFrom::Start(offset))
        .await
        .map_err(|e| format!("seek to {offset} failed: {e}"))?;
    let mut buffer = vec![0u8; length];
    file.read_exact(&mut buffer)
        .await
        .map_err(|e| format!("read at {offset} failed: {e}"))?;
    Ok(buffer)
}

/// Sends the file at `file_path` to the resumable session
/// `session_uri` in sequential 1 MiB PUTs, starting at
/// `initial_bytes_sent`, and returns the terminal
/// [`SendOutcome`]. `file_length` is the total file size (always
/// known, so every chunk PUT carries `Content-Range`).
/// `on_progress` is invoked per chunk with the server-confirmed
/// offset, corrected by the `Range` header on a 308 resync.
///
/// Binding chunked strategy (plan deviation 5): every chunk PUT
/// carries `Content-Range: bytes {start}-{end}/{total}` and
/// `Content-Length` = chunk length (the C# single-PUT
/// no-header-at-offset-0 special case does not apply). A 308
/// resyncs the offset via [`evaluate_resume`] (Range end + 1;
/// no/invalid Range resumes at 0 per the evaluator). 200/201 with
/// a video id completes; 200/201 without an id resolves through
/// the resume query ([`query_resume_position`]) and continues or
/// finishes accordingly. Any other status, an auth failure, a
/// timeout, or a transport failure consumes the retry budget
/// (3 tries per server position, 5 s cancellable waits, budget
/// reset when the server position changes, quota fails
/// immediately) and resolves through the resume query with an
/// INF0017 record, mirroring the C# retry loop. Before any
/// offset reaches `file_length` the finalizing empty
/// `bytes */{file_length}` PUT is sent. The pre-send
/// [`Throttle`] check runs before every data chunk; cancellation
/// is honoured between chunks and during every wait.
///
/// Documented deviations from the C# single-PUT loop: the 200/201
/// no-id resume is resolved by one query and continued without
/// C#'s extra 5 s wait + second query; a 308 that makes no
/// progress counts against the retry budget instead of looping
/// forever; local file open/read failures fail fast with a
/// generic ERR0027 record (the engine pre-checks existence,
/// C# ERR0020); the stopped `bytes_sent` is the last
/// server-confirmed offset rather than C#'s stream position.
#[allow(clippy::too_many_arguments)]
pub async fn send_chunks(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    session_uri: &str,
    file_path: &Path,
    file_length: u64,
    initial_bytes_sent: u64,
    throttle: &Throttle,
    cancel: CancellationToken,
    on_progress: &mut (dyn FnMut(u64) + Send),
) -> SendOutcome {
    send_chunks_impl(
        token_service,
        account_id,
        refresh_token,
        credentials,
        session_uri,
        file_path,
        file_length,
        initial_bytes_sent,
        throttle,
        RETRY_DELAY,
        cancel,
        on_progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn send_chunks_impl(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    session_uri: &str,
    file_path: &Path,
    file_length: u64,
    initial_bytes_sent: u64,
    throttle: &Throttle,
    retry_delay: Duration,
    cancel: CancellationToken,
    on_progress: &mut (dyn FnMut(u64) + Send),
) -> SendOutcome {
    let mut file = match tokio::fs::File::open(file_path).await {
        Ok(file) => file,
        Err(e) => {
            let error = YoutubeError::Transport(format!("open {} failed: {e}", file_path.display()));
            return send_outcome(
                get_result(initial_bytes_sent, initial_bytes_sent, false),
                None,
                initial_bytes_sent,
                vec![error.to_status_information(
                    "ERR0027",
                    &format!(
                        "Upload failed with resume position {} try 1, current position {}.",
                        format_grouped(initial_bytes_sent),
                        format_grouped(initial_bytes_sent)
                    ),
                )],
            );
        }
    };

    let session_url = match reqwest::Url::parse(session_uri) {
        Ok(url) => url,
        Err(e) => {
            let error = YoutubeError::Parse(format!("Invalid resumable session URI: {e}"));
            return send_outcome(
                get_result(initial_bytes_sent, initial_bytes_sent, false),
                None,
                initial_bytes_sent,
                vec![error.to_status_information(
                    "ERR0027",
                    &format!(
                        "Upload failed with resume position {} try 1, current position {}.",
                        format_grouped(initial_bytes_sent),
                        format_grouped(initial_bytes_sent)
                    ),
                )],
            );
        }
    };

    let mut records: Vec<StatusInformation> = Vec::new();
    let mut offset = initial_bytes_sent;
    let mut last_position = initial_bytes_sent;
    let mut upload_try: u32 = 1;
    let mut error = false;

    loop {
        if error {
            if upload_try > 3 {
                records.push(plain_status_information(
                    "ERR0021",
                    format!(
                        "Upload not successful after 3 tries for resume position {last_position}."
                    ),
                ));
                return send_outcome(
                    get_result(initial_bytes_sent, offset, false),
                    None,
                    offset,
                    records,
                );
            }
            error = false;
            if retry_wait(retry_delay, &cancel).await {
                return send_outcome(
                    get_result(initial_bytes_sent, offset, true),
                    None,
                    offset,
                    records,
                );
            }
            match query_resume_position_impl(
                token_service,
                account_id,
                refresh_token,
                credentials,
                session_uri,
                file_length,
                retry_delay,
                cancel.clone(),
            )
            .await
            {
                Ok(ResumeOutcome::Completed { video_id }) => {
                    on_progress(file_length);
                    return send_outcome(
                        UploadResult::Finished,
                        Some(video_id),
                        file_length,
                        records,
                    );
                }
                Ok(ResumeOutcome::Resume { bytes_sent }) => {
                    offset = bytes_sent.min(file_length);
                    if offset != last_position {
                        upload_try = 1;
                        last_position = offset;
                    }
                    records.push(plain_status_information(
                        "INF0017",
                        format!(
                            "Resumed upload on position {} try {}.",
                            format_grouped(offset),
                            upload_try
                        ),
                    ));
                    on_progress(offset);
                }
                Err(failure) => {
                    let stopped = failure.kind == UploadFailureKind::Stopped;
                    records.extend(failure.records);
                    return send_outcome(
                        get_result(initial_bytes_sent, offset, stopped),
                        None,
                        offset,
                        records,
                    );
                }
            }
        }

        if cancel.is_cancelled() {
            return send_outcome(
                get_result(initial_bytes_sent, offset, true),
                None,
                offset,
                records,
            );
        }

        let finalizing = offset >= file_length;
        let chunk_start = offset.min(file_length);
        let (content_range, body) = if finalizing {
            (format!("bytes */{file_length}"), Vec::new())
        } else {
            if throttle.wait_before_send(&cancel).await.is_err() {
                return send_outcome(
                    get_result(initial_bytes_sent, offset, true),
                    None,
                    offset,
                    records,
                );
            }
            let chunk_length = (file_length - offset).min(CHUNK_SIZE) as usize;
            let body = match read_chunk(&mut file, offset, chunk_length).await {
                Ok(body) => body,
                Err(message) => {
                    records.push(
                        YoutubeError::Transport(message).to_status_information(
                            "ERR0027",
                            &format!(
                                "Upload failed with resume position {} try {}, current position {}.",
                                format_grouped(last_position),
                                upload_try,
                                format_grouped(offset)
                            ),
                        ),
                    );
                    return send_outcome(
                        get_result(initial_bytes_sent, offset, false),
                        None,
                        offset,
                        records,
                    );
                }
            };
            throttle.record(body.len() as u64);
            let chunk_end = offset + body.len() as u64 - 1;
            (
                format!("bytes {offset}-{chunk_end}/{file_length}"),
                body,
            )
        };

        match chunk_attempt(
            token_service,
            account_id,
            refresh_token,
            credentials,
            &session_url,
            &content_range,
            body,
            file_length,
            &cancel,
        )
        .await
        {
            ChunkAttempt::Completed(video_id) => {
                on_progress(file_length);
                return send_outcome(
                    UploadResult::Finished,
                    Some(video_id),
                    file_length,
                    records,
                );
            }
            ChunkAttempt::Resume(server_offset) => {
                let progressed = server_offset > chunk_start;
                offset = server_offset;
                if offset != last_position {
                    upload_try = 1;
                    last_position = offset;
                }
                on_progress(offset);
                if !progressed {
                    // A 308 acknowledging nothing new must not loop
                    // forever: count it against the retry budget.
                    upload_try += 1;
                    if upload_try > 3 {
                        records.push(plain_status_information(
                            "ERR0021",
                            format!(
                                "Upload not successful after 3 tries for resume position {last_position}."
                            ),
                        ));
                        return send_outcome(
                            get_result(initial_bytes_sent, offset, false),
                            None,
                            offset,
                            records,
                        );
                    }
                }
            }
            ChunkAttempt::NoId => {
                match query_resume_position_impl(
                    token_service,
                    account_id,
                    refresh_token,
                    credentials,
                    session_uri,
                    file_length,
                    retry_delay,
                    cancel.clone(),
                )
                .await
                {
                    Ok(ResumeOutcome::Completed { video_id }) => {
                        on_progress(file_length);
                        return send_outcome(
                            UploadResult::Finished,
                            Some(video_id),
                            file_length,
                            records,
                        );
                    }
                    Ok(ResumeOutcome::Resume { bytes_sent }) => {
                        records.push(plain_status_information(
                            "ERR0027",
                            format!(
                                "Upload response contained no video id, resume position {} try {}.",
                                format_grouped(chunk_start),
                                upload_try
                            ),
                        ));
                        offset = bytes_sent.min(file_length);
                        if offset != last_position {
                            upload_try = 1;
                            last_position = offset;
                        } else {
                            upload_try += 1;
                            if upload_try > 3 {
                                records.push(plain_status_information(
                                    "ERR0021",
                                    format!(
                                        "Upload not successful after 3 tries for resume position {last_position}."
                                    ),
                                ));
                                return send_outcome(
                                    get_result(initial_bytes_sent, offset, false),
                                    None,
                                    offset,
                                    records,
                                );
                            }
                        }
                        records.push(plain_status_information(
                            "INF0017",
                            format!(
                                "Resumed upload on position {} try {}.",
                                format_grouped(offset),
                                upload_try
                            ),
                        ));
                        on_progress(offset);
                    }
                    Err(failure) => {
                        let stopped = failure.kind == UploadFailureKind::Stopped;
                        records.extend(failure.records);
                        return send_outcome(
                            get_result(initial_bytes_sent, offset, stopped),
                            None,
                            offset,
                            records,
                        );
                    }
                }
            }
            ChunkAttempt::Auth(e) => {
                records.push(e.to_status_information("ERR0023", "Could not upload."));
                error = true;
                upload_try += 1;
            }
            ChunkAttempt::Http(http) => {
                let quota = http.is_quota();
                records.push(YoutubeError::Http(http).to_status_information(
                    "ERR0024",
                    &format!(
                        "Upload failed with resume position {last_position} try {upload_try}, current position {offset}."
                    ),
                ));
                if quota {
                    return send_outcome(
                        get_result(initial_bytes_sent, offset, false),
                        None,
                        offset,
                        records,
                    );
                }
                error = true;
                upload_try += 1;
            }
            ChunkAttempt::Timeout => {
                records.push(plain_status_information(
                    "ERR0021",
                    format!(
                        "Timeout on upload resume position {last_position} try {upload_try}, current position {offset}."
                    ),
                ));
                error = true;
                upload_try += 1;
            }
            ChunkAttempt::Generic(e) => {
                records.push(e.to_status_information(
                    "ERR0027",
                    &format!(
                        "Upload failed with resume position {} try {}, current position {}.",
                        format_grouped(last_position),
                        upload_try,
                        format_grouped(offset)
                    ),
                ));
                error = true;
                upload_try += 1;
            }
            ChunkAttempt::Stopped => {
                return send_outcome(
                    get_result(initial_bytes_sent, offset, true),
                    None,
                    offset,
                    records,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Visibility;
    use chrono::{NaiveDate, NaiveDateTime, TimeZone};
    use std::sync::Arc;
    use std::time::Duration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    const ACCOUNT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const CREDS: (&str, &str) = ("test-client-id", "test-client-secret");
    const UPLOAD_PATH: &str = "/upload/youtube/v3/videos";
    const SESSION_PATH: &str = "/upload-session/abc123";
    const QUOTA_BODY: &str = "{\"error\":{\"message\":\"quotaExceeded\"}}";
    const LOCATION: &str = "https://upload.example.test/session/abc123";

    fn account_id() -> Uuid {
        Uuid::parse_str(ACCOUNT).unwrap()
    }

    fn wall() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 7, 1)
            .unwrap()
            .and_hms_opt(10, 30, 0)
            .unwrap()
    }

    fn sample_view() -> UploadSessionView {
        UploadSessionView {
            title: "My Title".to_string(),
            description: Some("My Description".to_string()),
            tags: vec!["tag1".to_string(), "has space".to_string()],
            video_language: Some("de-CH".to_string()),
            description_language: Some("en-US".to_string()),
            category_id: Some(24),
            visibility: Visibility::Unlisted,
            publish_at: Some(wall()),
            file_path: r"C:\Videos\日本語ファイル.mkv".to_string(),
        }
    }

    async fn token_server() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.upload-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        server
    }

    async fn failing_token_server() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(401).set_body_string("bad credentials"))
            .mount(&server)
            .await;
        server
    }

    fn token_service(server: &MockServer) -> TokenService {
        TokenService::with_token_endpoint(format!("{}/token", server.uri()))
    }

    fn upload_endpoint(server: &MockServer) -> String {
        format!("{}{UPLOAD_PATH}", server.uri())
    }

    fn session_uri(server: &MockServer) -> String {
        format!("{}{SESSION_PATH}", server.uri())
    }

    async fn requests_to(server: &MockServer, request_path: &str) -> Vec<Request> {
        server
            .received_requests()
            .await
            .expect("wiremock received requests")
            .into_iter()
            .filter(|request| request.url.path() == request_path)
            .collect()
    }

    fn header_value(request: &Request, name: &str) -> Option<String> {
        request
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    fn query_param_value(request: &Request, key: &str) -> Option<String> {
        request
            .url
            .query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    }

    fn body_json(request: &Request) -> serde_json::Value {
        serde_json::from_slice(&request.body).expect("request body must be JSON")
    }

    fn record_codes(failure: &UploadFailure) -> Vec<String> {
        failure
            .records
            .iter()
            .map(|record| record.code.clone())
            .collect()
    }

    fn assert_publish_at(value: &str, wall_time: NaiveDateTime) {
        let parsed = chrono::DateTime::parse_from_rfc3339(value)
            .unwrap_or_else(|e| panic!("publishAt must be RFC3339: {value} ({e})"));
        assert_eq!(parsed.naive_local(), wall_time, "{value}");
        assert!(
            value.starts_with("2026-07-01T10:30:00.0000"),
            "publishAt must carry the wall time with 4-digit fraction: {value}"
        );
        let expected_offset = match chrono::Local.from_local_datetime(&wall_time) {
            chrono::LocalResult::Single(dt) => dt.format("%:z").to_string(),
            chrono::LocalResult::Ambiguous(first, _) => first.format("%:z").to_string(),
            chrono::LocalResult::None => panic!("test wall time must resolve locally"),
        };
        assert!(
            value.ends_with(&expected_offset),
            "publishAt {value} must end with the system local offset {expected_offset}"
        );
    }

    // --- Migrated ResumePositionEvaluator tests (from upload_spike.rs) ---

    #[test]
    fn redirect308_with_range_resumes_after_last_received_byte() {
        let (result, bytes_sent, video_id) = evaluate_resume(308, Some("bytes=0-999"), None, 5000);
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
        let (result, _, video_id) = evaluate_resume(201, None, Some("{\"id\": \"xyz789\"}"), 5000);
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

    // --- Slug sanitizer ---

    #[test]
    fn slug_keeps_printable_ascii_and_tab_replaces_rest_per_char() {
        // \x7f and \x01 are outside 0x20..=0x7E; each non-ASCII char
        // (incl. the supplementary-plane emoji) becomes one '_'.
        let input = "ab cd\te~f\u{7f}\u{1}g\u{65e5}\u{e9}\u{1f600}h.mp4";
        assert_eq!(sanitize_slug(input), "ab cd\te~f__g___h.mp4");
    }

    #[test]
    fn slug_for_path_uses_file_name_component() {
        // 7 Japanese chars -> 7 underscores; extension kept.
        assert_eq!(
            sanitize_slug_for_path(r"C:\Videos\日本語ファイル.mkv"),
            "_______.mkv"
        );
        assert_eq!(
            sanitize_slug_for_path("/home/user/my video (2024).mp4"),
            "my video (2024).mp4"
        );
    }

    // --- Initiation DTO shape ---

    #[test]
    fn initiation_dto_underscores_languages_nulls_category_and_privacy() {
        let mut view = sample_view();
        view.description = None;
        view.description_language = None;
        view.visibility = Visibility::Private;
        view.publish_at = None;

        let value = serde_json::to_value(initiation_request(&view)).unwrap();

        assert_eq!(value["snippet"]["title"], "My Title");
        assert_eq!(value["snippet"]["description"], serde_json::Value::Null);
        assert_eq!(
            value["snippet"]["tags"],
            serde_json::json!(["tag1", "has space"])
        );
        assert_eq!(value["snippet"]["defaultAudioLanguage"], "de_CH");
        assert_eq!(value["snippet"]["defaultLanguage"], serde_json::Value::Null);
        assert!(value["snippet"]["categoryId"].is_number());
        assert_eq!(value["snippet"]["categoryId"], 24);
        assert_eq!(value["status"]["privacyStatus"], "private");
        assert!(value["status"].get("publishAt").is_none());
    }

    #[test]
    fn initiation_dto_publish_at_present_and_null_category_languages() {
        let mut view = sample_view();
        view.video_language = None;
        view.category_id = None;
        view.visibility = Visibility::Public;
        view.tags = Vec::new();

        let value = serde_json::to_value(initiation_request(&view)).unwrap();

        assert_eq!(value["snippet"]["tags"], serde_json::json!([]));
        assert_eq!(
            value["snippet"]["defaultAudioLanguage"],
            serde_json::Value::Null
        );
        assert_eq!(value["snippet"]["defaultLanguage"], "en_US");
        assert_eq!(value["snippet"]["categoryId"], serde_json::Value::Null);
        assert_eq!(value["status"]["privacyStatus"], "public");
        let publish_at = value["status"]["publishAt"]
            .as_str()
            .expect("publishAt must be present");
        assert_publish_at(publish_at, wall());
    }

    #[test]
    fn format_publish_at_uses_wall_time_and_local_offset() {
        let text = format_publish_at(wall());
        assert_publish_at(&text, wall());
    }

    // --- Initiation wiremock ---

    #[tokio::test]
    async fn initiate_success_posts_dto_headers_and_returns_location() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(200).insert_header("location", LOCATION))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let uri = initiate_session_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/x-matroska",
            &upload_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(uri, LOCATION);
        let requests = requests_to(&server, UPLOAD_PATH).await;
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.method, wiremock::http::Method::POST);
        assert_eq!(
            query_param_value(request, "part").as_deref(),
            Some("snippet,status")
        );
        assert_eq!(
            query_param_value(request, "uploadType").as_deref(),
            Some("resumable")
        );
        assert_eq!(
            header_value(request, "slug").as_deref(),
            Some("_______.mkv")
        );
        assert_eq!(
            header_value(request, "x-upload-content-length").as_deref(),
            Some("12345")
        );
        assert_eq!(
            header_value(request, "x-upload-content-type").as_deref(),
            Some("video/x-matroska")
        );
        assert_eq!(
            header_value(request, "content-type").as_deref(),
            Some("application/json")
        );
        assert_eq!(
            header_value(request, "authorization").as_deref(),
            Some("Bearer ya29.upload-token")
        );

        let body = body_json(request);
        assert_eq!(body["snippet"]["title"], "My Title");
        assert_eq!(body["snippet"]["description"], "My Description");
        assert_eq!(
            body["snippet"]["tags"],
            serde_json::json!(["tag1", "has space"])
        );
        assert_eq!(body["snippet"]["defaultAudioLanguage"], "de_CH");
        assert_eq!(body["snippet"]["defaultLanguage"], "en_US");
        assert_eq!(body["snippet"]["categoryId"], 24);
        assert_eq!(body["status"]["privacyStatus"], "unlisted");
        assert_publish_at(body["status"]["publishAt"].as_str().unwrap(), wall());
    }

    #[tokio::test]
    async fn initiate_success_without_publish_at_omits_publish_at_and_nulls() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(200).insert_header("location", LOCATION))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let mut view = sample_view();
        view.publish_at = None;
        view.category_id = None;
        view.video_language = None;
        view.description_language = None;
        view.visibility = Visibility::Public;

        let uri = initiate_session_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &view,
            999,
            "video/mp4",
            &upload_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(uri, LOCATION);
        let requests = requests_to(&server, UPLOAD_PATH).await;
        assert_eq!(requests.len(), 1);
        let body = body_json(&requests[0]);
        assert!(body["status"].get("publishAt").is_none());
        assert_eq!(body["status"]["privacyStatus"], "public");
        assert_eq!(body["snippet"]["categoryId"], serde_json::Value::Null);
        assert_eq!(
            body["snippet"]["defaultAudioLanguage"],
            serde_json::Value::Null
        );
        assert_eq!(body["snippet"]["defaultLanguage"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn initiate_quota_403_immediate_fail_one_attempt() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(403).set_body_string(QUOTA_BODY))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = initiate_session_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/mp4",
            &upload_endpoint(&server),
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(record_codes(&failure), vec!["ERR0031".to_string()]);
        assert!(
            failure.records[0].is_quota_error(),
            "{}",
            failure.records[0].message
        );
        assert_eq!(requests_to(&server, UPLOAD_PATH).await.len(), 1);
    }

    #[tokio::test]
    async fn initiate_500_retries_3_then_err0029() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = initiate_session_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/mp4",
            &upload_endpoint(&server),
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(
            record_codes(&failure),
            vec![
                "ERR0031".to_string(),
                "ERR0031".to_string(),
                "ERR0031".to_string(),
                "ERR0029".to_string()
            ]
        );
        assert_eq!(
            failure.records[3].message,
            "Requesting new upload failed 3 times."
        );
        assert!(failure.records[3].is_other_error());
        assert_eq!(requests_to(&server, UPLOAD_PATH).await.len(), 3);
    }

    #[tokio::test]
    async fn initiate_auth_failure_retries_then_err0029() {
        let server = failing_token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(200).insert_header("location", LOCATION))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = initiate_session_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/mp4",
            &upload_endpoint(&server),
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(
            record_codes(&failure),
            vec![
                "ERR0030".to_string(),
                "ERR0030".to_string(),
                "ERR0030".to_string(),
                "ERR0029".to_string()
            ]
        );
        assert!(
            failure.records[0].is_authentication_error(),
            "{}",
            failure.records[0].message
        );
        assert_eq!(requests_to(&server, UPLOAD_PATH).await.len(), 0);
        assert_eq!(requests_to(&server, "/token").await.len(), 3);
    }

    #[tokio::test]
    async fn initiate_missing_location_generic_retries_then_err0029() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = initiate_session_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/mp4",
            &upload_endpoint(&server),
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(
            record_codes(&failure),
            vec![
                "ERR0032".to_string(),
                "ERR0032".to_string(),
                "ERR0032".to_string(),
                "ERR0029".to_string()
            ]
        );
        assert_eq!(requests_to(&server, UPLOAD_PATH).await.len(), 3);
    }

    #[tokio::test]
    async fn initiate_transport_generic_retries_then_err0029() {
        let server = token_server().await;
        let service = token_service(&server);

        let failure = initiate_session_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/mp4",
            "http://127.0.0.1:1/upload/youtube/v3/videos",
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(
            record_codes(&failure),
            vec![
                "ERR0032".to_string(),
                "ERR0032".to_string(),
                "ERR0032".to_string(),
                "ERR0029".to_string()
            ]
        );
    }

    #[tokio::test]
    async fn initiate_cancelled_before_start_stopped_no_records_no_http() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(200).insert_header("location", LOCATION))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let failure = initiate_session_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &sample_view(),
            12_345,
            "video/mp4",
            &upload_endpoint(&server),
            Duration::from_millis(1),
            cancel,
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Stopped);
        assert!(failure.records.is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn initiate_cancel_during_retry_wait_stopped_with_prior_record() {
        let server = token_server().await;
        Mock::given(method("POST"))
            .and(path(UPLOAD_PATH))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        let service = Arc::new(token_service(&server));
        let endpoint = upload_endpoint(&server);
        let cancel = CancellationToken::new();
        let spawned_cancel = cancel.clone();

        let handle = tokio::spawn(async move {
            initiate_session_impl(
                &service,
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                &sample_view(),
                12_345,
                "video/mp4",
                &endpoint,
                Duration::from_secs(30),
                spawned_cancel,
            )
            .await
        });

        // Wait until the first attempt has hit the server, then cancel
        // while the task sits in the (30s) retry wait. The poll bound
        // is 10 s (raised from 200 x 10 ms = 2 s, which flaked under
        // load).
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while requests_to(&server, UPLOAD_PATH).await.len() != 1
            && std::time::Instant::now() < deadline
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(requests_to(&server, UPLOAD_PATH).await.len(), 1);
        cancel.cancel();

        let failure = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("cancelled retry wait must return promptly")
            .expect("spawned task must not panic")
            .unwrap_err();
        assert_eq!(failure.kind, UploadFailureKind::Stopped);
        assert_eq!(record_codes(&failure), vec!["ERR0031".to_string()]);
        assert_eq!(requests_to(&server, UPLOAD_PATH).await.len(), 1);
    }

    // --- Resume query wiremock ---

    #[tokio::test]
    async fn query_308_range_resumes_at_1000() {
        let server = token_server().await;
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .respond_with(ResponseTemplate::new(308).insert_header("range", "bytes=0-999"))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let outcome = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            5000,
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome, ResumeOutcome::Resume { bytes_sent: 1000 });
        let requests = requests_to(&server, SESSION_PATH).await;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, wiremock::http::Method::PUT);
        assert_eq!(
            header_value(&requests[0], "content-range").as_deref(),
            Some("bytes */5000")
        );
        assert!(requests[0].body.is_empty());
        assert_eq!(
            header_value(&requests[0], "authorization").as_deref(),
            Some("Bearer ya29.upload-token")
        );
    }

    #[tokio::test]
    async fn query_200_with_id_is_completed() {
        let server = token_server().await;
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "vid123"})),
            )
            .mount(&server)
            .await;
        let service = token_service(&server);

        let outcome = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            5000,
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(
            outcome,
            ResumeOutcome::Completed {
                video_id: "vid123".to_string()
            }
        );
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 1);
    }

    #[tokio::test]
    async fn query_200_without_id_retries_then_err0022() {
        let server = token_server().await;
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            5000,
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(
            record_codes(&failure),
            vec![
                "ERR0026".to_string(),
                "ERR0026".to_string(),
                "ERR0026".to_string(),
                "ERR0022".to_string()
            ]
        );
        // HTTP attempts never touch the errors builder, so it is empty.
        assert_eq!(
            failure.records[3].message,
            "Getting resume position failed 3 times. Errors: ."
        );
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 3);
    }

    #[tokio::test]
    async fn query_quota_immediate_fail_one_attempt() {
        let server = token_server().await;
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .respond_with(ResponseTemplate::new(403).set_body_string(QUOTA_BODY))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            5000,
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(record_codes(&failure), vec!["ERR0026".to_string()]);
        assert!(
            failure.records[0].is_quota_error(),
            "{}",
            failure.records[0].message
        );
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 1);
    }

    #[tokio::test]
    async fn query_auth_failure_retries_then_err0022() {
        let server = failing_token_server().await;
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .respond_with(ResponseTemplate::new(308))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let failure = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            5000,
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        assert_eq!(
            record_codes(&failure),
            vec![
                "ERR0025".to_string(),
                "ERR0025".to_string(),
                "ERR0025".to_string(),
                "ERR0022".to_string()
            ]
        );
        assert!(
            failure.records[0].is_authentication_error(),
            "{}",
            failure.records[0].message
        );
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 0);
        assert_eq!(requests_to(&server, "/token").await.len(), 3);
    }

    #[tokio::test]
    async fn query_generic_transport_only_err0022_with_builder_lines() {
        let server = token_server().await;
        let service = token_service(&server);

        let failure = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            "http://127.0.0.1:1/upload-session/abc123",
            5000,
            Duration::from_millis(1),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Failed);
        // Generic resume failures add no per-attempt record; the three
        // exception messages land in the ERR0022 errors builder instead.
        assert_eq!(record_codes(&failure), vec!["ERR0022".to_string()]);
        let message = &failure.records[0].message;
        assert!(
            message.starts_with("Getting resume position failed 3 times. Errors: "),
            "{message}"
        );
        assert_eq!(
            message.matches("Getting upload index failed:").count(),
            3,
            "{message}"
        );
    }

    #[tokio::test]
    async fn query_cancelled_before_start_stopped_no_records_no_http() {
        let server = token_server().await;
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .respond_with(ResponseTemplate::new(308))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let failure = query_resume_position_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            5000,
            Duration::from_millis(1),
            cancel,
        )
        .await
        .unwrap_err();

        assert_eq!(failure.kind, UploadFailureKind::Stopped);
        assert!(failure.records.is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    // --- Chunked sender (Task 9) ---

    const MIB: u64 = 1024 * 1024;

    fn unlimited_throttle() -> crate::youtube::throttle::Throttle {
        crate::youtube::throttle::Throttle::new(std::sync::Arc::new(
            std::sync::atomic::AtomicU64::new(0),
        ))
    }

    fn record_codes_of(outcome: &SendOutcome) -> Vec<String> {
        outcome
            .records
            .iter()
            .map(|record| record.code.clone())
            .collect()
    }

    fn temp_file(total: usize) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.bin");
        std::fs::write(&path, vec![7u8; total]).unwrap();
        (dir, path)
    }

    async fn mount_range(server: &MockServer, range: &str, response: ResponseTemplate) {
        Mock::given(method("PUT"))
            .and(path(SESSION_PATH))
            .and(header("content-range", range))
            .respond_with(response)
            .mount(server)
            .await;
    }

    fn progress_collector() -> (
        std::sync::Arc<std::sync::Mutex<Vec<u64>>>,
        impl FnMut(u64),
    ) {
        let progress = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let cloned = std::sync::Arc::clone(&progress);
        (
            progress,
            move |bytes_sent: u64| cloned.lock().unwrap().push(bytes_sent),
        )
    }

    #[test]
    fn get_result_delta_rule_strictly_greater_than_1mib() {
        assert_eq!(get_result(0, 0, false), UploadResult::FailedWithoutDataSent);
        assert_eq!(get_result(0, MIB, false), UploadResult::FailedWithoutDataSent);
        assert_eq!(get_result(0, MIB + 1, false), UploadResult::FailedWithDataSent);
        assert_eq!(get_result(0, 0, true), UploadResult::StoppedWithoutDataSent);
        assert_eq!(get_result(0, MIB, true), UploadResult::StoppedWithoutDataSent);
        assert_eq!(get_result(0, MIB + 1, true), UploadResult::StoppedWithDataSent);
        // Final behind initial saturates to the without-data variants.
        assert_eq!(
            get_result(5 * MIB, 4 * MIB, true),
            UploadResult::StoppedWithoutDataSent
        );
        assert_eq!(
            get_result(5 * MIB, 4 * MIB, false),
            UploadResult::FailedWithoutDataSent
        );
    }

    #[tokio::test]
    async fn send_happy_path_three_chunks_308s_then_complete() {
        let server = token_server().await;
        let total = 3 * MIB;
        mount_range(
            &server,
            "bytes 0-1048575/3145728",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1048575"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1048576-2097151/3145728",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-2097151"),
        )
        .await;
        mount_range(
            &server,
            "bytes 2097152-3145727/3145728",
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({"id": "vid-happy"})),
        )
        .await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(total as usize);
        let throttle = unlimited_throttle();
        let (progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            total,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::Finished);
        assert_eq!(outcome.video_id.as_deref(), Some("vid-happy"));
        assert_eq!(outcome.bytes_sent, total);
        assert!(outcome.records.is_empty(), "{:?}", outcome.records);
        assert_eq!(*progress.lock().unwrap(), vec![MIB, 2 * MIB, total]);
        let requests = requests_to(&server, SESSION_PATH).await;
        assert_eq!(requests.len(), 3);
        let ranges: Vec<Option<String>> = requests
            .iter()
            .map(|r| header_value(r, "content-range"))
            .collect();
        assert_eq!(
            ranges,
            vec![
                Some("bytes 0-1048575/3145728".to_string()),
                Some("bytes 1048576-2097151/3145728".to_string()),
                Some("bytes 2097152-3145727/3145728".to_string()),
            ]
        );
        for request in &requests {
            assert_eq!(
                header_value(request, "content-length").as_deref(),
                Some("1048576")
            );
            assert_eq!(request.body.len() as u64, MIB);
            assert_eq!(
                header_value(request, "authorization").as_deref(),
                Some("Bearer ya29.upload-token")
            );
        }
    }

    #[tokio::test]
    async fn send_partial_chunk_resync_next_put_starts_at_range_end_plus_one() {
        let server = token_server().await;
        let total = 2 * MIB;
        mount_range(
            &server,
            "bytes 0-1048575/2097152",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-999"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1000-1049575/2097152",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1049575"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1049576-2097151/2097152",
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({"id": "vid-partial"})),
        )
        .await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(total as usize);
        let throttle = unlimited_throttle();
        let (progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            total,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::Finished);
        assert_eq!(outcome.video_id.as_deref(), Some("vid-partial"));
        assert_eq!(
            *progress.lock().unwrap(),
            vec![1000, 1049576, total],
            "progress must be corrected by the server Range on resync"
        );
        let requests = requests_to(&server, SESSION_PATH).await;
        let ranges: Vec<Option<String>> = requests
            .iter()
            .map(|r| header_value(r, "content-range"))
            .collect();
        assert_eq!(
            ranges,
            vec![
                Some("bytes 0-1048575/2097152".to_string()),
                Some("bytes 1000-1049575/2097152".to_string()),
                Some("bytes 1049576-2097151/2097152".to_string()),
            ]
        );
        assert_eq!(
            header_value(&requests[1], "content-length").as_deref(),
            Some("1048576")
        );
        assert!(requests[1].body.starts_with(&[7u8; 16]));
    }

    #[tokio::test]
    async fn send_ok200_without_id_queries_resume_then_completes() {
        let server = token_server().await;
        let total = 2 * MIB;
        mount_range(
            &server,
            "bytes 0-1048575/2097152",
            ResponseTemplate::new(200).set_body_string("{}"),
        )
        .await;
        mount_range(
            &server,
            "bytes */2097152",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1048575"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1048576-2097151/2097152",
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({"id": "vid-resumed"})),
        )
        .await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(total as usize);
        let throttle = unlimited_throttle();
        let (progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            total,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::Finished);
        assert_eq!(outcome.video_id.as_deref(), Some("vid-resumed"));
        assert_eq!(
            record_codes_of(&outcome),
            vec!["ERR0027".to_string(), "INF0017".to_string()]
        );
        assert_eq!(*progress.lock().unwrap(), vec![MIB, total]);
        let requests = requests_to(&server, SESSION_PATH).await;
        let ranges: Vec<Option<String>> = requests
            .iter()
            .map(|r| header_value(r, "content-range"))
            .collect();
        assert_eq!(
            ranges,
            vec![
                Some("bytes 0-1048575/2097152".to_string()),
                Some("bytes */2097152".to_string()),
                Some("bytes 1048576-2097151/2097152".to_string()),
            ],
            "order must be chunk, resume query, resumed chunk"
        );
    }

    #[tokio::test]
    async fn send_quota_mid_send_stops_immediately_with_records() {
        let server = token_server().await;
        let total = 2 * MIB;
        mount_range(
            &server,
            "bytes 0-1048575/2097152",
            ResponseTemplate::new(308).insert_header("range", "bytes=0-1048575"),
        )
        .await;
        mount_range(
            &server,
            "bytes 1048576-2097151/2097152",
            ResponseTemplate::new(403).set_body_string(QUOTA_BODY),
        )
        .await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(total as usize);
        let throttle = unlimited_throttle();
        let (_progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            total,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        // Delta is exactly 1 MiB, not strictly greater: without-data variant.
        assert_eq!(outcome.result, UploadResult::FailedWithoutDataSent);
        assert_eq!(outcome.bytes_sent, MIB);
        assert_eq!(record_codes_of(&outcome), vec!["ERR0024".to_string()]);
        assert!(
            outcome.records[0].is_quota_error(),
            "{}",
            outcome.records[0].message
        );
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 2);
    }

    #[tokio::test]
    async fn send_http500_retries_with_resume_query_then_exhausts() {
        let server = token_server().await;
        mount_range(
            &server,
            "bytes 0-999/1000",
            ResponseTemplate::new(500).set_body_string("boom"),
        )
        .await;
        mount_range(
            &server,
            "bytes */1000",
            ResponseTemplate::new(308),
        )
        .await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(1000);
        let throttle = unlimited_throttle();
        let (_progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            1000,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::FailedWithoutDataSent);
        assert_eq!(
            record_codes_of(&outcome),
            vec![
                "ERR0024".to_string(),
                "INF0017".to_string(),
                "ERR0024".to_string(),
                "INF0017".to_string(),
                "ERR0024".to_string(),
                "ERR0021".to_string(),
            ]
        );
        assert_eq!(
            outcome.records[5].message,
            "Upload not successful after 3 tries for resume position 0."
        );
        let requests = requests_to(&server, SESSION_PATH).await;
        assert_eq!(requests.len(), 5, "3 chunk sends + 2 resume queries");
    }

    #[tokio::test]
    async fn send_auth_failure_records_err0023_then_failed_query() {
        let server = failing_token_server().await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(1000);
        let throttle = unlimited_throttle();
        let (_progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            1000,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::FailedWithoutDataSent);
        assert_eq!(
            record_codes_of(&outcome),
            vec![
                "ERR0023".to_string(),
                "ERR0025".to_string(),
                "ERR0025".to_string(),
                "ERR0025".to_string(),
                "ERR0022".to_string(),
            ]
        );
        assert!(
            outcome.records[0].is_authentication_error(),
            "{}",
            outcome.records[0].message
        );
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 0);
        assert_eq!(requests_to(&server, "/token").await.len(), 4);
    }

    #[tokio::test]
    async fn send_cancel_during_throttle_wait_stopped_no_further_requests() {
        let server = token_server().await;
        let service = std::sync::Arc::new(token_service(&server));
        let (_dir, path) = temp_file((2 * MIB) as usize);
        // Tiny limit plus primed history: the first pre-send check
        // computes a capped 2 s wait, so cancellation lands inside it.
        let limit = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1024));
        let throttle = std::sync::Arc::new(crate::youtube::throttle::Throttle::new(
            std::sync::Arc::clone(&limit),
        ));
        let now = std::time::Instant::now();
        throttle.record_at(now + Duration::from_millis(200), MIB);
        throttle.record_at(now + Duration::from_millis(300), MIB);

        let session = session_uri(&server);
        let cancel = CancellationToken::new();
        let spawned_cancel = cancel.clone();
        let (progress, mut on_progress) = progress_collector();
        let spawned_throttle = std::sync::Arc::clone(&throttle);
        let spawned_path = path.clone();
        let handle = tokio::spawn(async move {
            send_chunks_impl(
                &service,
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                &session,
                &spawned_path,
                2 * MIB,
                0,
                &spawned_throttle,
                Duration::from_secs(30),
                spawned_cancel,
                &mut on_progress,
            )
            .await
        });

        tokio::time::sleep(Duration::from_millis(150)).await;
        cancel.cancel();

        let outcome = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("cancelled throttle wait must return promptly")
            .expect("spawned sender must not panic");
        assert_eq!(outcome.result, UploadResult::StoppedWithoutDataSent);
        assert!(outcome.records.is_empty(), "{:?}", outcome.records);
        assert!(progress.lock().unwrap().is_empty());
        assert_eq!(requests_to(&server, SESSION_PATH).await.len(), 0);
    }

    #[tokio::test]
    async fn transport_failures_do_not_leak_session_uri_into_records() {
        // Chunk PUTs and resume queries go to the resumable session
        // URI; reqwest's error Display embeds that URL. The records
        // persisted from those failures must carry only the
        // sanitized category, never the sentinel URI parts.
        let server = token_server().await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(1000);
        let throttle = unlimited_throttle();
        let (_progress, mut on_progress) = progress_collector();
        let sentinel_uri =
            "http://127.0.0.1:1/upload-session/SENTINEL_SESSION_TOKEN?SENTINEL_QUERY=1";

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            sentinel_uri,
            &path,
            1000,
            0,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::FailedWithoutDataSent);
        assert_eq!(
            record_codes_of(&outcome),
            vec!["ERR0027".to_string(), "ERR0022".to_string()]
        );
        for record in &outcome.records {
            assert!(
                !record.message.contains("SENTINEL"),
                "record leaks session URI: {}",
                record.message
            );
            assert!(
                !record.message.contains("upload-session"),
                "record leaks session URI path: {}",
                record.message
            );
            assert!(
                !record.message.contains("127.0.0.1:1"),
                "record leaks session URI authority: {}",
                record.message
            );
        }
        // The sanitized category is what remains (connect refused).
        assert!(
            outcome.records[0].message.contains("connection failed"),
            "{}",
            outcome.records[0].message
        );
    }

    #[tokio::test]
    async fn send_finalizing_empty_put_when_offset_equals_total() {
        let server = token_server().await;
        let total = 2 * MIB;
        mount_range(
            &server,
            "bytes */2097152",
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"id": "vid-final"})),
        )
        .await;
        let service = token_service(&server);
        let (_dir, path) = temp_file(total as usize);
        let throttle = unlimited_throttle();
        let (progress, mut on_progress) = progress_collector();

        let outcome = send_chunks_impl(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &session_uri(&server),
            &path,
            total,
            total,
            &throttle,
            Duration::from_millis(1),
            CancellationToken::new(),
            &mut on_progress,
        )
        .await;

        assert_eq!(outcome.result, UploadResult::Finished);
        assert_eq!(outcome.video_id.as_deref(), Some("vid-final"));
        assert_eq!(outcome.bytes_sent, total);
        assert!(outcome.records.is_empty(), "{:?}", outcome.records);
        assert_eq!(*progress.lock().unwrap(), vec![total]);
        let requests = requests_to(&server, SESSION_PATH).await;
        assert_eq!(requests.len(), 1);
        assert_eq!(
            header_value(&requests[0], "content-range").as_deref(),
            Some("bytes */2097152")
        );
        assert!(requests[0].body.is_empty());
        assert_eq!(
            header_value(&requests[0], "content-length").as_deref(),
            Some("0")
        );
    }
}
