//! Playlist services: the `get_playlists` / `get_playlist_items`
//! queries and the `add_to_playlist` post-processing call.
//!
//! Ports `VidUp.Youtube/PlaylistService/YoutubePlaylistService.cs`
//! (`GetPlaylistsAsync`) and both halves of
//! `VidUp.Youtube/PlaylistItemService/YoutubePlaylistItemService.cs`
//! (`GetPlaylistsPlaylistItemsAsync`, `AddToPlaylistAsync` — the
//! latter's binding asymmetry is documented on [`add_to_playlist`]).
//! The services are free functions
//! over primitive inputs (account [`Uuid`], refresh token, resolved
//! credentials pair) plus the shared [`TokenService`]; the `*_with_endpoint`
//! variants are the crate-internal injection seam the wiremock tests use
//! (the same shape as `AuthService`'s timeout variant), with the public
//! functions delegating to the production Google endpoints.
//!
//! Binding semantics / documented deviations from C#:
//!
//! - **Pagination is a loop, not C#'s recursion** (`part=snippet`,
//!   `mine=true` for playlists / `playlistId` for items,
//!   `maxResults=50`, `pageToken` only when non-blank, loop while the
//!   response carries a non-blank `nextPageToken`). There is no page
//!   cap, but a safety guard stops the loop when the returned
//!   `nextPageToken` repeats the token just used — C# recursed forever
//!   on such a response.
//! - **Auth and quota stop with partial results kept.** An auth failure
//!   while fetching a token (`Auth`/`ApiResponse` from
//!   [`TokenService`]) becomes `status_information` ERR0015 (playlists)
//!   / ERR0013 (items); a quota HTTP response (`403` whose body contains
//!   `quotaExceeded`) becomes ERR0016 / ERR0014. Playlists already
//!   collected stay in the outcome. For playlist items, playlists fully
//!   processed before the failure stay in the map; the playlist in
//!   flight (and its partially collected items) is discarded, exactly
//!   like C# returning before adding it to the result dictionary.
//! - **Other failures propagate as `Err`**: non-quota HTTP statuses,
//!   transport failures, parse failures, and cancellation — mirroring
//!   C#'s generic-catch rethrow.
//! - **404 on playlist items is not an error**: the playlist id goes
//!   into `not_found`, any items collected for it are discarded (C#
//!   parity: the `NotExistsOnYoutube` flag excluded it from the result
//!   dictionary), and processing continues with the next playlist. An
//!   input already known to be not-found (`already_not_found`) is
//!   seeded into `not_found` and then fetched exactly like any other
//!   input, in input order (C# parity): on success its items are
//!   collected but discarded and it stays out of the map; a 404 keeps
//!   it in `not_found`; and auth/quota/non-quota failures from its
//!   fetch short-circuit or propagate `Err` exactly as for any other
//!   input, with the seed retained in the returned outcome.
//! - **Items missing nested objects are skipped** (robust-reading
//!   deviation from the C# `NullReferenceException`): a playlist item
//!   without `snippet`/`resourceId`/`videoId`, a playlist item without
//!   `id`/`snippet`, are skipped. A playlist snippet without `title`
//!   yields an empty title (the id is the playlist's identity).
//! - **URLs are built with reqwest query encoding** (documented
//!   deviation from C#'s unencoded string interpolation): parameter
//!   order matches the C# construction, values are percent-encoded.
//!
//! The authenticated-request helpers ([`execute_authenticated_get`],
//! [`execute_authenticated_request`]) are shared with `videos::is_public`
//! and the post-processing services (`add_to_playlist` here,
//! `thumbnail::add_thumbnail`); they return HTTP error responses as
//! values so each service applies its own status-code policy (the 404
//! rule above, quota classification), while token-fetch, transport,
//! and cancellation failures surface as typed [`YoutubeError`]s for the
//! caller to classify.

use std::collections::{HashMap, HashSet};

use reqwest::header::CONTENT_TYPE;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::domain::StatusInformation;
use crate::youtube::dto::{
    PlaylistPrivacy, YoutubePlaylistCreateRequest, YoutubePlaylistCreateResponse,
    YoutubePlaylistItemPostRequest, YoutubePlaylistItemsGetResponse, YoutubePlaylistsGetResponse,
};
use crate::youtube::error::{HttpStatusError, YoutubeError};
use crate::youtube::token_cache::TokenService;

pub const PLAYLISTS_ENDPOINT: &str = "https://www.googleapis.com/youtube/v3/playlists";
pub const PLAYLIST_ITEMS_ENDPOINT: &str = "https://www.googleapis.com/youtube/v3/playlistItems";

/// One playlist from the API (`PlaylistApi` in C#): its YouTube id and
/// snippet title (empty when the snippet carries no title).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistApi {
    pub id: String,
    pub title: String,
}

/// Outcome of [`get_playlists`]: the playlists collected (partial when
/// an auth/quota failure stopped pagination) plus, on such a failure,
/// the `StatusInformation` to surface (ERR0015 auth / ERR0016 quota).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetPlaylistsOutcome {
    pub playlists: Vec<PlaylistApi>,
    pub status_information: Option<StatusInformation>,
}

/// One playlist to fetch items for: the primitive account credentials
/// the query needs (the C# service took the domain `Playlist` object,
/// whose `YoutubeAccount` reference and `NotExistsOnYoutube` flag map
/// to `account_id`/`refresh_token`/`credentials` and
/// `already_not_found` here). `Debug` redacts the credential material.
#[derive(Clone, PartialEq, Eq)]
pub struct PlaylistItemsInput {
    pub playlist_id: String,
    pub account_id: Uuid,
    pub refresh_token: Option<String>,
    pub credentials: (String, String),
    pub already_not_found: bool,
}

impl std::fmt::Debug for PlaylistItemsInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaylistItemsInput")
            .field("playlist_id", &self.playlist_id)
            .field("account_id", &self.account_id)
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("credentials", &"<redacted>")
            .field("already_not_found", &self.already_not_found)
            .finish()
    }
}

/// Outcome of [`get_playlist_items`]: video ids by playlist id (only
/// playlists that exist on YouTube and were not pre-flagged
/// already-not-found), the ids YouTube answered 404 for (including
/// already-not-found inputs, which are seeded there and still
/// fetched), and — when an auth/quota failure short-circuited the
/// batch — its `StatusInformation` (ERR0013 auth / ERR0014 quota)
/// with prior playlists kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetPlaylistItemsOutcome {
    pub items_by_playlist: HashMap<String, Vec<String>>,
    pub not_found: HashSet<String>,
    pub status_information: Option<StatusInformation>,
}

