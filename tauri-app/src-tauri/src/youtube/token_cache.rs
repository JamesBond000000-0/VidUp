//! Token cache service: caches access tokens per account and fetches
//! fresh ones through the OAuth token endpoint when needed.
//!
//! Ports `VidUp.Youtube/Http/HttpHelper.cs` (`ensureAccessTokenAsync`,
//! `ClearAccessTokens`, `RemoveAccessToken`, the authenticated-request
//! helpers) and the refresh-token fetch in
//! `VidUp.Youtube/AuthenticationService/YoutubeAuthentication.cs`
//! (`GetNewAccessTokenAsync`). Task 4's `AuthService` implements only
//! the interactive code exchange, not this refresh POST, so the fetch
//! lives here; it reuses Task 2's token-response parser and Task 1's
//! typed errors (deviation 1: HTTP error responses from the auth
//! endpoint are `ApiResponse`, local/transport failures are `Auth`
//! wrapping the C# cause description, parse failures stay `Parse`).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use reqwest::header::{AUTHORIZATION, HeaderValue};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::youtube::auth::{TOKEN_ENDPOINT, TokenCacheRemover};
use crate::youtube::client;
use crate::youtube::error::{HttpStatusError, YoutubeError};
use crate::youtube::token::{AccessToken, parse_access_token_response};

/// How close to expiry a cached token may be before it is refetched
/// (C# `oneMinute`): refetch when `expiry - now < 60s` strictly, so a
/// token with exactly 60 seconds remaining is still valid.
pub const TOKEN_REFRESH_MARGIN: Duration = Duration::from_secs(60);

fn lock_cache(
    cache: &Mutex<HashMap<Uuid, AccessToken>>,
) -> MutexGuard<'_, HashMap<Uuid, AccessToken>> {
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether `expiry` needs a refetch at `now`: missing-past expiry, or
/// `expiry - now < TOKEN_REFRESH_MARGIN` (strict), exactly like the C#
/// `accessToken.Expiry - DateTime.Now < oneMinute` check.
fn token_needs_refetch(expiry: Instant, now: Instant) -> bool {
    match expiry.checked_duration_since(now) {
        Some(remaining) => remaining < TOKEN_REFRESH_MARGIN,
        // Expiry is already in the past: `expiry - now` is negative.
        None => true,
    }
}

/// Local auth error wrapping a non-HTTP cause, C# generic-catch style
/// (`AuthenticationException("Error on getting access token.", e, false)`),
/// mirroring the helper in `auth.rs`.
fn auth_with_cause(context: &str, cause_type: &str, cause: &dyn std::error::Error) -> YoutubeError {
    YoutubeError::auth_with_inner(context.to_string(), cause_type, &cause.to_string())
}

/// Caches access tokens per account and fetches new ones from the
/// token endpoint on demand.
///
/// Concurrency (C# BUG-16 fix, `HttpHelper.ensureAccessTokenAsync`):
/// one fetch gate (a 1-permit semaphore) serializes the whole
/// check→fetch→store sequence for ALL accounts, so parallel callers
/// never fetch twice for the same gap nor observe a half-updated
/// cache. The cache map itself is locked only briefly (lookup and
/// store), never across the network fetch. [`TokenService::clear_all`]
/// and [`TokenService::remove`] deliberately do NOT take the gate
/// (C# parity): a fetch already in flight when they run will store
/// its token afterwards, re-caching an account whose entry was just
/// cleared — the same re-cache race the C# `ConcurrentDictionary`
/// had, retained intentionally.
///
/// Documented deviation from C#: the C# cache is keyed by
/// `YoutubeAccount` reference identity; here the key is the account
/// [`Uuid`], so any caller holding the same GUID shares the entry.
pub struct TokenService {
    standard_client: reqwest::Client,
    upload_client: reqwest::Client,
    token_endpoint: String,
    cache: Mutex<HashMap<Uuid, AccessToken>>,
    fetch_gate: Semaphore,
}

impl Default for TokenService {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenService {
    /// Production service: Google token endpoint, shared clients.
    pub fn new() -> Self {
        Self::with_token_endpoint(TOKEN_ENDPOINT)
    }

