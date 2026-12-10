//! Thumbnail post-processing service: `add_thumbnail`.
//!
//! Ports `VidUp.Youtube/ThumbnailService/YoutubeThumbnailService.cs`
//! (`AddThumbnailAsync`): `POST upload/youtube/v3/thumbnails/set?videoId=…`
//! with the raw image bytes as the request body (not multipart), on
//! the standard client via [`TokenService`], exactly like C#'s
//! `HttpHelper.StandardClient`.
//!
//! Binding semantics / documented decisions:
//!
//! - **The service is fs-free.** The caller (Phase 4/engine) resolves
//!   the thumbnail file into [`ThumbnailData`]: `Missing` when the
//!   path is blank or the file does not exist, `ReadFailed` when the
//!   file existed but could not be opened/read, `Ready(bytes)` with
//!   the file contents. This preserves C#'s three-way outcomes
//!   (precondition skip / outer-catch open failure / send) without
//!   filesystem access here.
//! - **Preconditions** (non-blank video id, non-blank thumbnail path,
//!   file present) unmet ⇒ success (`true`) with no records and no
//!   HTTP — C# returned `true` when there was nothing to add.
//! - **Read failure** after the exists check ⇒ ERR0009 record,
//!   `success = false`, no HTTP (C#'s outer catch, which also covered
//!   the file-open race).
//! - **Auth failure** ⇒ ERR0007 record + `false`; **any HTTP error
//!   status** (quota is not special-cased in C# here) ⇒ ERR0008
//!   record + `false`; **any other failure** (transport, parse) ⇒
//!   ERR0009 record + `false`.
//! - **Cancellation** with the token requested ⇒ `false` with no
//!   records (a user stop is not a thumbnail failure).
//! - **MIME type** comes from the thumbnail path's extension via
//!   `mime_guess`; an unknown or missing extension falls back to
//!   `application/octet-stream` (documented decision — C#'s HeyRed
//!   map had no ported equivalent, and `mime_guess`'s
//!   `first_or_octet_stream` makes the fallback explicit).
//! - URLs are built with reqwest query encoding (documented
//!   deviation from C#'s unencoded interpolation).
//!
//! Free function over primitive inputs plus the shared [`TokenService`],
//! with a crate-internal `*_with_endpoint` variant as the wiremock
//! injection seam (see `playlists.rs`). Recording into the domain
//! `Upload` stays caller-side: the service returns the records in
//! [`AddThumbnailOutcome::upload_records`].

use reqwest::header::CONTENT_TYPE;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::domain::StatusInformation;
use crate::youtube::error::YoutubeError;
use crate::youtube::playlists::{
    AuthenticatedResponse, authentication_status_information, build_get_url,
    execute_authenticated_request,
};
use crate::youtube::token_cache::TokenService;

pub const THUMBNAILS_SET_ENDPOINT: &str =
    "https://www.googleapis.com/upload/youtube/v3/thumbnails/set";

const MESSAGE: &str = "Could not add thumbnail to video.";

/// Caller-resolved thumbnail payload (see the module docs): the
/// fs-free stand-in for C#'s `File.Exists` precondition plus the
/// `FileStream` open/read inside the try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailData {
    /// No file to send (blank path, or the file does not exist).
    Missing,
    /// The file existed but the caller could not open/read it; the
    /// string is the caller's error description (C#'s outer catch
    /// rendered the open/read exception the same way).
    ReadFailed(String),
    /// The file contents, sent as the raw request body.
    Ready(Vec<u8>),
}

/// Outcome of [`add_thumbnail`]: the success flag (C#'s `bool`
/// return) plus the records the caller appends to the upload (the
/// C# `upload.AddStatusInformation` calls).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddThumbnailOutcome {
    pub success: bool,
    pub upload_records: Vec<StatusInformation>,
}

fn thumbnail_success() -> AddThumbnailOutcome {
    AddThumbnailOutcome {
        success: true,
        upload_records: Vec::new(),
    }
}

fn thumbnail_failure(records: Vec<StatusInformation>) -> AddThumbnailOutcome {
    AddThumbnailOutcome {
        success: false,
        upload_records: records,
    }
}

/// Classifies a token-fetch/send error for [`add_thumbnail_with_endpoint`]:
/// cancellation (the token was requested) is a failure with no
/// records; auth failures are ERR0007; every other failure is a
/// generic ERR0009 — mirroring C#'s inner catches.
fn classify_thumbnail_error(error: YoutubeError) -> AddThumbnailOutcome {
    if matches!(error, YoutubeError::Cancelled) {
        return thumbnail_failure(Vec::new());
    }
    if let Some(status) = authentication_status_information(&error, "ERR0007", MESSAGE) {
        return thumbnail_failure(vec![status]);
    }
    thumbnail_failure(vec![error.to_status_information("ERR0009", MESSAGE)])
}