/// C# `maxResults` page size for both playlist queries.
const MAX_RESULTS: &str = "50";
const PLAYLISTS_MESSAGE: &str = "Could not receive playlists.";
const PLAYLIST_ITEMS_MESSAGE: &str = "Could not receive playlist videos.";
const ADD_TO_PLAYLIST_MESSAGE: &str = "Could not add video to playlist.";
const CREATE_PLAYLIST_MESSAGE: &str = "Could not create playlist.";

/// Outcome of an authenticated request: the response body on success, or the
/// typed HTTP error (status/reason/body) for the caller to classify.
pub(crate) enum AuthenticatedResponse {
    Success(String),
    HttpError(HttpStatusError),
}

/// Sends an already-built authenticated request. Transport failures and
/// cancellation while sending/reading are `Transport`/`Cancelled`;
/// HTTP error statuses are returned as
/// [`AuthenticatedResponse::HttpError`] values, not errors.
pub(crate) async fn execute_authenticated_request(
    builder: reqwest::RequestBuilder,
    cancel: &CancellationToken,
) -> Result<AuthenticatedResponse, YoutubeError> {
    let send = builder.send();
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
        result = send => result,
    }
    .map_err(|e| YoutubeError::Transport(e.to_string()))?;

    let status = response.status();
    let content = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
        result = response.text() => result,
    }
    .map_err(|e| YoutubeError::Transport(e.to_string()))?;

    if status.is_success() {
        Ok(AuthenticatedResponse::Success(content))
    } else {
        Ok(AuthenticatedResponse::HttpError(HttpStatusError::new(
            status.as_u16(),
            status.canonical_reason().unwrap_or_default(),
            Some(content),
        )))
    }
}

/// Runs an authenticated GET for the account on the standard client
/// (via [`TokenService::build_authenticated_request`]). Token-fetch
/// failures surface as the typed [`YoutubeError`] from the token
/// service; see [`execute_authenticated_request`] for the rest.
pub(crate) async fn execute_authenticated_get(
    token_service: &TokenService,
    url: reqwest::Url,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    cancel: &CancellationToken,
) -> Result<AuthenticatedResponse, YoutubeError> {
    let builder = token_service
        .build_authenticated_request(
            reqwest::Method::GET,
            url,
            account_id,
            refresh_token,
            credentials,
            cancel.clone(),
        )
        .await?;
    execute_authenticated_request(builder, cancel).await
}

/// Maps a token-fetch error to the caller's auth [`StatusInformation`]:
/// local auth failures and auth-endpoint HTTP responses (`ApiResponse`)
/// both carried the service's auth code in C#; every other variant
/// propagates as `Err` by the caller. `error.to_status_information`
/// renders the `ApiResponse` arm with the authentication-error flags,
/// matching C#'s `AuthenticationException` creator overload.
pub(crate) fn authentication_status_information(
    error: &YoutubeError,
    code: &str,
    message: &str,
) -> Option<StatusInformation> {
    match error {
        YoutubeError::Auth { .. } | YoutubeError::ApiResponse(_) => {
            Some(error.to_status_information(code, message))
        }
        _ => None,
    }
}

/// Builds an endpoint URL with the given query pairs (in order), values
/// percent-encoded by the URL builder (documented deviation from C#'s
/// unencoded interpolation).
pub(crate) fn build_get_url(
    endpoint: &str,
    pairs: &[(&str, &str)],
) -> Result<reqwest::Url, YoutubeError> {
    let mut url = reqwest::Url::parse(endpoint)
        .map_err(|e| YoutubeError::Parse(format!("Invalid YouTube endpoint: {e}")))?;
    url.query_pairs_mut().extend_pairs(pairs.iter().copied());
    Ok(url)
}

/// Parses a successful response body; malformed JSON propagates as
/// [`YoutubeError::Parse`] (C#'s generic catch rethrew it).
pub(crate) fn parse_json_body<T: serde::de::DeserializeOwned>(
    body: &str,
) -> Result<T, YoutubeError> {
    serde_json::from_str(body).map_err(|e| YoutubeError::Parse(e.to_string()))
}

/// The next page token to request: the response's `nextPageToken` when
/// non-blank and different from the token just used; `None` ends the
/// loop (blank ends it like C#'s `IsNullOrWhiteSpace` check; a repeat
/// of the used token trips the documented same-token safety guard).
fn next_page_token(used: Option<&str>, next: Option<String>) -> Option<String> {
    let next = next?;
    if next.trim().is_empty() {
        return None;
    }
    if used == Some(next.as_str()) {
        return None;
    }
    Some(next)
}

/// Fetches the account's playlists (`part=snippet&mine=true&maxResults=50`,
/// paginated). Auth/quota failures return an outcome carrying the
/// corresponding `StatusInformation` (ERR0015/ERR0016) with any partial
/// list kept; non-quota HTTP, transport, parse, and cancellation
/// failures propagate as `Err`. See the module docs for the full
/// binding semantics and deviations.
#[allow(clippy::too_many_arguments)]
pub async fn get_playlists(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    cancel: CancellationToken,
) -> Result<GetPlaylistsOutcome, YoutubeError> {
    get_playlists_with_endpoint(
        token_service,
        account_id,
        refresh_token,
        credentials,
        PLAYLISTS_ENDPOINT,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn get_playlists_with_endpoint(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    endpoint: &str,
    cancel: CancellationToken,
) -> Result<GetPlaylistsOutcome, YoutubeError> {
    let mut outcome = GetPlaylistsOutcome {
        playlists: Vec::new(),
        status_information: None,
    };
    let mut page_token: Option<String> = None;
    loop {
        let mut pairs: Vec<(&str, &str)> = vec![
            ("part", "snippet"),
            ("mine", "true"),
            ("maxResults", MAX_RESULTS),
        ];
        if let Some(token) = &page_token {
            pairs.push(("pageToken", token.as_str()));
        }
        let url = build_get_url(endpoint, &pairs)?;
        let used_token = page_token.clone();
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
                        Some(error.to_status_information("ERR0016", PLAYLISTS_MESSAGE));
                    return Ok(outcome);
                }
                return Err(error);
            }
            Err(error) => {
                if let Some(status) =
                    authentication_status_information(&error, "ERR0015", PLAYLISTS_MESSAGE)
                {
                    outcome.status_information = Some(status);
                    return Ok(outcome);
                }
                return Err(error);
            }
        };

        let parsed: YoutubePlaylistsGetResponse = parse_json_body(&body)?;
        for item in parsed.items {
            // Robust-reading deviation: skip items missing id/snippet
            // (C# threw via the PlaylistApi constructor / NRE).
            let Some(id) = item.id.filter(|id| !id.trim().is_empty()) else {
                continue;
            };
            let Some(snippet) = item.snippet else {
                continue;
            };
            outcome.playlists.push(PlaylistApi {
                id,
                title: snippet.title.unwrap_or_default(),
            });
        }

        page_token = next_page_token(used_token.as_deref(), parsed.next_page_token);
        if page_token.is_none() {
            break;
        }
    }
    Ok(outcome)
}