    pub(crate) fn with_token_endpoint(token_endpoint: impl Into<String>) -> Self {
        Self {
            standard_client: client::standard_client(),
            upload_client: client::upload_client(),
            token_endpoint: token_endpoint.into(),
            cache: Mutex::new(HashMap::new()),
            fetch_gate: Semaphore::new(1),
        }
    }

    /// The shared standard (100 s timeout) client.
    pub fn standard_client(&self) -> &reqwest::Client {
        &self.standard_client
    }

    /// The shared upload (infinite timeout) client.
    pub fn upload_client(&self) -> &reqwest::Client {
        &self.upload_client
    }

    /// Returns a usable access token for `account_id`: the cached one
    /// when present and not within [`TOKEN_REFRESH_MARGIN`] of expiry,
    /// otherwise a freshly fetched one (stored in the cache first).
    /// A just-fetched token is returned as-is even when it is already
    /// within the margin (C# parity: the fetch result is not
    /// re-checked). `credentials` is the resolved
    /// `(client_id, client_secret)` pair. Cancellation is honoured
    /// while waiting for the fetch gate and while fetching.
    pub async fn ensure_access_token(
        &self,
        account_id: Uuid,
        refresh_token: Option<&str>,
        credentials: (&str, &str),
        cancel: CancellationToken,
    ) -> Result<AccessToken, YoutubeError> {
        // One gate for ALL accounts serializes check→fetch→store (C#
        // `accessTokenSemaphore`); cancellation while waiting for the
        // gate surfaces as Cancelled before any cache check, like C#'s
        // `SemaphoreSlim.WaitAsync(cancellationToken)`. The semaphore
        // is never closed, so the acquire error arm is defensive only.
        let permit = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
            permit = self.fetch_gate.acquire() => permit,
        }
        .map_err(|_| YoutubeError::auth("Token fetch gate is closed."))?;
        let _permit = permit;

        // Cache lookup under a brief lock; the map lock is released
        // before the network fetch so clear/remove never block on it.
        {
            let cache = lock_cache(&self.cache);
            if let Some(cached) = cache.get(&account_id)
                && !token_needs_refetch(cached.expiry, Instant::now())
            {
                return Ok(cached.clone());
            }
        }

        // Fetch without holding the map lock, then store under the
        // gate. A concurrent clear/remove during the fetch does not
        // take the gate (C# parity), so this store may re-cache an
        // entry that was just cleared — the documented retained race.
        // The fetched token is returned as-is, even if already within
        // the refresh margin (it is not re-checked here).
        let fetched = self
            .fetch_access_token(refresh_token, credentials, &cancel)
            .await?;
        lock_cache(&self.cache).insert(account_id, fetched.clone());
        Ok(fetched)
    }

    /// The refresh-token POST ported from C#
    /// `YoutubeAuthentication.GetNewAccessTokenAsync` (Task 4's
    /// `AuthService` implements only the code exchange, so there is no
    /// existing refresh machinery to reuse): a missing/blank refresh
    /// token is a local Auth error before any HTTP, field order is
    /// `refresh_token`, `client_id`, `client_secret`,
    /// `grant_type=refresh_token`, a non-success status is
    /// `ApiResponse`, transport failures while authenticating are
    /// `Auth` wrapping the cause, cancellation is `Cancelled`, and a
    /// successful body is parsed by Task 2's parser (`Parse` errors
    /// surface as-is under the typed-error deviation).
    async fn fetch_access_token(
        &self,
        refresh_token: Option<&str>,
        credentials: (&str, &str),
        cancel: &CancellationToken,
    ) -> Result<AccessToken, YoutubeError> {
        let Some(refresh_token) = refresh_token.filter(|token| !token.trim().is_empty()) else {
            return Err(YoutubeError::auth_with_inner(
                "Error on getting access token.",
                "ArgumentException",
                "RefreshToken must not be null. Sign in first.",
            ));
        };
        let (client_id, client_secret) = credentials;
        let form: [(&str, &str); 4] = [
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("grant_type", "refresh_token"),
        ];

        let send = self
            .standard_client
            .post(&self.token_endpoint)
            .form(&form)
            .send();
        let response = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
            result = send => result,
        }
        .map_err(|e| auth_with_cause("Error on getting access token.", "reqwest::Error", &e))?;

