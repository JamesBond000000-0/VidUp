//! Video query service: `is_public`.
//!
//! Ports `VidUp.Youtube/VideoService/YoutubeVideoService.cs`
//! (`IsPublicAsync`): for each batch of up to 50 video ids
//! (`part=status&id=<comma-joined ids>`), record whether YouTube
//! reports `privacyStatus == "public"` for each returned video.
//!
//! Binding semantics / documented deviations from C#:
//!
//! - **Batching via `chunks(50)`** over the input ids (C# sliced the
//!   list with its `getBatch` helper; the observable requests match:
//!   50 ids → one request, 51 → two). An empty input issues no request
//!   and returns an empty outcome (C# parity).
//! - **Missing ids are simply absent** from the result map (C# parity:
//!   it only inserted entries for videos YouTube returned).
//! - **Duplicate ids in one response: last wins** (documented
//!   deviation: C#'s `Dictionary.Add` threw `ArgumentException`).
//!   Duplicates across chunks likewise overwrite.
//! - **Items missing `id` or `status` are skipped** (robust-reading
//!   deviation from the C# `NullReferenceException`); a `status`
//!   without `privacyStatus` counts as non-public, matching C#'s
//!   `PrivacyStatus == "public"` comparison against null.
//! - **Auth and quota stop with partial results kept**: results from
//!   earlier chunks stay in the map and the outcome carries ERR0018
//!   (auth) / ERR0019 (quota). Non-quota HTTP, transport, parse, and
//!   cancellation failures propagate as `Err` (C#'s rethrow).
//! - **URLs are built with reqwest query encoding** (documented
//!   deviation from C#'s unencoded interpolation of the joined ids).
//!
//! Free function over primitive inputs plus the shared `TokenService`,
//! with a crate-internal `*_with_endpoint` variant as the wiremock
//! injection seam (see `playlists.rs`).

use std::collections::HashMap;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::domain::StatusInformation;
use crate::youtube::dto::YoutubeVideosGetResponse;
use crate::youtube::error::YoutubeError;
use crate::youtube::playlists::{
    AuthenticatedResponse, authentication_status_information, build_get_url,
    execute_authenticated_get, parse_json_body,
};
use crate::youtube::token_cache::TokenService;

pub const VIDEOS_ENDPOINT: &str = "https://www.googleapis.com/youtube/v3/videos";

/// Outcome of [`is_public`]: per-video public flags for the videos
/// YouTube returned (requested ids it did not return are absent), plus
/// — when an auth/quota failure stopped the batching — its
/// `StatusInformation` (ERR0018 auth / ERR0019 quota) with results
/// from earlier chunks kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsPublicOutcome {
    pub is_public_by_video_id: HashMap<String, bool>,
    pub status_information: Option<StatusInformation>,
}

const MESSAGE: &str = "Could not check if videos are public.";
const BATCH_SIZE: usize = 50;