/// Outcome of [`create_playlist`]: the created playlist on success
/// (server id + snippet title when present; the command layer
/// registers the REQUEST title instead — design §4.1), or, on an
/// auth/quota failure, the `StatusInformation` to surface
/// (ERR0015 auth / ERR0016 quota, the same codes as
/// [`get_playlists`]). Exactly one of the two fields is `Some`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatePlaylistOutcome {
    pub playlist: Option<PlaylistApi>,
    pub status_information: Option<StatusInformation>,
}

/// Creates a playlist on YouTube
/// (`POST youtube/v3/playlists?part=snippet,status`, JSON body built
/// by [`YoutubePlaylistCreateRequest::new`], `Content-Type:
/// application/json`, standard client via [`TokenService`]).
///
/// Phase 7a §4.1 (new feature, no C# precedent). Error mapping mirrors
/// [`get_playlists`] item-by-item, with the create-specific message:
/// a token-fetch auth failure (`Auth`/`ApiResponse`) becomes ERR0015
/// and a quota HTTP response (body contains `quotaExceeded`) becomes
/// ERR0016, both as outcome `status_information`; every other failure
/// propagates as `Err` — non-quota HTTP (the typed `Http` error),
/// transport, cancellation, and parse failures (including a success
/// response without a usable `id`).
#[allow(clippy::too_many_arguments)]
pub async fn create_playlist(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    title: &str,
    description: Option<&str>,
    privacy: PlaylistPrivacy,
    cancel: CancellationToken,
) -> Result<CreatePlaylistOutcome, YoutubeError> {
    create_playlist_with_endpoint(
        token_service,
        account_id,
        refresh_token,
        credentials,
        title,
        description,
        privacy,
        PLAYLISTS_ENDPOINT,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_playlist_with_endpoint(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    title: &str,
    description: Option<&str>,
    privacy: PlaylistPrivacy,
    endpoint: &str,
    cancel: CancellationToken,
) -> Result<CreatePlaylistOutcome, YoutubeError> {
    let request = YoutubePlaylistCreateRequest::new(
        title,
        description.map(str::to_string),
        privacy,
    );
    let body = serde_json::to_string(&request)
        .map_err(|e| YoutubeError::Parse(e.to_string()))?;
    let url = build_get_url(endpoint, &[("part", "snippet,status")])?;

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
        Ok(builder) => builder.header(CONTENT_TYPE, "application/json").body(body),
        Err(error) => {
            if let Some(status) =
                authentication_status_information(&error, "ERR0015", CREATE_PLAYLIST_MESSAGE)
            {
                return Ok(CreatePlaylistOutcome {
                    playlist: None,
                    status_information: Some(status),
                });
            }
            return Err(error);
        }
    };

    match execute_authenticated_request(builder, &cancel).await {
        Ok(AuthenticatedResponse::Success(body)) => {
            let parsed: YoutubePlaylistCreateResponse = parse_json_body(&body)?;
            let Some(id) = parsed.id.filter(|id| !id.trim().is_empty()) else {
                return Err(YoutubeError::Parse(
                    "Create-playlist response had no playlist id.".to_string(),
                ));
            };
            let title = parsed
                .snippet
                .and_then(|snippet| snippet.title)
                .unwrap_or_default();
            Ok(CreatePlaylistOutcome {
                playlist: Some(PlaylistApi { id, title }),
                status_information: None,
            })
        }
        Ok(AuthenticatedResponse::HttpError(http)) => {
            let error = YoutubeError::Http(http);
            if error.is_quota() {
                let status =
                    error.to_status_information("ERR0016", CREATE_PLAYLIST_MESSAGE);
                return Ok(CreatePlaylistOutcome {
                    playlist: None,
                    status_information: Some(status),
                });
            }
            Err(error)
        }
        Err(error) => {
            if let Some(status) =
                authentication_status_information(&error, "ERR0015", CREATE_PLAYLIST_MESSAGE)
            {
                return Ok(CreatePlaylistOutcome {
                    playlist: None,
                    status_information: Some(status),
                });
            }
            Err(error)
        }
    }
}

/// Fetches every input playlist's video ids (`part=snippet&playlistId=…&
/// maxResults=50`, paginated per playlist), including inputs flagged
/// `already_not_found` (seeded into `not_found`, fetched like any
/// other input, and excluded from the map even on success — C#
/// parity). Returns the per-playlist id lists plus the set of
/// playlist ids YouTube answered 404 for. Auth/quota failures
/// short-circuit with ERR0013/ERR0014 in `status_information`
/// (prior playlists kept, the playlist in flight discarded, any
/// seeded `not_found` entries retained); non-quota HTTP, transport,
/// parse, and cancellation failures propagate as `Err`. See the
/// module docs for the full binding semantics and deviations.
pub async fn get_playlist_items(
    token_service: &TokenService,
    inputs: &[PlaylistItemsInput],
    cancel: CancellationToken,
) -> Result<GetPlaylistItemsOutcome, YoutubeError> {
    get_playlist_items_with_endpoint(token_service, inputs, PLAYLIST_ITEMS_ENDPOINT, cancel).await
}

pub(crate) async fn get_playlist_items_with_endpoint(
    token_service: &TokenService,
    inputs: &[PlaylistItemsInput],
    endpoint: &str,
    cancel: CancellationToken,
) -> Result<GetPlaylistItemsOutcome, YoutubeError> {
    let mut outcome = GetPlaylistItemsOutcome {
        items_by_playlist: HashMap::new(),
        not_found: HashSet::new(),
        status_information: None,
    };
    for input in inputs {
        if input.already_not_found {
            // Seed `not_found` up front (C# parity), then still fetch
            // this playlist like any other: auth/quota below return
            // with the seed retained, non-quota errors propagate
            // `Err`, a 404 keeps the seed, and a success discards the
            // collected items (the flag excluded it from C#'s result
            // dictionary).
            outcome.not_found.insert(input.playlist_id.clone());
        }

        let mut collected: Vec<String> = Vec::new();
        let mut playlist_not_found = false;
        let mut page_token: Option<String> = None;
        loop {
            let mut pairs: Vec<(&str, &str)> = vec![
                ("part", "snippet"),
                ("playlistId", input.playlist_id.as_str()),
                ("maxResults", MAX_RESULTS),
            ];
            if let Some(token) = &page_token {
                pairs.push(("pageToken", token.as_str()));
            }
            let url = build_get_url(endpoint, &pairs)?;
            let used_token = page_token.clone();
            let body = match execute_authenticated_get(
                token_service,
                url,
                input.account_id,
                input.refresh_token.as_deref(),
                (&input.credentials.0, &input.credentials.1),
                &cancel,
            )
            .await
            {
                Ok(AuthenticatedResponse::Success(body)) => body,
                Ok(AuthenticatedResponse::HttpError(http)) if http.status == 404 => {
                    // 404 = playlist no longer exists on YouTube; not an
                    // error, and partial items for it are discarded.
                    playlist_not_found = true;
                    break;
                }
                Ok(AuthenticatedResponse::HttpError(http)) => {
                    let error = YoutubeError::Http(http);
                    if error.is_quota() {
                        outcome.status_information =
                            Some(error.to_status_information("ERR0014", PLAYLIST_ITEMS_MESSAGE));
                        return Ok(outcome);
                    }
                    return Err(error);
                }
                Err(error) => {
                    if let Some(status) =
                        authentication_status_information(&error, "ERR0013", PLAYLIST_ITEMS_MESSAGE)
                    {
                        outcome.status_information = Some(status);
                        return Ok(outcome);
                    }
                    return Err(error);
                }
            };

            let parsed: YoutubePlaylistItemsGetResponse = parse_json_body(&body)?;
            for item in parsed.items {
                // Robust-reading deviation: skip items missing any of
                // snippet/resourceId/videoId (C# dereferenced them).
                if let Some(video_id) = item
                    .snippet
                    .and_then(|snippet| snippet.resource_id)
                    .and_then(|resource_id| resource_id.video_id)
                    .filter(|video_id| !video_id.trim().is_empty())
                {
                    collected.push(video_id);
                }
            }

            page_token = next_page_token(used_token.as_deref(), parsed.next_page_token);
            if page_token.is_none() {
                break;
            }
        }

        if playlist_not_found || input.already_not_found {
            // 404 this round, or pre-flagged already-not-found (seeded
            // above): excluded from the map either way, items discarded.
            outcome.not_found.insert(input.playlist_id.clone());
            outcome.items_by_playlist.remove(&input.playlist_id);
        } else {
            outcome
                .items_by_playlist
                .insert(input.playlist_id.clone(), collected);
            outcome.not_found.remove(&input.playlist_id);
        }
    }
    Ok(outcome)
}

/// Outcome of [`add_to_playlist`]: success flag, the result
/// `StatusInformation` (present only for auth/quota failures — see
/// [`add_to_playlist`] for the C# asymmetry), and the records the
/// caller appends to the upload (the C# `upload.AddStatusInformation`
/// calls; recording into the domain upload stays caller-side).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddToPlaylistOutcome {
    pub success: bool,
    pub status_information: Option<StatusInformation>,
    pub upload_records: Vec<StatusInformation>,
}