        let status = response.status();
        let content = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
            result = response.text() => result,
        }
        .map_err(|e| auth_with_cause("Error on getting access token.", "reqwest::Error", &e))?;

        if !status.is_success() {
            return Err(YoutubeError::ApiResponse(HttpStatusError::new(
                status.as_u16(),
                status.canonical_reason().unwrap_or_default(),
                Some(content),
            )));
        }

        parse_access_token_response(&content, Instant::now())
    }

    /// The `Authorization: Bearer <token>` header value for an access
    /// token, marked sensitive so `Debug` output redacts it.
    pub fn bearer_header(access_token: &AccessToken) -> Result<HeaderValue, YoutubeError> {
        let mut header =
            HeaderValue::from_str(&format!("Bearer {}", access_token.token)).map_err(|e| {
                YoutubeError::Parse(format!(
                    "Invalid access token for Authorization header: {e}"
                ))
            })?;
        header.set_sensitive(true);
        Ok(header)
    }

    /// Builds a request with `method`/`url` and a valid `Authorization`
    /// header for the account (fetching/caching a token as needed), on
    /// the standard client.
    pub async fn build_authenticated_request(
        &self,
        method: reqwest::Method,
        url: impl reqwest::IntoUrl,
        account_id: Uuid,
        refresh_token: Option<&str>,
        credentials: (&str, &str),
        cancel: CancellationToken,
    ) -> Result<reqwest::RequestBuilder, YoutubeError> {
        let access_token = self
            .ensure_access_token(account_id, refresh_token, credentials, cancel)
            .await?;
        Ok(self
            .standard_client
            .request(method, url)
            .header(AUTHORIZATION, Self::bearer_header(&access_token)?))
    }

    /// Drops every cached access token. Does NOT take the fetch gate
    /// (C# `HttpHelper.ClearAccessTokens` parity; see the type docs
    /// for the retained re-cache race).
    pub fn clear_all(&self) {
        lock_cache(&self.cache).clear();
    }

    /// Drops the cached access token for `account_id`; an unknown
    /// account is a no-op. Does NOT take the fetch gate (C#
    /// `HttpHelper.RemoveAccessToken` parity).
    pub fn remove(&self, account_id: Uuid) {
        // `HashMap::remove` on an absent key is a no-op.
        lock_cache(&self.cache).remove(&account_id);
    }
}

impl TokenCacheRemover for TokenService {
    fn remove(&self, account_guid: Uuid) {
        TokenService::remove(self, account_guid)
    }
}