/// Adds the thumbnail for `video_id` on YouTube. See the module docs
/// for the full binding semantics.
#[allow(clippy::too_many_arguments)]
pub async fn add_thumbnail(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    video_id: Option<&str>,
    thumbnail_path: Option<&str>,
    thumbnail: ThumbnailData,
    cancel: CancellationToken,
) -> AddThumbnailOutcome {
    add_thumbnail_with_endpoint(
        token_service,
        account_id,
        refresh_token,
        credentials,
        video_id,
        thumbnail_path,
        thumbnail,
        THUMBNAILS_SET_ENDPOINT,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn add_thumbnail_with_endpoint(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    video_id: Option<&str>,
    thumbnail_path: Option<&str>,
    thumbnail: ThumbnailData,
    endpoint: &str,
    cancel: CancellationToken,
) -> AddThumbnailOutcome {
    // C# precondition chain: non-blank VideoId, non-blank
    // ThumbnailFilePath, and the file exists — unmet means "nothing
    // to add", reported as success with no HTTP. `ThumbnailData::
    // Missing` is the caller-side `File.Exists == false`; a blank
    // video/path short-circuits before the data is even inspected,
    // like C#'s `&&` chain never opening the file.
    let Some(video_id) = video_id.filter(|id| !id.trim().is_empty()) else {
        return thumbnail_success();
    };
    let Some(thumbnail_path) = thumbnail_path.filter(|path| !path.trim().is_empty()) else {
        return thumbnail_success();
    };
    let bytes = match thumbnail {
        ThumbnailData::Missing => return thumbnail_success(),
        ThumbnailData::ReadFailed(message) => {
            // C#'s outer catch: the file was there at the exists
            // check but opening/reading it failed.
            return thumbnail_failure(vec![
                YoutubeError::Transport(message).to_status_information("ERR0009", MESSAGE),
            ]);
        }
        ThumbnailData::Ready(bytes) => bytes,
    };

    // Unknown/missing extension -> application/octet-stream
    // (documented decision; `mime_guess`'s explicit fallback).
    let mime = mime_guess::from_path(thumbnail_path)
        .first_or_octet_stream()
        .to_string();

    let url = match build_get_url(endpoint, &[("videoId", video_id)]) {
        Ok(url) => url,
        Err(error) => {
            return thumbnail_failure(vec![error.to_status_information("ERR0009", MESSAGE)]);
        }
    };

    let builder = match token_service
        .build_authenticated_request(
            reqwest::Method::POST,
            url,
            account_id,
            refresh_token,
            credentials,
            cancel.clone(),
        )
        .await
    {
        // C# sent a raw StreamContent, not multipart: the bytes are
        // the body, with the image MIME type as Content-Type.
        Ok(builder) => builder.header(CONTENT_TYPE, mime).body(bytes),
        Err(error) => return classify_thumbnail_error(error),
    };

    match execute_authenticated_request(builder, &cancel).await {
        Ok(AuthenticatedResponse::Success(_)) => thumbnail_success(),
        Ok(AuthenticatedResponse::HttpError(http)) => thumbnail_failure(vec![
            YoutubeError::Http(http).to_status_information("ERR0008", MESSAGE),
        ]),
        Err(error) => classify_thumbnail_error(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::token_cache::TokenService;
    use tokio_util::sync::CancellationToken;
    use uuid::Uuid;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    const ACCOUNT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const CREDS: (&str, &str) = ("test-client-id", "test-client-secret");
    const THUMBNAIL_PATH: &str = "/upload/youtube/v3/thumbnails/set";
    const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\nfake-png-bytes";

    fn account_id() -> Uuid {
        Uuid::parse_str(ACCOUNT).unwrap()
    }

    async fn token_server() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.query-token",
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

    fn thumbnails_endpoint(server: &MockServer) -> String {
        format!("{}/upload/youtube/v3/thumbnails/set", server.uri())
    }

    async fn mount_thumbnail(server: &MockServer, status: u16, body: &str) {
        Mock::given(method("POST"))
            .and(path(THUMBNAIL_PATH))
            .respond_with(ResponseTemplate::new(status).set_body_string(body.to_string()))
            .mount(server)
            .await;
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

    fn ready() -> ThumbnailData {
        ThumbnailData::Ready(PNG_BYTES.to_vec())
    }

    #[tokio::test]
    async fn add_thumbnail_precondition_no_file_true_no_http() {
        let server = token_server().await;
        mount_thumbnail(&server, 200, "{}").await;
        let service = token_service(&server);

        // Blank/missing video id, blank/missing path, or no file: true.
        for (video_id, thumbnail_path, thumbnail) in [
            (None, Some("thumb.png"), ready()),
            (Some("  "), Some("thumb.png"), ready()),
            (Some("vid123"), None, ready()),
            (Some("vid123"), Some("  "), ready()),
            (Some("vid123"), Some("thumb.png"), ThumbnailData::Missing),
        ] {
            let outcome = add_thumbnail_with_endpoint(
                &service,
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                video_id,
                thumbnail_path,
                thumbnail,
                &thumbnails_endpoint(&server),
                CancellationToken::new(),
            )
            .await;
            assert!(outcome.success, "{video_id:?}/{thumbnail_path:?}");
            assert!(outcome.upload_records.is_empty());
        }
        // No thumbnail request and no token fetch: precondition first.
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn add_thumbnail_read_failed_err0009_no_http() {
        let server = token_server().await;
        mount_thumbnail(&server, 200, "{}").await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("thumb.png"),
            ThumbnailData::ReadFailed("could not open thumbnail".to_string()),
            &thumbnails_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.upload_records.len(), 1);
        assert_eq!(outcome.upload_records[0].code, "ERR0009");
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn add_thumbnail_success_posts_raw_bytes_png_mime() {
        let server = token_server().await;
        mount_thumbnail(&server, 200, "{}").await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("C:\\pics\\thumb.png"),
            ready(),
            &thumbnails_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(outcome.success);
        assert!(outcome.upload_records.is_empty());

        let requests = requests_to(&server, THUMBNAIL_PATH).await;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, wiremock::http::Method::POST);
        let video_id: Vec<String> = requests[0]
            .url
            .query_pairs()
            .filter(|(k, _)| k == "videoId")
            .map(|(_, v)| v.into_owned())
            .collect();
        assert_eq!(video_id, vec!["vid123".to_string()]);
        assert_eq!(
            header_value(&requests[0], "content-type").as_deref(),
            Some("image/png")
        );
        assert_eq!(
            header_value(&requests[0], "authorization").as_deref(),
            Some("Bearer ya29.query-token")
        );
        // Raw body, not multipart.
        assert_eq!(requests[0].body, PNG_BYTES);
    }

    #[tokio::test]
    async fn add_thumbnail_jpg_mime_is_image_jpeg() {
        let server = token_server().await;
        mount_thumbnail(&server, 200, "{}").await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("photo.JPG"),
            ThumbnailData::Ready(b"\xff\xd8jpeg".to_vec()),
            &thumbnails_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(outcome.success);
        let requests = requests_to(&server, THUMBNAIL_PATH).await;
        assert_eq!(requests.len(), 1);
        assert_eq!(
            header_value(&requests[0], "content-type").as_deref(),
            Some("image/jpeg")
        );
        assert_eq!(requests[0].body, b"\xff\xd8jpeg");
    }

    #[tokio::test]
    async fn add_thumbnail_unknown_or_missing_extension_mime_is_octet_stream() {
        let server = token_server().await;
        mount_thumbnail(&server, 200, "{}").await;
        let service = token_service(&server);

        for path in ["thumb.zzzunknown", "thumb-no-extension"] {
            let outcome = add_thumbnail_with_endpoint(
                &service,
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                Some("vid123"),
                Some(path),
                ThumbnailData::Ready(b"data".to_vec()),
                &thumbnails_endpoint(&server),
                CancellationToken::new(),
            )
            .await;
            assert!(outcome.success, "{path}");
        }

        let requests = requests_to(&server, THUMBNAIL_PATH).await;
        assert_eq!(requests.len(), 2);
        for request in &requests {
            assert_eq!(
                header_value(request, "content-type").as_deref(),
                Some("application/octet-stream")
            );
        }
    }

    #[tokio::test]
    async fn add_thumbnail_auth_failure_err0007_records_false() {
        let server = failing_token_server().await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("thumb.png"),
            ready(),
            &thumbnails_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.upload_records.len(), 1);
        let record = &outcome.upload_records[0];
        assert_eq!(record.code, "ERR0007");
        assert!(record.is_authentication_error(), "{}", record.message);
        assert!(
            record.message.contains("Could not add thumbnail to video."),
            "{}",
            record.message
        );
    }

    #[tokio::test]
    async fn add_thumbnail_http_error_err0008_records_false() {
        let server = token_server().await;
        mount_thumbnail(&server, 500, "boom").await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("thumb.png"),
            ready(),
            &thumbnails_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.upload_records.len(), 1);
        let record = &outcome.upload_records[0];
        assert_eq!(record.code, "ERR0008");
        assert!(record.message.contains("500"), "{}", record.message);
    }

    #[tokio::test]
    async fn add_thumbnail_quota_http_still_err0008() {
        // C# thumbnail HTTP catch has no quota branch: always ERR0008.
        let server = token_server().await;
        mount_thumbnail(&server, 403, "{\"error\":{\"message\":\"quotaExceeded\"}}").await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("thumb.png"),
            ready(),
            &thumbnails_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.upload_records.len(), 1);
        assert_eq!(outcome.upload_records[0].code, "ERR0008");
    }

    #[tokio::test]
    async fn add_thumbnail_generic_transport_err0009_records_false() {
        let server = token_server().await;
        let service = token_service(&server);

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("thumb.png"),
            ready(),
            "http://127.0.0.1:1/upload/youtube/v3/thumbnails/set",
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.upload_records.len(), 1);
        assert_eq!(outcome.upload_records[0].code, "ERR0009");
    }

    #[tokio::test]
    async fn add_thumbnail_cancelled_no_records_false() {
        let server = token_server().await;
        mount_thumbnail(&server, 200, "{}").await;
        let service = token_service(&server);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let outcome = add_thumbnail_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid123"),
            Some("thumb.png"),
            ready(),
            &thumbnails_endpoint(&server),
            cancel,
        )
        .await;

        assert!(!outcome.success);
        assert!(outcome.upload_records.is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }
}