fn add_to_playlist_success() -> AddToPlaylistOutcome {
    AddToPlaylistOutcome {
        success: true,
        status_information: None,
        upload_records: Vec::new(),
    }
}

/// Auth/quota failure: the same record goes to both the result and
/// `upload_records` (C# parity).
fn add_to_playlist_failure_both(status: StatusInformation) -> AddToPlaylistOutcome {
    AddToPlaylistOutcome {
        success: false,
        status_information: Some(status.clone()),
        upload_records: vec![status],
    }
}

/// Non-quota/generic failure: the record goes to `upload_records`
/// only; the result `status_information` stays `None` (C# parity).
fn add_to_playlist_failure_upload_only(status: StatusInformation) -> AddToPlaylistOutcome {
    AddToPlaylistOutcome {
        success: false,
        status_information: None,
        upload_records: vec![status],
    }
}

/// Classifies a token-fetch/send error for [`add_to_playlist_with_endpoint`]:
/// cancellation (the token was requested) is a failure with no records;
/// auth failures are ERR0010 in both result and upload records; every
/// other failure is a generic ERR0001 upload-only record.
fn classify_add_to_playlist_error(error: YoutubeError) -> AddToPlaylistOutcome {
    if matches!(error, YoutubeError::Cancelled) {
        return AddToPlaylistOutcome {
            success: false,
            status_information: None,
            upload_records: Vec::new(),
        };
    }
    if let Some(status) =
        authentication_status_information(&error, "ERR0010", ADD_TO_PLAYLIST_MESSAGE)
    {
        return add_to_playlist_failure_both(status);
    }
    add_to_playlist_failure_upload_only(
        error.to_status_information("ERR0001", ADD_TO_PLAYLIST_MESSAGE),
    )
}