impl std::fmt::Debug for TokenService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenService")
            .field("token_endpoint", &self.token_endpoint)
            .field("cached_accounts", &lock_cache(&self.cache).len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::error::YoutubeError;
    use std::sync::Arc;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const ACCOUNT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const CREDS: (&str, &str) = ("test-client-id", "test-client-secret");

    fn account_id() -> Uuid {
        Uuid::parse_str(ACCOUNT).unwrap()
    }

    fn service_for(server: &MockServer) -> TokenService {
        TokenService::with_token_endpoint(format!("{}/token", server.uri()))
    }

    async fn token_server(expires_in: u64, access_token: &str) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": access_token,
                "expires_in": expires_in,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        server
    }

    async fn received_bodies(server: &MockServer) -> Vec<String> {
        server
            .received_requests()
            .await
            .expect("wiremock received requests")
            .iter()
            .map(|request| String::from_utf8(request.body.clone()).unwrap())
            .collect()
    }

    async fn request_count(server: &MockServer) -> usize {
        server
            .received_requests()
            .await
            .expect("wiremock received requests")
            .len()
    }

    fn form_pairs(body: &str) -> Vec<(String, String)> {
        reqwest::Url::parse(&format!("http://127.0.0.1/?{body}"))
            .unwrap()
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    #[tokio::test]
    async fn ensure_caches_token_so_second_call_avoids_http() {
        // expires_in=3600 -> still comfortably valid on the second call.
        let server = token_server(3600, "ya29.cached-token").await;
        let service = service_for(&server);

        let first = service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(first.token, "ya29.cached-token");

        // AccessToken Debug redacts the credential material.
        let debug = format!("{first:?}");
        assert!(debug.contains("<redacted"), "{debug}");
        assert!(!debug.contains("ya29.cached-token"), "{debug}");

        let second = service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(second, first);
        assert_eq!(request_count(&server).await, 1);

        // Refresh form: exact C# field order/values, url-encoded.
        let bodies = received_bodies(&server).await;
        let pairs = form_pairs(&bodies[0]);
        let keys: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            ["refresh_token", "client_id", "client_secret", "grant_type"]
        );
        let value = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(value("refresh_token"), "test-refresh-token");
        assert_eq!(value("client_id"), CREDS.0);
        assert_eq!(value("client_secret"), CREDS.1);
        assert_eq!(value("grant_type"), "refresh_token");
    }

    #[tokio::test]
    async fn ensure_refetches_when_token_is_near_expiry() {
        // expires_in=30 (< 60s margin): the just-fetched token is still
        // returned as-is by the first call, but the second call must
        // refetch instead of serving it from the cache.
        let server = token_server(30, "ya29.short-lived").await;
        let service = service_for(&server);

        let first = service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(first.token, "ya29.short-lived");
        assert_eq!(request_count(&server).await, 1);

        let second = service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(second.token, "ya29.short-lived");
        assert_eq!(request_count(&server).await, 2);
    }

    #[test]
    fn sixty_second_boundary_is_still_valid_strict_less_than() {
        assert_eq!(TOKEN_REFRESH_MARGIN, Duration::from_secs(60));
        let now = Instant::now();
        // Exactly 60s remaining: NOT < 60s, still valid.
        assert!(!token_needs_refetch(now + Duration::from_secs(60), now));
        assert!(!token_needs_refetch(now + Duration::from_secs(61), now));
        // 59s remaining (and anything less, incl. already expired):
        // refetch.
        assert!(token_needs_refetch(now + Duration::from_secs(59), now));
        assert!(token_needs_refetch(now, now));
        assert!(token_needs_refetch(
            now.checked_sub(Duration::from_secs(1)).unwrap(),
            now
        ));
    }

    #[tokio::test]
    async fn ensure_without_refresh_token_is_auth_error_without_http() {
        let server = token_server(3600, "ya29.unused").await;
        let service = service_for(&server);

        for refresh_token in [None, Some(""), Some("   ")] {
            let error = service
                .ensure_access_token(account_id(), refresh_token, CREDS, CancellationToken::new())
                .await
                .unwrap_err();
            assert!(
                matches!(error, YoutubeError::Auth { .. }),
                "refresh_token={refresh_token:?}: {error:?}"
            );
        }
        assert_eq!(request_count(&server).await, 0);
    }

    #[tokio::test]
    async fn concurrent_mixed_clear_remove_ensure_only_auth_errors_never_panic() {
        // Port of HttpHelperTests.ParallelAccess_ClearAndRemove_DoNotCorruptCache:
        // 32 tasks mixing clear/remove/ensure against an unauthenticated
        // account (no refresh token, so every ensure fails fast with an
        // Auth error before any network access — the only error allowed).
        let server = token_server(3600, "ya29.unused").await;
        let service = Arc::new(service_for(&server));

        let mut handles = Vec::new();
        for iteration in 0..32_usize {
            let service = Arc::clone(&service);
            handles.push(tokio::spawn(async move {
                match iteration % 4 {
                    0 => {
                        service.clear_all();
                        None
                    }
                    1 => {
                        service.remove(account_id());
                        None
                    }
                    _ => Some(
                        service
                            .ensure_access_token(
                                account_id(),
                                None,
                                CREDS,
                                CancellationToken::new(),
                            )
                            .await,
                    ),
                }
            }));
        }

        let mut auth_errors = 0_usize;
        for handle in handles {
            // A panicked task fails the test here (no cache-corruption panics).
            let outcome = handle.await.expect("spawned task must not panic");
            if let Some(result) = outcome {
                let error = result.expect_err("unauthenticated ensure must fail");
                assert!(
                    matches!(error, YoutubeError::Auth { .. }),
                    "only Auth-class errors may surface, got {error:?}"
                );
                auth_errors += 1;
            }
        }
        assert_eq!(auth_errors, 16);
        assert_eq!(request_count(&server).await, 0);
    }

    #[tokio::test]
    async fn remove_unknown_account_is_noop_and_remove_cached_forces_refetch() {
        let server = token_server(3600, "ya29.removable").await;
        let service = service_for(&server);
        let unknown = Uuid::parse_str("99999999-8888-7777-6666-555555555555").unwrap();

        // Unknown on an empty cache: no-op, no panic.
        service.remove(unknown);

        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 1);

        // Unknown removal must not disturb the cached entry.
        service.remove(unknown);
        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 1);

        // Removing the cached account forces a refetch.
        service.remove(account_id());
        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 2);
    }

    #[tokio::test]
    async fn clear_all_forces_refetch() {
        let server = token_server(3600, "ya29.clearable").await;
        let service = service_for(&server);

        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        service.clear_all();
        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 2);
    }

    #[tokio::test]
    async fn token_cache_remover_trait_removes_cached_token() {
        // The seam Task 4's sign_out uses: &dyn TokenCacheRemover.
        let server = token_server(3600, "ya29.signout").await;
        let service = service_for(&server);

        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 1);

        let remover: &dyn TokenCacheRemover = &service;
        remover.remove(account_id());

        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 2);
    }

    #[tokio::test]
    async fn ensure_cancelled_before_start_never_calls_http() {
        let server = token_server(3600, "ya29.unused").await;
        let service = service_for(&server);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let error = service
            .ensure_access_token(account_id(), Some("test-refresh-token"), CREDS, cancel)
            .await
            .unwrap_err();
        assert!(matches!(error, YoutubeError::Cancelled), "{error:?}");
        assert_eq!(request_count(&server).await, 0);
    }

    #[tokio::test]
    async fn token_endpoint_error_status_is_api_response_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(401).set_body_string("SENTINEL_ERROR_BODY"))
            .mount(&server)
            .await;
        let service = service_for(&server);

        let error = service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap_err();

        match &error {
            YoutubeError::ApiResponse(http) => {
                assert_eq!(http.status, 401);
                assert_eq!(http.body.as_deref(), Some("SENTINEL_ERROR_BODY"));
            }
            other => panic!("expected ApiResponse error, got {other:?}"),
        }
        // The body stays out of Debug (credential material).
        let debug = format!("{error:?}");
        assert!(!debug.contains("SENTINEL_ERROR_BODY"), "{debug}");
        assert!(debug.contains("401"), "{debug}");
    }

    #[tokio::test]
    async fn malformed_token_response_is_parse_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;
        let service = service_for(&server);

        let error = service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, YoutubeError::Parse(_)), "{error:?}");
    }

    #[test]
    fn bearer_header_formats_bearer_value_and_redacts_debug() {
        let token = AccessToken {
            token: "ya29.header-token".to_string(),
            expiry: Instant::now() + Duration::from_secs(3600),
        };

        let header = TokenService::bearer_header(&token).unwrap();

        assert_eq!(header.to_str().unwrap(), "Bearer ya29.header-token");
        assert!(header.is_sensitive());
        let debug = format!("{header:?}");
        assert!(!debug.contains("ya29.header-token"), "{debug}");
    }

    #[tokio::test]
    async fn build_authenticated_request_sets_bearer_header_from_cached_token() {
        let server = token_server(3600, "ya29.request-token").await;
        let service = service_for(&server);

        service
            .ensure_access_token(
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(request_count(&server).await, 1);

        let builder = service
            .build_authenticated_request(
                reqwest::Method::GET,
                format!("{}/youtube/v3/videos", server.uri()),
                account_id(),
                Some("test-refresh-token"),
                CREDS,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let request = builder.build().unwrap();

        assert_eq!(request.method(), reqwest::Method::GET);
        assert_eq!(
            request
                .headers()
                .get(AUTHORIZATION)
                .unwrap()
                .to_str()
                .unwrap(),
            "Bearer ya29.request-token"
        );
        // The cached token was reused: no second token-endpoint call.
        assert_eq!(request_count(&server).await, 1);
    }
}