/// Checks whether each of `video_ids` is public on YouTube, in
/// 50-id batches. See the module docs for the binding semantics and
/// deviations.
#[allow(clippy::too_many_arguments)]
pub async fn is_public(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    video_ids: &[String],
    cancel: CancellationToken,
) -> Result<IsPublicOutcome, YoutubeError> {
    is_public_with_endpoint(
        token_service,
        account_id,
        refresh_token,
        credentials,
        video_ids,
        VIDEOS_ENDPOINT,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn is_public_with_endpoint(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    video_ids: &[String],
    endpoint: &str,
    cancel: CancellationToken,
) -> Result<IsPublicOutcome, YoutubeError> {
    let mut outcome = IsPublicOutcome {
        is_public_by_video_id: HashMap::new(),
        status_information: None,
    };
    for chunk in video_ids.chunks(BATCH_SIZE) {
        let joined = chunk.join(",");
        let url = build_get_url(endpoint, &[("part", "status"), ("id", joined.as_str())])?;
        let body = match execute_authenticated_get(
            token_service,
            url,
            account_id,
            refresh_token,
            credentials,
            &cancel,
        )
        .await
        {
            Ok(AuthenticatedResponse::Success(body)) => body,
            Ok(AuthenticatedResponse::HttpError(http)) => {
                let error = YoutubeError::Http(http);
                if error.is_quota() {
                    outcome.status_information =
                        Some(error.to_status_information("ERR0019", MESSAGE));
                    return Ok(outcome);
                }
                return Err(error);
            }
            Err(error) => {
                if let Some(status) = authentication_status_information(&error, "ERR0018", MESSAGE)
                {
                    outcome.status_information = Some(status);
                    return Ok(outcome);
                }
                return Err(error);
            }
        };

        let parsed: YoutubeVideosGetResponse = parse_json_body(&body)?;
        for item in parsed.items {
            // Robust-reading deviation: skip items missing id/status
            // (C# dereferenced Status; Dictionary.Add threw on dupes).
            let Some(id) = item.id.filter(|id| !id.trim().is_empty()) else {
                continue;
            };
            let Some(status) = item.status else {
                continue;
            };
            let is_public = status.privacy_status.as_deref() == Some("public");
            // HashMap insert: duplicate response ids last-wins.
            outcome.is_public_by_video_id.insert(id, is_public);
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    const ACCOUNT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const CREDS: (&str, &str) = ("test-client-id", "test-client-secret");
    const QUOTA_BODY: &str = "{\"error\":{\"message\":\"quotaExceeded\"}}";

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

    fn videos_endpoint(server: &MockServer) -> String {
        format!("{}/youtube/v3/videos", server.uri())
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

    fn query_param_value(request: &Request, key: &str) -> Option<String> {
        request
            .url
            .query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    }

    fn videos_body(items: Vec<(String, &str)>) -> serde_json::Value {
        serde_json::json!({
            "items": items
                .into_iter()
                .map(|(id, privacy)| serde_json::json!({"id": id, "status": {"privacyStatus": privacy}}))
                .collect::<Vec<_>>()
        })
    }

    #[tokio::test]
    async fn is_public_51_ids_two_requests_50_plus_1_missing_absent_and_mapping() {
        let server = token_server().await;
        let ids: Vec<String> = (0..51).map(|i| format!("vid-{i}")).collect();
        let first_param = ids[..50].join(",");

        let mut first_items: Vec<(String, &str)> = Vec::new();
        for (index, id) in ids[..50].iter().enumerate() {
            if id == "vid-49" {
                continue; // missing id simply absent from the result map
            }
            first_items.push((id.clone(), if index == 0 { "public" } else { "private" }));
        }
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .and(query_param("id", first_param.as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_json(videos_body(first_items)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .and(query_param("id", "vid-50"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(videos_body(vec![("vid-50".to_string(), "public")])),
            )
            .mount(&server)
            .await;
        let service = token_service(&server);

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.status_information, None);
        assert_eq!(outcome.is_public_by_video_id.len(), 50);
        assert_eq!(outcome.is_public_by_video_id.get("vid-0"), Some(&true));
        assert_eq!(outcome.is_public_by_video_id.get("vid-1"), Some(&false));
        assert!(!outcome.is_public_by_video_id.contains_key("vid-49"));
        assert_eq!(outcome.is_public_by_video_id.get("vid-50"), Some(&true));

        let requests = requests_to(&server, "/youtube/v3/videos").await;
        assert_eq!(requests.len(), 2);
        assert_eq!(
            query_param_value(&requests[0], "part").as_deref(),
            Some("status")
        );
        assert_eq!(
            query_param_value(&requests[0], "id").as_deref(),
            Some(first_param.as_str())
        );
        assert_eq!(
            query_param_value(&requests[1], "id").as_deref(),
            Some("vid-50")
        );
    }

    #[tokio::test]
    async fn is_public_50_ids_one_request() {
        let server = token_server().await;
        let ids: Vec<String> = (0..50).map(|i| format!("vid-{i}")).collect();
        let items: Vec<(String, &str)> = ids.iter().map(|id| (id.clone(), "public")).collect();
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .respond_with(ResponseTemplate::new(200).set_body_json(videos_body(items)))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.is_public_by_video_id.len(), 50);
        assert!(outcome.is_public_by_video_id.values().all(|public| *public));
        assert_eq!(requests_to(&server, "/youtube/v3/videos").await.len(), 1);
    }

    #[tokio::test]
    async fn is_public_duplicate_response_ids_last_wins() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .respond_with(ResponseTemplate::new(200).set_body_json(videos_body(vec![
                ("dup".to_string(), "public"),
                ("dup".to_string(), "private"),
            ])))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let ids = vec!["dup".to_string()];

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.is_public_by_video_id.get("dup"), Some(&false));
    }

    #[tokio::test]
    async fn is_public_skips_missing_status_and_missing_privacy_is_non_public() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"items":[
                    {"id":"a","status":{"privacyStatus":"public"}},
                    {"id":"b"},
                    {"id":"c","status":{}},
                    {"id":"d","status":{"privacyStatus":"private"}}
                ]})),
            )
            .mount(&server)
            .await;
        let service = token_service(&server);
        let ids = vec![
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "d".to_string(),
        ];

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.is_public_by_video_id.get("a"), Some(&true));
        assert!(!outcome.is_public_by_video_id.contains_key("b"));
        assert_eq!(outcome.is_public_by_video_id.get("c"), Some(&false));
        assert_eq!(outcome.is_public_by_video_id.get("d"), Some(&false));
    }

    #[tokio::test]
    async fn is_public_quota_second_chunk_keeps_partial_err0019() {
        let server = token_server().await;
        let ids: Vec<String> = (0..51).map(|i| format!("vid-{i}")).collect();
        let first_param = ids[..50].join(",");
        let first_items: Vec<(String, &str)> =
            ids[..50].iter().map(|id| (id.clone(), "public")).collect();
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .and(query_param("id", first_param.as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_json(videos_body(first_items)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .and(query_param("id", "vid-50"))
            .respond_with(ResponseTemplate::new(403).set_body_string(QUOTA_BODY))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.is_public_by_video_id.len(), 50);
        assert!(!outcome.is_public_by_video_id.contains_key("vid-50"));
        let status = outcome.status_information.expect("quota status");
        assert_eq!(status.code, "ERR0019");
        assert!(status.is_quota_error(), "{}", status.message);
    }

    #[tokio::test]
    async fn is_public_auth_failure_carries_err0018() {
        let server = failing_token_server().await;
        let service = token_service(&server);
        let ids = vec!["v1".to_string()];

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(outcome.is_public_by_video_id.is_empty());
        let status = outcome.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0018");
        assert!(status.is_authentication_error(), "{}", status.message);
    }

    #[tokio::test]
    async fn is_public_non_quota_500_is_err() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let ids = vec!["v1".to_string()];

        let error = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert!(
            matches!(&error, YoutubeError::Http(http) if http.status == 500),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn is_public_empty_ids_no_http() {
        let server = token_server().await;
        let service = token_service(&server);

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &[],
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(outcome.is_public_by_video_id.is_empty());
        assert_eq!(outcome.status_information, None);
        assert!(requests_to(&server, "/youtube/v3/videos").await.is_empty());
    }

    #[tokio::test]
    async fn is_public_items_missing_is_empty() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/videos"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"kind":"youtube#videoListResponse"})),
            )
            .mount(&server)
            .await;
        let service = token_service(&server);
        let ids = vec!["v1".to_string()];

        let outcome = is_public_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &ids,
            &videos_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(outcome.is_public_by_video_id.is_empty());
        assert_eq!(outcome.status_information, None);
    }
}