/// Adds `video_id` to `playlist_id` on YouTube
/// (`POST youtube/v3/playlistItems?part=snippet`, JSON body built by
/// [`YoutubePlaylistItemPostRequest::new`], `Content-Type:
/// application/json`, standard client via [`TokenService`]).
///
/// Ports the `AddToPlaylistAsync` half of C#
/// `YoutubePlaylistItemService`, including its error-record asymmetry:
///
/// - Precondition unmet (video id missing/blank, or playlist absent —
///   `playlist_id` is `None`): success with no records and no HTTP.
///   A present-but-blank playlist id still attempts the POST, exactly
///   like C# checking only `upload.Playlist != null`.
/// - Auth failure: ERR0010 in both `status_information` and
///   `upload_records`, `success = false`.
/// - Quota HTTP response (body contains `quotaExceeded`): ERR0011 in
///   both, `success = false`.
/// - Non-quota HTTP response: ERR0012 in `upload_records` only
///   (`status_information` stays `None`), `success = false`.
/// - Any other failure (transport, parse): ERR0001 in
///   `upload_records` only, `success = false`.
/// - Cancellation with the token requested: `success = false` with no
///   records at all (a user stop is not a playlist failure).
///
/// Recording into the domain `Upload` stays caller-side: this service
/// only returns the records in `upload_records`.
#[allow(clippy::too_many_arguments)]
pub async fn add_to_playlist(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    video_id: Option<&str>,
    playlist_id: Option<&str>,
    cancel: CancellationToken,
) -> AddToPlaylistOutcome {
    add_to_playlist_with_endpoint(
        token_service,
        account_id,
        refresh_token,
        credentials,
        video_id,
        playlist_id,
        PLAYLIST_ITEMS_ENDPOINT,
        cancel,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn add_to_playlist_with_endpoint(
    token_service: &TokenService,
    account_id: Uuid,
    refresh_token: Option<&str>,
    credentials: (&str, &str),
    video_id: Option<&str>,
    playlist_id: Option<&str>,
    endpoint: &str,
    cancel: CancellationToken,
) -> AddToPlaylistOutcome {
    // C# precondition: non-blank VideoId and a present Playlist object.
    let Some(video_id) = video_id.filter(|id| !id.trim().is_empty()) else {
        return add_to_playlist_success();
    };
    let Some(playlist_id) = playlist_id else {
        return add_to_playlist_success();
    };

    let request = YoutubePlaylistItemPostRequest::new(playlist_id, video_id);
    let body = match serde_json::to_string(&request) {
        Ok(body) => body,
        Err(e) => {
            return add_to_playlist_failure_upload_only(
                YoutubeError::Parse(e.to_string())
                    .to_status_information("ERR0001", ADD_TO_PLAYLIST_MESSAGE),
            );
        }
    };
    let url = match build_get_url(endpoint, &[("part", "snippet")]) {
        Ok(url) => url,
        Err(e) => {
            return add_to_playlist_failure_upload_only(
                e.to_status_information("ERR0001", ADD_TO_PLAYLIST_MESSAGE),
            );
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
        Ok(builder) => builder.header(CONTENT_TYPE, "application/json").body(body),
        Err(error) => return classify_add_to_playlist_error(error),
    };

    match execute_authenticated_request(builder, &cancel).await {
        Ok(AuthenticatedResponse::Success(_)) => add_to_playlist_success(),
        Ok(AuthenticatedResponse::HttpError(http)) => {
            let error = YoutubeError::Http(http);
            if error.is_quota() {
                add_to_playlist_failure_both(
                    error.to_status_information("ERR0011", ADD_TO_PLAYLIST_MESSAGE),
                )
            } else {
                // C# asymmetry: non-quota HTTP records ERR0012 on the
                // upload only; the result status stays None.
                add_to_playlist_failure_upload_only(
                    error.to_status_information("ERR0012", ADD_TO_PLAYLIST_MESSAGE),
                )
            }
        }
        Err(error) => classify_add_to_playlist_error(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::error::HttpStatusError;
    use wiremock::matchers::{body_string_contains, method, path, query_param};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    const ACCOUNT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const CREDS: (&str, &str) = ("test-client-id", "test-client-secret");
    const QUOTA_BODY: &str = "{\"error\":{\"message\":\"quotaExceeded\"}}";

    fn account_id() -> Uuid {
        Uuid::parse_str(ACCOUNT).unwrap()
    }

    fn input(playlist_id: &str) -> PlaylistItemsInput {
        PlaylistItemsInput {
            playlist_id: playlist_id.to_string(),
            account_id: account_id(),
            refresh_token: Some("test-refresh-token".to_string()),
            credentials: (CREDS.0.to_string(), CREDS.1.to_string()),
            already_not_found: false,
        }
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

    fn playlists_endpoint(server: &MockServer) -> String {
        format!("{}/youtube/v3/playlists", server.uri())
    }

    fn playlist_items_endpoint(server: &MockServer) -> String {
        format!("{}/youtube/v3/playlistItems", server.uri())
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

    async fn mount_playlists_page(
        server: &MockServer,
        page_token: Option<&str>,
        status: u16,
        body: serde_json::Value,
    ) {
        let mock = Mock::given(method("GET")).and(path("/youtube/v3/playlists"));
        let mock = match page_token {
            Some(token) => mock.and(query_param("pageToken", token)),
            None => mock,
        };
        mock.respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(server)
            .await;
    }

    async fn mount_playlist_items_page(
        server: &MockServer,
        playlist_id: &str,
        page_token: Option<&str>,
        status: u16,
        body: serde_json::Value,
    ) {
        let mock = Mock::given(method("GET"))
            .and(path("/youtube/v3/playlistItems"))
            .and(query_param("playlistId", playlist_id));
        let mock = match page_token {
            Some(token) => mock.and(query_param("pageToken", token)),
            None => mock,
        };
        mock.respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn get_playlists_two_pages_collects_both_and_sends_csharp_query_params() {
        let server = token_server().await;
        // Wiremock matches the earliest-mounted matching mock, so the
        // pageToken-specific page-2 mock mounts before the generic
        // first-page mock (which would also match page 2's request).
        mount_playlists_page(
            &server,
            Some("TOKEN2"),
            200,
            serde_json::json!({"items":[{"id":"PL3","snippet":{"title":"Third"}}]}),
        )
        .await;
        mount_playlists_page(
            &server,
            None,
            200,
            serde_json::json!({
                "items": [
                    {"id":"PL1","snippet":{"title":"First"}},
                    {"id":"PL2","snippet":{"title":"Second"}}
                ],
                "nextPageToken": "TOKEN2"
            }),
        )
        .await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.status_information, None);
        assert_eq!(
            outcome.playlists,
            vec![
                PlaylistApi {
                    id: "PL1".to_string(),
                    title: "First".to_string()
                },
                PlaylistApi {
                    id: "PL2".to_string(),
                    title: "Second".to_string()
                },
                PlaylistApi {
                    id: "PL3".to_string(),
                    title: "Third".to_string()
                },
            ]
        );
        let requests = requests_to(&server, "/youtube/v3/playlists").await;
        assert_eq!(requests.len(), 2);
        assert_eq!(
            query_param_value(&requests[0], "part").as_deref(),
            Some("snippet")
        );
        assert_eq!(
            query_param_value(&requests[0], "mine").as_deref(),
            Some("true")
        );
        assert_eq!(
            query_param_value(&requests[0], "maxResults").as_deref(),
            Some("50")
        );
        assert_eq!(query_param_value(&requests[0], "pageToken"), None);
        assert_eq!(
            query_param_value(&requests[1], "pageToken").as_deref(),
            Some("TOKEN2")
        );
    }

    #[tokio::test]
    async fn get_playlists_same_token_loop_guard_stops() {
        let server = token_server().await;
        // Page-2-specific mock first (earliest-mounted wins in wiremock).
        mount_playlists_page(
            &server,
            Some("LOOP"),
            200,
            serde_json::json!({
                "items":[{"id":"PL2","snippet":{"title":"Second"}}],
                "nextPageToken":"LOOP"
            }),
        )
        .await;
        mount_playlists_page(
            &server,
            None,
            200,
            serde_json::json!({
                "items":[{"id":"PL1","snippet":{"title":"First"}}],
                "nextPageToken":"LOOP"
            }),
        )
        .await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(
            outcome.playlists,
            vec![
                PlaylistApi {
                    id: "PL1".to_string(),
                    title: "First".to_string()
                },
                PlaylistApi {
                    id: "PL2".to_string(),
                    title: "Second".to_string()
                },
            ]
        );
        assert_eq!(requests_to(&server, "/youtube/v3/playlists").await.len(), 2);
    }

    #[tokio::test]
    async fn get_playlists_quota_on_second_page_keeps_partial_and_carries_err0016() {
        let server = token_server().await;
        // Quota page-2 mock first (earliest-mounted wins in wiremock).
        Mock::given(method("GET"))
            .and(path("/youtube/v3/playlists"))
            .and(query_param("pageToken", "TOKEN2"))
            .respond_with(ResponseTemplate::new(403).set_body_string(QUOTA_BODY))
            .mount(&server)
            .await;
        mount_playlists_page(
            &server,
            None,
            200,
            serde_json::json!({
                "items":[{"id":"PL1","snippet":{"title":"First"}}],
                "nextPageToken":"TOKEN2"
            }),
        )
        .await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(
            outcome.playlists,
            vec![PlaylistApi {
                id: "PL1".to_string(),
                title: "First".to_string()
            }]
        );
        let status = outcome.status_information.expect("quota status");
        assert_eq!(status.code, "ERR0016");
        assert!(status.is_quota_error(), "{}", status.message);
    }

    #[tokio::test]
    async fn get_playlists_auth_failure_carries_err0015() {
        let server = failing_token_server().await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(outcome.playlists.is_empty());
        let status = outcome.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0015");
        assert!(status.is_authentication_error(), "{}", status.message);
        assert!(
            status.message.contains("Could not receive playlists."),
            "{}",
            status.message
        );
    }

    #[tokio::test]
    async fn get_playlists_non_quota_500_is_err() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/playlists"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        let service = token_service(&server);

        let error = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        match error {
            YoutubeError::Http(http) => {
                assert_eq!(http.status, 500);
                assert!(!http.is_quota());
                assert_eq!(
                    http,
                    HttpStatusError::new(500, "Internal Server Error", Some("boom".to_string()))
                );
            }
            other => panic!("expected Http error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn get_playlists_items_missing_is_empty() {
        let server = token_server().await;
        mount_playlists_page(
            &server,
            None,
            200,
            serde_json::json!({"kind":"youtube#playlistListResponse","pageInfo":{"totalResults":0}}),
        )
        .await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();
        assert!(outcome.playlists.is_empty());
        assert_eq!(outcome.status_information, None);
    }

    #[tokio::test]
    async fn get_playlists_items_null_is_empty() {
        let server = token_server().await;
        mount_playlists_page(&server, None, 200, serde_json::json!({"items":null})).await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();
        assert!(outcome.playlists.is_empty());
        assert_eq!(outcome.status_information, None);
    }

    #[tokio::test]
    async fn get_playlists_skips_items_missing_id_or_snippet() {
        let server = token_server().await;
        mount_playlists_page(
            &server,
            None,
            200,
            serde_json::json!({"items":[
                {"id":"PL1","snippet":{"title":"First"}},
                {"id":"PL2"},
                {"snippet":{"title":"No id"}},
                {"id":"PL3","snippet":{}}
            ]}),
        )
        .await;
        let service = token_service(&server);

        let outcome = get_playlists_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(
            outcome.playlists,
            vec![
                PlaylistApi {
                    id: "PL1".to_string(),
                    title: "First".to_string()
                },
                PlaylistApi {
                    id: "PL3".to_string(),
                    title: String::new()
                },
            ]
        );
    }

    #[tokio::test]
    async fn get_playlist_items_404_not_found_other_playlist_still_processed() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/playlistItems"))
            .and(query_param("playlistId", "PL-missing"))
            .respond_with(ResponseTemplate::new(404).set_body_string("not found"))
            .mount(&server)
            .await;
        mount_playlist_items_page(
            &server,
            "PL-ok",
            None,
            200,
            serde_json::json!({"items":[
                {"snippet":{"resourceId":{"videoId":"v1"}}},
                {"snippet":{"resourceId":{"videoId":"v2"}}}
            ]}),
        )
        .await;
        let service = token_service(&server);
        let inputs = vec![input("PL-missing"), input("PL-ok")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.status_information, None);
        assert_eq!(outcome.not_found, HashSet::from(["PL-missing".to_string()]));
        assert_eq!(
            outcome.items_by_playlist.get("PL-ok"),
            Some(&vec!["v1".to_string(), "v2".to_string()])
        );
        assert!(!outcome.items_by_playlist.contains_key("PL-missing"));
    }

    #[tokio::test]
    async fn get_playlist_items_already_not_found_fetched_but_excluded_from_map() {
        // C# parity: a pre-flagged playlist IS fetched; on success its
        // items are discarded (flag excluded it from the dictionary)
        // and it stays seeded in `not_found`.
        let server = token_server().await;
        mount_playlist_items_page(
            &server,
            "PL-gone",
            None,
            200,
            serde_json::json!({"items":[{"snippet":{"resourceId":{"videoId":"v-gone"}}}]}),
        )
        .await;
        mount_playlist_items_page(
            &server,
            "PL-ok",
            None,
            200,
            serde_json::json!({"items":[{"snippet":{"resourceId":{"videoId":"v1"}}}]}),
        )
        .await;
        let service = token_service(&server);
        let mut gone = input("PL-gone");
        gone.already_not_found = true;
        let inputs = vec![gone, input("PL-ok")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.status_information, None);
        assert!(outcome.not_found.contains("PL-gone"));
        assert!(!outcome.items_by_playlist.contains_key("PL-gone"));
        assert!(outcome.items_by_playlist.contains_key("PL-ok"));
        // Both inputs were fetched, including the already-not-found one.
        let requests = requests_to(&server, "/youtube/v3/playlistItems").await;
        assert_eq!(requests.len(), 2);
        let fetched_ids: Vec<Option<String>> = requests
            .iter()
            .map(|request| query_param_value(request, "playlistId"))
            .collect();
        assert_eq!(
            fetched_ids,
            vec![Some("PL-gone".to_string()), Some("PL-ok".to_string())]
        );
    }

    #[tokio::test]
    async fn get_playlist_items_already_not_found_auth_failure_short_circuits_err0013() {
        // C# parity pin (mixed failure): the pre-flagged playlist's
        // token fetch fails (401 for its account's refresh token), so
        // the whole batch short-circuits with ERR0013 — the following
        // valid playlist is NOT processed — while the seeded
        // `not_found` entry is retained.
        let server = MockServer::start().await;
        // Bad-account token mock first (earliest-mounted wins in wiremock).
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("bad-refresh-token"))
            .respond_with(ResponseTemplate::new(401).set_body_string("bad credentials"))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.query-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        // The valid playlist WOULD succeed if it were ever fetched.
        mount_playlist_items_page(
            &server,
            "PL-ok",
            None,
            200,
            serde_json::json!({"items":[{"snippet":{"resourceId":{"videoId":"v1"}}}]}),
        )
        .await;
        let service = token_service(&server);

        let bad_account = Uuid::parse_str("99999999-8888-7777-6666-555555555555").unwrap();
        let mut gone = input("PL-gone");
        gone.account_id = bad_account;
        gone.refresh_token = Some("bad-refresh-token".to_string());
        gone.already_not_found = true;
        let inputs = vec![gone, input("PL-ok")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        let status = outcome.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0013");
        assert!(status.is_authentication_error(), "{}", status.message);
        assert!(outcome.not_found.contains("PL-gone"));
        assert!(!outcome.items_by_playlist.contains_key("PL-ok"));
        assert!(!outcome.items_by_playlist.contains_key("PL-gone"));
        // Short-circuit: neither playlist's items were ever requested.
        assert_eq!(
            requests_to(&server, "/youtube/v3/playlistItems")
                .await
                .len(),
            0
        );
    }

    #[tokio::test]
    async fn get_playlist_items_already_not_found_500_is_err() {
        // C# parity pin (mixed failure): a non-quota 500 on the
        // pre-flagged playlist propagates as overall `Err`, exactly
        // like any other input; the following playlist is not fetched.
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/playlistItems"))
            .and(query_param("playlistId", "PL-gone"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        mount_playlist_items_page(
            &server,
            "PL-ok",
            None,
            200,
            serde_json::json!({"items":[{"snippet":{"resourceId":{"videoId":"v1"}}}]}),
        )
        .await;
        let service = token_service(&server);
        let mut gone = input("PL-gone");
        gone.already_not_found = true;
        let inputs = vec![gone, input("PL-ok")];

        let error = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert!(
            matches!(&error, YoutubeError::Http(http) if http.status == 500),
            "{error:?}"
        );
        assert_eq!(
            requests_to(&server, "/youtube/v3/playlistItems")
                .await
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn get_playlist_items_pagination_skips_missing_nested_items() {
        let server = token_server().await;
        // Page-2-specific mock first (earliest-mounted wins in wiremock).
        mount_playlist_items_page(
            &server,
            "PL-ok",
            Some("PAGE2"),
            200,
            serde_json::json!({"items":[{"snippet":{"resourceId":{"videoId":"v2"}}}]}),
        )
        .await;
        mount_playlist_items_page(
            &server,
            "PL-ok",
            None,
            200,
            serde_json::json!({
                "items":[
                    {"snippet":{"resourceId":{"videoId":"v1"}}},
                    {},
                    {"snippet":{}},
                    {"snippet":{"resourceId":{}}}
                ],
                "nextPageToken":"PAGE2"
            }),
        )
        .await;
        let service = token_service(&server);
        let inputs = vec![input("PL-ok")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(
            outcome.items_by_playlist.get("PL-ok"),
            Some(&vec!["v1".to_string(), "v2".to_string()])
        );
        let requests = requests_to(&server, "/youtube/v3/playlistItems").await;
        assert_eq!(requests.len(), 2);
        assert_eq!(
            query_param_value(&requests[0], "part").as_deref(),
            Some("snippet")
        );
        assert_eq!(
            query_param_value(&requests[0], "playlistId").as_deref(),
            Some("PL-ok")
        );
        assert_eq!(
            query_param_value(&requests[0], "maxResults").as_deref(),
            Some("50")
        );
    }

    #[tokio::test]
    async fn get_playlist_items_quota_keeps_prior_discards_current_err0014() {
        let server = token_server().await;
        mount_playlist_items_page(
            &server,
            "PL-ok",
            None,
            200,
            serde_json::json!({"items":[{"snippet":{"resourceId":{"videoId":"v1"}}}]}),
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/playlistItems"))
            .and(query_param("playlistId", "PL-bad"))
            .respond_with(ResponseTemplate::new(403).set_body_string(QUOTA_BODY))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let inputs = vec![input("PL-ok"), input("PL-bad")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(outcome.items_by_playlist.contains_key("PL-ok"));
        assert!(!outcome.items_by_playlist.contains_key("PL-bad"));
        assert!(!outcome.not_found.contains("PL-bad"));
        let status = outcome.status_information.expect("quota status");
        assert_eq!(status.code, "ERR0014");
        assert!(status.is_quota_error(), "{}", status.message);
    }

    #[tokio::test]
    async fn get_playlist_items_auth_failure_carries_err0013() {
        let server = failing_token_server().await;
        let service = token_service(&server);
        let inputs = vec![input("PL-ok")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert!(outcome.items_by_playlist.is_empty());
        let status = outcome.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0013");
        assert!(status.is_authentication_error(), "{}", status.message);
    }

    #[tokio::test]
    async fn get_playlist_items_non_quota_500_is_err() {
        let server = token_server().await;
        Mock::given(method("GET"))
            .and(path("/youtube/v3/playlistItems"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        let service = token_service(&server);
        let inputs = vec![input("PL-ok")];

        let error = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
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
    async fn get_playlist_items_missing_items_yields_empty_entry() {
        let server = token_server().await;
        mount_playlist_items_page(
            &server,
            "PL-empty",
            None,
            200,
            serde_json::json!({"kind":"youtube#playlistItemListResponse"}),
        )
        .await;
        let service = token_service(&server);
        let inputs = vec![input("PL-empty")];

        let outcome = get_playlist_items_with_endpoint(
            &service,
            &inputs,
            &playlist_items_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.items_by_playlist.get("PL-empty"), Some(&Vec::new()));
        assert!(outcome.not_found.is_empty());
        assert_eq!(outcome.status_information, None);
    }

    #[test]
    fn playlist_items_input_debug_redacts_secrets() {
        let debug = format!("{:?}", input("PL1"));
        assert!(!debug.contains("test-refresh-token"), "{debug}");
        assert!(!debug.contains(CREDS.1), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }

    fn playlist_items_post_endpoint(server: &MockServer) -> String {
        format!("{}/youtube/v3/playlistItems", server.uri())
    }

    async fn mount_add_to_playlist(server: &MockServer, status: u16, body: &str) {
        Mock::given(method("POST"))
            .and(path("/youtube/v3/playlistItems"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body.to_string()))
            .mount(server)
            .await;
    }

    fn header_value(request: &Request, name: &str) -> Option<String> {
        request
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    #[tokio::test]
    async fn add_to_playlist_precondition_skips_no_http() {
        let server = token_server().await;
        mount_add_to_playlist(&server, 200, "{}").await;
        let service = token_service(&server);

        // Blank/missing video id, or playlist absent: success, no records.
        for (video_id, playlist_id) in [
            (None, Some("PL123")),
            (Some("   "), Some("PL123")),
            (Some("vid456"), None),
        ] {
            let outcome = add_to_playlist_with_endpoint(
                &service,
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                video_id,
                playlist_id,
                &playlist_items_post_endpoint(&server),
                CancellationToken::new(),
            )
            .await;
            assert!(outcome.success, "{video_id:?}/{playlist_id:?}");
            assert_eq!(outcome.status_information, None);
            assert!(outcome.upload_records.is_empty());
        }
        assert_eq!(
            requests_to(&server, "/youtube/v3/playlistItems")
                .await
                .len(),
            0
        );
        // No token fetch either: the precondition short-circuits before auth.
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn add_to_playlist_success_posts_json_body_with_constant_kind() {
        let server = token_server().await;
        mount_add_to_playlist(&server, 200, "{}").await;
        let service = token_service(&server);

        let outcome = add_to_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid456"),
            Some("PL123"),
            &playlist_items_post_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(outcome.success);
        assert_eq!(outcome.status_information, None);
        assert!(outcome.upload_records.is_empty());

        let requests = requests_to(&server, "/youtube/v3/playlistItems").await;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, wiremock::http::Method::POST);
        assert_eq!(
            query_param_value(&requests[0], "part").as_deref(),
            Some("snippet")
        );
        assert_eq!(
            header_value(&requests[0], "content-type").as_deref(),
            Some("application/json")
        );
        assert_eq!(
            header_value(&requests[0], "authorization").as_deref(),
            Some("Bearer ya29.query-token")
        );
        assert_eq!(
            String::from_utf8(requests[0].body.clone()).unwrap(),
            "{\"snippet\":{\"playlistId\":\"PL123\",\"resourceId\":{\"kind\":\"youtube#video\",\"videoId\":\"vid456\"}}}"
        );
    }

    #[tokio::test]
    async fn add_to_playlist_auth_failure_records_both_err0010() {
        let server = failing_token_server().await;
        let service = token_service(&server);

        let outcome = add_to_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid456"),
            Some("PL123"),
            &playlist_items_post_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        let status = outcome.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0010");
        assert!(status.is_authentication_error(), "{}", status.message);
        assert!(
            status.message.contains("Could not add video to playlist."),
            "{}",
            status.message
        );
        assert_eq!(outcome.upload_records, vec![status]);
    }

    #[tokio::test]
    async fn add_to_playlist_quota_http_records_both_err0011() {
        let server = token_server().await;
        mount_add_to_playlist(&server, 403, QUOTA_BODY).await;
        let service = token_service(&server);

        let outcome = add_to_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid456"),
            Some("PL123"),
            &playlist_items_post_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        let status = outcome.status_information.expect("quota status");
        assert_eq!(status.code, "ERR0011");
        assert!(status.is_quota_error(), "{}", status.message);
        assert_eq!(outcome.upload_records, vec![status]);
    }

    #[tokio::test]
    async fn add_to_playlist_non_quota_http_records_upload_only_err0012() {
        let server = token_server().await;
        mount_add_to_playlist(&server, 500, "boom").await;
        let service = token_service(&server);

        let outcome = add_to_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid456"),
            Some("PL123"),
            &playlist_items_post_endpoint(&server),
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        // C# asymmetry: the result's StatusInformation stays None.
        assert_eq!(outcome.status_information, None);
        assert_eq!(outcome.upload_records.len(), 1);
        let record = &outcome.upload_records[0];
        assert_eq!(record.code, "ERR0012");
        assert!(!record.is_quota_error(), "{}", record.message);
        assert!(record.message.contains("500"), "{}", record.message);
    }

    #[tokio::test]
    async fn add_to_playlist_generic_transport_records_upload_only_err0001() {
        let server = token_server().await;
        let service = token_service(&server);

        let outcome = add_to_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid456"),
            Some("PL123"),
            "http://127.0.0.1:1/youtube/v3/playlistItems",
            CancellationToken::new(),
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.status_information, None);
        assert_eq!(outcome.upload_records.len(), 1);
        assert_eq!(outcome.upload_records[0].code, "ERR0001");
    }

    #[tokio::test]
    async fn add_to_playlist_cancelled_no_records() {
        let server = token_server().await;
        mount_add_to_playlist(&server, 200, "{}").await;
        let service = token_service(&server);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let outcome = add_to_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            Some("vid456"),
            Some("PL123"),
            &playlist_items_post_endpoint(&server),
            cancel,
        )
        .await;

        assert!(!outcome.success);
        assert_eq!(outcome.status_information, None);
        assert!(outcome.upload_records.is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    // --- Phase 7a: create_playlist (POST youtube/v3/playlists) ---

    async fn mount_create_playlist(server: &MockServer, status: u16, body: &str) {
        Mock::given(method("POST"))
            .and(path("/youtube/v3/playlists"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body.to_string()))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn create_playlist_success_posts_snippet_status_and_returns_server_id_and_title() {
        let server = token_server().await;
        mount_create_playlist(
            &server,
            200,
            "{\"id\":\"PL-new\",\"snippet\":{\"title\":\"Server Title\",\"description\":\"d\"}}",
        )
        .await;
        let service = token_service(&server);

        let outcome = create_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            "Request Title",
            Some("A description"),
            PlaylistPrivacy::Unlisted,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.status_information, None);
        assert_eq!(
            outcome.playlist,
            Some(PlaylistApi {
                id: "PL-new".to_string(),
                title: "Server Title".to_string()
            })
        );

        let requests = requests_to(&server, "/youtube/v3/playlists").await;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, wiremock::http::Method::POST);
        assert_eq!(
            query_param_value(&requests[0], "part").as_deref(),
            Some("snippet,status")
        );
        assert_eq!(
            header_value(&requests[0], "content-type").as_deref(),
            Some("application/json")
        );
        let body: serde_json::Value =
            serde_json::from_str(&String::from_utf8(requests[0].body.clone()).unwrap()).unwrap();
        assert_eq!(body["snippet"]["title"], "Request Title");
        assert_eq!(body["snippet"]["description"], "A description");
        assert_eq!(body["status"]["privacyStatus"], "unlisted");
    }

    #[tokio::test]
    async fn create_playlist_quota_403_carries_err0016() {
        let server = token_server().await;
        mount_create_playlist(&server, 403, QUOTA_BODY).await;
        let service = token_service(&server);

        let outcome = create_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            "Request Title",
            None,
            PlaylistPrivacy::Private,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.playlist, None);
        let status = outcome.status_information.expect("quota status");
        assert_eq!(status.code, "ERR0016");
        assert!(status.is_quota_error(), "{}", status.message);
        assert!(
            status.message.contains("Could not create playlist."),
            "{}",
            status.message
        );
    }

    #[tokio::test]
    async fn create_playlist_auth_failure_carries_err0015() {
        let server = failing_token_server().await;
        let service = token_service(&server);

        let outcome = create_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            "Request Title",
            None,
            PlaylistPrivacy::Private,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.playlist, None);
        let status = outcome.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0015");
        assert!(status.is_authentication_error(), "{}", status.message);
        assert!(
            status.message.contains("Could not create playlist."),
            "{}",
            status.message
        );
    }

    #[tokio::test]
    async fn create_playlist_non_quota_500_is_err() {
        let server = token_server().await;
        mount_create_playlist(&server, 500, "boom").await;
        let service = token_service(&server);

        let error = create_playlist_with_endpoint(
            &service,
            account_id(),
            Some("test-refresh-token"),
            CREDS,
            "Request Title",
            None,
            PlaylistPrivacy::Private,
            &playlists_endpoint(&server),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

        assert!(
            matches!(&error, YoutubeError::Http(http) if http.status == 500),
            "{error:?}"
        );
    }
}
