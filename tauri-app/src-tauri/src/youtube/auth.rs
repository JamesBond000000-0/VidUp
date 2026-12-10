//! Interactive OAuth sign-in/sign-out flow.
//!
//! Ports `VidUp.Youtube/AuthenticationService/YoutubeAuthentication.cs`
//! `SetRefreshTokenOnYoutubeAccountAsync` (loopback listener, PKCE,
//! code exchange) and `DeleteRefreshTokenOnYoutubeAccountAsync`
//! (sign-out), plus the `randomDataBase64url` / `sha256` helpers.
//!
//! Documented deviations (plan Global Constraints):
//!
//! - Deviation 2: the loopback listener accepts connections until one
//!   carries `code`/`error`/`state` query keys (favicon-proof), instead
//!   of C#'s first-connection-wins. The meta-refresh HTML response is
//!   still sent before validation, and the validation order remains
//!   error → code/state presence → state match.
//! - Deviation 3: the authorization URL is fully percent-encoded via a
//!   URL builder (C# encoded only scope/redirect_uri and concatenated
//!   the rest raw). Parameter order matches the C# construction.
//! - Deviation 4: the code-exchange POST sends `scope` as an empty
//!   value, exactly like C#.
//! - Snapshot semantics: credentials and the target refresh-token slot
//!   are decided from ONE settings snapshot taken at flow start,
//!   instead of C#'s completion-time re-read of
//!   `UseCustomYouTubeApiCredentials`.
//!
//! Secrets (code verifier, tokens, client secret) never appear in
//! logs: this module emits no log output, and error messages never
//! embed request/response credential material (token-endpoint error
//! bodies live only inside the redacted-`Debug` `HttpStatusError`).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::Digest as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::persistence::PersistenceError;
use crate::persistence::save::ContentStore;
use crate::youtube::credentials::{CredentialSnapshot, resolve_credentials};
use crate::youtube::error::{HttpStatusError, YoutubeError};
use crate::youtube::token::refresh_token_to_store;

/// HTML sent to the browser on the loopback redirect, before any
/// validation (C# `responseString`, byte-identical).
const REDIRECT_RESPONSE_HTML: &str = "<html><head><meta http-equiv='refresh' content='10;url=https://google.com'></head><body>Please return to the app.</body></html>";

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn base64url_no_padding(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Local auth error wrapping a non-HTTP cause, C# generic-catch style
/// (`AuthenticationException("Error on getting refresh token.", e, false)`).
fn auth_with_cause(context: &str, cause_type: &str, cause: &dyn std::error::Error) -> YoutubeError {
    YoutubeError::auth_with_inner(context.to_string(), cause_type, &cause.to_string())
}

fn auth_from_persistence(context: &str, error: PersistenceError) -> YoutubeError {
    auth_with_cause(context, "PersistenceError", &error)
}

/// Google OAuth authorization endpoint (C# `authorizationEndpoint`).
pub const AUTHORIZATION_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
/// Google OAuth token endpoint (C# `tokenEndpoint`).
pub const TOKEN_ENDPOINT: &str = "https://www.googleapis.com/oauth2/v4/token";
/// The YouTube scope requested at sign-in (C# `scopes`).
pub const YOUTUBE_SCOPE: &str = "https://www.googleapis.com/auth/youtube";

/// How long the public sign-in waits for the browser redirect
/// (C# `TimeSpan.FromMinutes(10)`).
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(600);

/// Opens the system browser at the authorization URL. Production wiring
/// (Phase 4) supplies the platform opener; tests supply a fake that
/// drives the loopback redirect itself.
pub trait BrowserOpener: Send + Sync {
    fn open(&self, url: &str) -> Result<(), YoutubeError>;
}

/// Cache-removal side of sign-out: the token cache service (Task 5)
/// implements this so sign-out drops the cached access token for the
/// account, mirroring C# `HttpHelper.RemoveAccessToken(account)`.
pub trait TokenCacheRemover: Send + Sync {
    fn remove(&self, account_guid: Uuid);
}

/// 32 random bytes, base64url-encoded without padding (43 chars) —
/// port of C# `randomDataBase64url(32)` (`RandomNumberGenerator` +
/// `base64urlencodeNoPadding`).
pub fn random_base64url_32() -> String {
    // OS-seeded CSPRNG bytes, mirroring C# `RandomNumberGenerator.GetBytes(32)`.
    let bytes: [u8; 32] = rand::random();
    base64url_no_padding(&bytes)
}

/// PKCE S256 code challenge: base64url-no-padding of SHA-256 over the
/// verifier's bytes — port of C# `sha256` + `base64urlencodeNoPadding`
/// composed for `codeChallenge`.
pub fn pkce_challenge(verifier: &str) -> String {
    let digest = sha2::Sha256::digest(verifier.as_bytes());
    base64url_no_padding(&digest)
}

/// Builds the authorization URL with C#'s exact parameter order
/// (`response_type`, `scope`, `redirect_uri`, `client_id`, `state`,
/// `code_challenge`, `code_challenge_method=S256`, `access_type=offline`,
/// `prompt=consent`) but with every value percent-encoded via a URL
/// builder (deviation 3).
pub fn build_authorization_url(
    client_id: &str,
    state: &str,
    challenge: &str,
    redirect_uri: &str,
) -> String {
    let mut url = reqwest::Url::parse(AUTHORIZATION_ENDPOINT)
        .expect("static authorization endpoint must parse");
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("scope", YOUTUBE_SCOPE)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("client_id", client_id)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    url.to_string()
}

/// Interactive sign-in service: owns the in-progress account set and the
/// standard HTTP client used for the code exchange.
pub struct AuthService {
    in_progress: Arc<Mutex<HashSet<Uuid>>>,
    client: reqwest::Client,
    token_endpoint: String,
}

impl Default for AuthService {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthService {
    /// Production service: Google endpoints, 10-minute wait.
    pub fn new() -> Self {
        Self::with_token_endpoint(TOKEN_ENDPOINT)
    }

    pub(crate) fn with_token_endpoint(token_endpoint: impl Into<String>) -> Self {
        Self {
            in_progress: Arc::new(Mutex::new(HashSet::new())),
            client: crate::youtube::client::standard_client(),
            token_endpoint: token_endpoint.into(),
        }
    }

    /// Runs the full interactive sign-in for `account_guid`, storing the
    /// resulting refresh token into the slot chosen by the settings
    /// snapshot taken at flow start and persisting the account list.
    pub async fn sign_in(
        &self,
        store: &ContentStore,
        account_guid: Uuid,
        opener: &dyn BrowserOpener,
        cancel: CancellationToken,
    ) -> Result<(), YoutubeError> {
        self.sign_in_with_timeout(store, account_guid, opener, cancel, SIGN_IN_TIMEOUT)
            .await
    }

    /// Internal variant with an injectable wait timeout (tests use a
    /// short timeout; production goes through [`AuthService::sign_in`]).
    pub(crate) async fn sign_in_with_timeout(
        &self,
        store: &ContentStore,
        account_guid: Uuid,
        opener: &dyn BrowserOpener,
        cancel: CancellationToken,
        timeout: Duration,
    ) -> Result<(), YoutubeError> {
        let _guard = self.try_acquire_sign_in(account_guid)?;
        self.sign_in_inner(store, account_guid, opener, cancel, timeout)
            .await
    }

    /// Inserts the account into the in-progress set; the returned RAII
    /// guard removes it on drop (every exit path, including panics
    /// unwinding through the awaited flow).
    fn try_acquire_sign_in(&self, account_guid: Uuid) -> Result<SignInGuard<'_>, YoutubeError> {
        let mut in_progress = lock_unpoisoned(&self.in_progress);
        if !in_progress.insert(account_guid) {
            return Err(YoutubeError::auth(
                "Sign-in already in progress for this account.",
            ));
        }
        drop(in_progress);
        Ok(SignInGuard {
            service: self,
            account_guid,
        })
    }

    async fn sign_in_inner(
        &self,
        store: &ContentStore,
        account_guid: Uuid,
        opener: &dyn BrowserOpener,
        cancel: CancellationToken,
        timeout: Duration,
    ) -> Result<(), YoutubeError> {
        if cancel.is_cancelled() {
            return Err(YoutubeError::Cancelled);
        }

        // ONE settings snapshot taken at flow start decides the
        // credentials, the target refresh-token slot, and the existing
        // token used for retention (documented improvement over C#'s
        // completion-time re-read of the custom-credentials flag).
        let settings_snapshot = store.settings_snapshot();
        let use_custom = settings_snapshot.use_custom_youtube_api_credentials;
        let credential_snapshot = CredentialSnapshot::from_settings(&settings_snapshot);
        let (client_id, client_secret) = resolve_credentials(&credential_snapshot);

        let existing_refresh_token = match store.with_graph_mut(|graph| {
            graph
                .account_by_id(&account_guid)
                .map(|account| account.active_refresh_token(use_custom).map(str::to_string))
        }) {
            Some(existing) => existing,
            None => return Err(YoutubeError::auth("YouTube account not found.")),
        };

        let state = random_base64url_32();
        let code_verifier = random_base64url_32();
        let code_challenge = pkce_challenge(&code_verifier);

        // Bind an OS-assigned loopback port directly (C# first probed a
        // free port with a throwaway listener, then re-bound it).
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| {
            auth_with_cause("Error on getting refresh token.", "std::io::Error", &e)
        })?;
        let local_addr = listener.local_addr().map_err(|e| {
            auth_with_cause("Error on getting refresh token.", "std::io::Error", &e)
        })?;
        let redirect_uri = format!("http://{local_addr}/");

        let authorization_url =
            build_authorization_url(&client_id, &state, &code_challenge, &redirect_uri);
        opener.open(&authorization_url)?;

        // Accept until a query-bearing request arrives (deviation 2);
        // the browser response is written inside the wait, before
        // validation, exactly like C#.
        let query_pairs = wait_for_redirect_query(&listener, timeout, &cancel).await?;
        let query_value = |key: &str| {
            query_pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };

        // Validation order per C#: error -> code/state presence -> state.
        if let Some(error) = query_value("error") {
            return Err(YoutubeError::auth(format!(
                "Error returned: Authentication error: {error}"
            )));
        }
        let (Some(code), Some(incoming_state)) = (query_value("code"), query_value("state")) else {
            return Err(YoutubeError::auth("Code or State is null."));
        };
        if incoming_state != state {
            return Err(YoutubeError::auth("Code and State differ."));
        }

        // Code exchange. Field order and the empty `scope` value mirror
        // C# exactly (deviation 4). `form` url-encodes every value.
        let form: [(&str, &str); 7] = [
            ("code", &code),
            ("redirect_uri", &redirect_uri),
            ("client_id", &client_id),
            ("code_verifier", &code_verifier),
            ("client_secret", &client_secret),
            ("scope", ""),
            ("grant_type", "authorization_code"),
        ];
        let send = self.client.post(&self.token_endpoint).form(&form).send();
        let response = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
            result = send => result,
        }
        .map_err(|e| auth_with_cause("Error on getting refresh token.", "reqwest::Error", &e))?;

        let status = response.status();
        let content = response.text().await.map_err(|e| {
            auth_with_cause("Error on getting refresh token.", "reqwest::Error", &e)
        })?;
        if !status.is_success() {
            return Err(YoutubeError::ApiResponse(HttpStatusError::new(
                status.as_u16(),
                status.canonical_reason().unwrap_or_default(),
                Some(content),
            )));
        }

        // Google does not return a refresh_token on every sign-in:
        // retain the snapshot's existing token when absent (C# BUG-10 fix).
        let refresh_token = refresh_token_to_store(&content, existing_refresh_token.as_deref())
            .filter(|token| !token.trim().is_empty());
        let Some(refresh_token) = refresh_token else {
            return Err(YoutubeError::auth(
                "The sign-in response did not contain a refresh token.",
            ));
        };

        let stored = store.with_graph_mut(|graph| {
            match graph
                .accounts
                .iter_mut()
                .find(|account| account.guid == account_guid)
            {
                Some(account) => {
                    if use_custom {
                        account.refresh_token_custom_api_credentials = Some(refresh_token);
                    } else {
                        account.refresh_token = Some(refresh_token);
                    }
                    true
                }
                None => false,
            }
        });
        if !stored {
            return Err(YoutubeError::auth("YouTube account not found."));
        }

        store
            .serialize_youtube_account_list()
            .map_err(|e| auth_from_persistence("Error on getting refresh token.", e))?;
        Ok(())
    }
}

/// RAII in-progress marker: removing the GUID on drop releases the
/// account for a later sign-in attempt.
struct SignInGuard<'a> {
    service: &'a AuthService,
    account_guid: Uuid,
}

impl Drop for SignInGuard<'_> {
    fn drop(&mut self) {
        lock_unpoisoned(&self.service.in_progress).remove(&self.account_guid);
    }
}

/// Accepts loopback connections until one carries a `code`, `error`, or
/// `state` query key (deviation 2 — favicon and other stray requests
/// are answered 404 and skipped), the timeout elapses, or cancellation
/// fires. On the qualifying request, writes the meta-refresh HTML
/// response before returning its decoded query pairs.
async fn wait_for_redirect_query(
    listener: &TcpListener,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Vec<(String, String)>, YoutubeError> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if cancel.is_cancelled() {
            return Err(YoutubeError::Cancelled);
        }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(YoutubeError::auth(
                "Timed out waiting for the sign-in response.",
            ));
        }

        let accepted = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
            _ = tokio::time::sleep_until(deadline) => {
                return Err(YoutubeError::auth(
                    "Timed out waiting for the sign-in response.",
                ));
            }
            accepted = listener.accept() => accepted,
        };
        // A transient accept failure skips this round; the deadline and
        // cancellation checks above still bound the wait.
        let (mut stream, _peer) = match accepted {
            Ok(connection) => connection,
            Err(_) => continue,
        };

        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let head = match tokio::time::timeout(remaining, read_http_request_head(&mut stream)).await
        {
            Ok(Ok(head)) => head,
            // Read error, oversized/empty head, or the overall deadline
            // elapsed mid-request: skip the connection; the loop head
            // turns an elapsed deadline into the timeout error.
            Ok(Err(_)) | Err(_) => continue,
        };
        let Some(head) = head else {
            continue;
        };

        let Some(query_pairs) = parse_query_pairs(&head) else {
            let _ = write_http_response(&mut stream, "HTTP/1.1 404 Not Found", "").await;
            continue;
        };
        if !query_pairs
            .iter()
            .any(|(key, _)| matches!(key.as_str(), "code" | "error" | "state"))
        {
            let _ = write_http_response(&mut stream, "HTTP/1.1 404 Not Found", "").await;
            continue;
        }

        write_http_response(&mut stream, "HTTP/1.1 200 OK", REDIRECT_RESPONSE_HTML)
            .await
            .map_err(|e| {
                auth_with_cause("Error on getting refresh token.", "std::io::Error", &e)
            })?;
        return Ok(query_pairs);
    }
}

/// Reads until the end of the HTTP request head (`\r\n\r\n`), EOF, or a
/// 64 KiB cap. Returns `None` for an empty or over-cap head.
async fn read_http_request_head(
    stream: &mut tokio::net::TcpStream,
) -> Result<Option<String>, std::io::Error> {
    const MAX_HEAD_BYTES: usize = 64 * 1024;
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            return Ok(Some(String::from_utf8_lossy(&buffer).into_owned()));
        }
        if buffer.len() >= MAX_HEAD_BYTES {
            return Ok(None);
        }
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(if buffer.is_empty() {
                None
            } else {
                Some(String::from_utf8_lossy(&buffer).into_owned())
            });
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

/// Extracts the decoded query pairs from an HTTP request head's
/// request-target (origin-form or absolute-form).
fn parse_query_pairs(head: &str) -> Option<Vec<(String, String)>> {
    let target = head.lines().next()?.split_whitespace().nth(1)?;
    let url = if target.starts_with("http://") || target.starts_with("https://") {
        reqwest::Url::parse(target).ok()?
    } else {
        reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?
    };
    Some(
        url.query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect(),
    )
}

/// Writes a minimal HTTP/1.1 response with an exact `Content-Length`
/// and closes the connection.
async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status_line: &str,
    body: &str,
) -> Result<(), std::io::Error> {
    let content_type = if body.is_empty() {
        "text/plain; charset=utf-8"
    } else {
        "text/html; charset=utf-8"
    };
    let head = format!(
        "{status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.flush().await?;
    // The response is fully written and flushed; a shutdown failure
    // (peer already gone) must not fail the flow.
    let _ = stream.shutdown().await;
    Ok(())
}

/// Signs `account_guid` out: clears the active refresh-token slot
/// (chosen by the current settings snapshot), removes the cached access
/// token via `token_service`, and persists the account list.
/// Mirrors C# `DeleteRefreshTokenOnYoutubeAccountAsync` plus the
/// account-list serialization the caller performed around it.
pub fn sign_out(
    store: &ContentStore,
    account_guid: Uuid,
    token_service: &dyn TokenCacheRemover,
) -> Result<(), YoutubeError> {
    let use_custom = store.settings_snapshot().use_custom_youtube_api_credentials;
    let cleared = store.with_graph_mut(|graph| {
        match graph
            .accounts
            .iter_mut()
            .find(|account| account.guid == account_guid)
        {
            Some(account) => {
                if use_custom {
                    account.refresh_token_custom_api_credentials = None;
                } else {
                    account.refresh_token = None;
                }
                true
            }
            None => false,
        }
    });
    if !cleared {
        return Err(YoutubeError::auth("YouTube account not found."));
    }

    // Without this the cached access token stayed usable for up to its
    // remaining lifetime after signing out (C# BUG-10 fix).
    token_service.remove(account_guid);

    store
        .serialize_youtube_account_list()
        .map_err(|e| auth_from_persistence("Error on signing out.", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::account::YoutubeAccount;
    use crate::domain::user_settings::UserSettings;
    use crate::persistence::paths::StoragePaths;
    use crate::persistence::raw::account::AccountListRaw;
    use crate::persistence::save::ContentGraph;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const META_REFRESH_HTML: &str = "<html><head><meta http-equiv='refresh' content='10;url=https://google.com'></head><body>Please return to the app.</body></html>";

    fn guid() -> Uuid {
        Uuid::parse_str(ACCT).unwrap()
    }

    fn account(refresh_token: Option<&str>, custom: Option<&str>) -> YoutubeAccount {
        YoutubeAccount {
            guid: guid(),
            name: "DefaultAccount".to_string(),
            refresh_token: refresh_token.map(str::to_string),
            refresh_token_custom_api_credentials: custom.map(str::to_string),
        }
    }

    fn custom_settings() -> UserSettings {
        let mut settings = UserSettings::default();
        settings.use_custom_youtube_api_credentials = true;
        settings.client_id = Some("custom-client-id".to_string());
        settings.client_secret = Some("custom-client-secret".to_string());
        settings
    }

    fn store_with(
        dir: &tempfile::TempDir,
        settings: UserSettings,
        accounts: Vec<YoutubeAccount>,
    ) -> ContentStore {
        let store = ContentStore::new(StoragePaths::from_dir(dir.path().to_path_buf()));
        store.replace_graph(ContentGraph {
            accounts,
            ..ContentGraph::default()
        });
        store.set_settings(settings);
        store
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum FakeMode {
        Redirect,
        WrongState,
        ErrorParam,
        NoRedirect,
        FaviconThenRedirect,
    }

    /// Fake browser opener: captures the authorization URL and drives
    /// the loopback redirect itself with a real HTTP GET.
    struct FakeOpener {
        mode: FakeMode,
        code: String,
        captured: Arc<Mutex<Vec<String>>>,
        response_bodies: Arc<Mutex<Vec<String>>>,
    }

    impl FakeOpener {
        fn new(mode: FakeMode) -> Self {
            Self {
                mode,
                code: "test-auth-code".to_string(),
                captured: Arc::new(Mutex::new(Vec::new())),
                response_bodies: Arc::new(Mutex::new(Vec::new())),
            }
        }

        fn captured_urls(&self) -> Vec<String> {
            self.captured.lock().unwrap().clone()
        }
    }

    fn query_param(url: &str, key: &str) -> Option<String> {
        reqwest::Url::parse(url)
            .ok()?
            .query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    }

    impl BrowserOpener for FakeOpener {
        fn open(&self, url: &str) -> Result<(), YoutubeError> {
            self.captured.lock().unwrap().push(url.to_string());
            let redirect_uri = query_param(url, "redirect_uri")
                .ok_or_else(|| YoutubeError::Transport("no redirect_uri in URL".into()))?;
            let state = query_param(url, "state")
                .ok_or_else(|| YoutubeError::Transport("no state in URL".into()))?;

            let pairs: Vec<(String, String)> = match self.mode {
                FakeMode::NoRedirect => return Ok(()),
                FakeMode::Redirect | FakeMode::FaviconThenRedirect => vec![
                    ("code".to_string(), self.code.clone()),
                    ("state".to_string(), state),
                ],
                FakeMode::WrongState => vec![
                    ("code".to_string(), self.code.clone()),
                    ("state".to_string(), "wrong-state-value".to_string()),
                ],
                FakeMode::ErrorParam => vec![
                    ("error".to_string(), "access_denied".to_string()),
                    ("state".to_string(), state),
                ],
            };
            let mut target = reqwest::Url::parse(&redirect_uri)
                .map_err(|e| YoutubeError::Transport(e.to_string()))?;
            target.query_pairs_mut().extend_pairs(pairs);
            let target = target.to_string();

            let bodies = self.response_bodies.clone();
            let favicon_first = self.mode == FakeMode::FaviconThenRedirect;
            let favicon_target = format!("{redirect_uri}favicon.ico");
            tokio::task::spawn(async move {
                let client = reqwest::Client::new();
                if favicon_first {
                    // Query-less stray request (browser favicon fetch):
                    // the listener must skip it and keep waiting.
                    let _ = client.get(&favicon_target).send().await;
                }
                if let Ok(response) = client.get(&target).send().await {
                    if let Ok(text) = response.text().await {
                        bodies.lock().unwrap().push(text);
                    }
                }
            });
            Ok(())
        }
    }

    async fn token_server(body: serde_json::Value) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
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

    fn form_pairs(body: &str) -> Vec<(String, String)> {
        reqwest::Url::parse(&format!("http://127.0.0.1/?{body}"))
            .unwrap()
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    /// Polls until the fake opener's redirect GET has recorded its
    /// response body (the server side can finish validation before the
    /// client task records the text on the error paths).
    async fn wait_response_bodies(opener: &FakeOpener) -> Vec<String> {
        for _ in 0..500 {
            let bodies = opener.response_bodies.lock().unwrap().clone();
            if !bodies.is_empty() {
                return bodies;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        opener.response_bodies.lock().unwrap().clone()
    }

    fn auth_message(error: &YoutubeError) -> String {
        match error {
            YoutubeError::Auth { message, .. } => message.clone(),
            other => panic!("expected Auth error, got {other:?}"),
        }
    }

    #[test]
    fn pkce_challenge_matches_rfc7636_appendix_b_vector() {
        // RFC 7636 Appendix B: verifier -> S256 challenge.
        let challenge = pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn authorization_url_is_exact_with_injected_parts() {
        let url = build_authorization_url(
            "client-123.apps.googleusercontent.com",
            "test-state-abc",
            "test-challenge_xyz",
            "http://127.0.0.1:54321/",
        );

        assert_eq!(
            url,
            "https://accounts.google.com/o/oauth2/v2/auth?response_type=code&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fyoutube&redirect_uri=http%3A%2F%2F127.0.0.1%3A54321%2F&client_id=client-123.apps.googleusercontent.com&state=test-state-abc&code_challenge=test-challenge_xyz&code_challenge_method=S256&access_type=offline&prompt=consent"
        );
    }

    #[test]
    fn random_base64url_32_has_base64url_shape_and_varies() {
        let first = random_base64url_32();
        let second = random_base64url_32();

        assert_eq!(first.len(), 43, "{first}");
        assert!(
            first
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "{first}"
        );
        assert_ne!(first, second);
    }

    #[tokio::test]
    async fn sign_in_stores_new_refresh_token_and_writes_account_list() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let server = token_server(serde_json::json!({
            "access_token": "ya29.access",
            "expires_in": 3600,
            "refresh_token": "new-refresh-token",
            "token_type": "Bearer"
        }))
        .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::Redirect);

        service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap();

        // Stored token (default slot) and account list file.
        let graph = store.graph_snapshot();
        assert_eq!(
            graph
                .account_by_id(&guid())
                .unwrap()
                .refresh_token
                .as_deref(),
            Some("new-refresh-token")
        );
        assert_eq!(
            graph
                .account_by_id(&guid())
                .unwrap()
                .refresh_token_custom_api_credentials,
            None
        );
        let written: AccountListRaw = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("accountlist.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            written.youtube_accounts.unwrap()[0]
                .refresh_token
                .as_deref(),
            Some("new-refresh-token")
        );

        // The browser saw the meta-refresh response before validation.
        assert_eq!(
            wait_response_bodies(&opener).await.as_slice(),
            [META_REFRESH_HTML]
        );

        // Authorization URL captured by the opener.
        let captured = opener.captured_urls();
        assert_eq!(captured.len(), 1);
        let auth_url = &captured[0];
        assert!(auth_url.starts_with(AUTHORIZATION_ENDPOINT), "{auth_url}");
        let redirect_uri = query_param(auth_url, "redirect_uri").unwrap();
        assert!(
            redirect_uri.starts_with("http://127.0.0.1:"),
            "{redirect_uri}"
        );
        let challenge = query_param(auth_url, "code_challenge").unwrap();

        // Code-exchange form: exact field order per research, incl. scope="".
        let bodies = received_bodies(&server).await;
        assert_eq!(bodies.len(), 1);
        let pairs = form_pairs(&bodies[0]);
        let keys: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "code",
                "redirect_uri",
                "client_id",
                "code_verifier",
                "client_secret",
                "scope",
                "grant_type"
            ]
        );
        let value = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(value("code"), "test-auth-code");
        assert_eq!(value("redirect_uri"), redirect_uri);
        assert_eq!(
            value("client_id"),
            option_env!("VIDUP_YOUTUBE_CLIENT_ID").unwrap_or_default()
        );
        assert_eq!(value("scope"), "");
        assert_eq!(value("grant_type"), "authorization_code");
        // PKCE wiring: the challenge sent to Google matches the verifier.
        assert_eq!(pkce_challenge(&value("code_verifier")), challenge);
        assert_eq!(value("code_verifier").len(), 43);
    }

    #[tokio::test]
    async fn sign_in_retains_existing_refresh_token_when_response_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(
            &dir,
            UserSettings::default(),
            vec![account(Some("old-refresh-token"), None)],
        );
        let server = token_server(serde_json::json!({
            "access_token": "ya29.access",
            "expires_in": 3600,
            "token_type": "Bearer"
        }))
        .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::Redirect);

        service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap();

        let graph = store.graph_snapshot();
        assert_eq!(
            graph
                .account_by_id(&guid())
                .unwrap()
                .refresh_token
                .as_deref(),
            Some("old-refresh-token")
        );
        assert!(dir.path().join("accountlist.json").exists());
    }

    #[tokio::test]
    async fn sign_in_with_custom_credentials_writes_custom_slot() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(
            &dir,
            custom_settings(),
            vec![account(
                Some("default-slot-token"),
                Some("old-custom-token"),
            )],
        );
        let server = token_server(serde_json::json!({
            "access_token": "ya29.access",
            "expires_in": 3600,
            "refresh_token": "new-custom-refresh",
            "token_type": "Bearer"
        }))
        .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::Redirect);

        service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap();

        let graph = store.graph_snapshot();
        let stored = graph.account_by_id(&guid()).unwrap();
        assert_eq!(
            stored.refresh_token_custom_api_credentials.as_deref(),
            Some("new-custom-refresh")
        );
        assert_eq!(stored.refresh_token.as_deref(), Some("default-slot-token"));

        let bodies = received_bodies(&server).await;
        let pairs = form_pairs(&bodies[0]);
        let value = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(value("client_id"), "custom-client-id");
        assert_eq!(value("client_secret"), "custom-client-secret");
    }

    #[tokio::test]
    async fn sign_in_rejects_wrong_state_without_calling_token_endpoint() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let server = token_server(serde_json::json!({
            "access_token": "ya29.access",
            "expires_in": 3600,
            "refresh_token": "new-refresh-token"
        }))
        .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::WrongState);

        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap_err();

        assert_eq!(auth_message(&error), "Code and State differ.");
        assert_eq!(
            store
                .graph_snapshot()
                .account_by_id(&guid())
                .unwrap()
                .refresh_token,
            None
        );
        assert!(received_bodies(&server).await.is_empty());
        assert!(!dir.path().join("accountlist.json").exists());

        // The meta-refresh response is still written before validation.
        assert_eq!(
            wait_response_bodies(&opener).await.as_slice(),
            [META_REFRESH_HTML]
        );
    }

    #[tokio::test]
    async fn sign_in_skips_query_less_favicon_request_then_accepts_redirect() {
        // Deviation 2: a query-less request (favicon) must not be
        // mistaken for the OAuth response (C# first-connection-wins
        // would have failed validation on it).
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let server = token_server(serde_json::json!({
            "access_token": "ya29.access",
            "expires_in": 3600,
            "refresh_token": "new-refresh-token",
            "token_type": "Bearer"
        }))
        .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::FaviconThenRedirect);

        service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap();

        assert_eq!(
            store
                .graph_snapshot()
                .account_by_id(&guid())
                .unwrap()
                .refresh_token
                .as_deref(),
            Some("new-refresh-token")
        );
        assert_eq!(received_bodies(&server).await.len(), 1);
    }

    #[tokio::test]
    async fn sign_in_rejects_error_param() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let server =
            token_server(serde_json::json!({"access_token": "ya29.access", "expires_in": 3600}))
                .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::ErrorParam);

        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap_err();

        assert_eq!(
            auth_message(&error),
            "Error returned: Authentication error: access_denied"
        );
        assert!(received_bodies(&server).await.is_empty());
    }

    #[tokio::test]
    async fn sign_in_without_any_refresh_token_is_missing_refresh_token_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        // Neither a response refresh_token nor a stored one.
        let server = token_server(serde_json::json!({
            "access_token": "ya29.access",
            "expires_in": 3600,
            "token_type": "Bearer"
        }))
        .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::Redirect);

        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap_err();

        assert_eq!(
            auth_message(&error),
            "The sign-in response did not contain a refresh token."
        );
        assert_eq!(
            store
                .graph_snapshot()
                .account_by_id(&guid())
                .unwrap()
                .refresh_token,
            None
        );
        assert!(!dir.path().join("accountlist.json").exists());
    }

    #[tokio::test]
    async fn sign_in_token_endpoint_non_success_is_api_response() {
        // The code-exchange branch (auth.rs non-success ->
        // ApiResponse): pinned here on the wiremock side; the
        // refresh-side equivalent is covered in token_cache.
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(400).set_body_string("bad authorization code"))
            .mount(&server)
            .await;
        let service = AuthService::with_token_endpoint(format!("{}/token", server.uri()));
        let opener = FakeOpener::new(FakeMode::Redirect);

        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap_err();

        match error {
            YoutubeError::ApiResponse(http) => {
                assert_eq!(http.status, 400);
                assert_eq!(http.body.as_deref(), Some("bad authorization code"));
            }
            other => panic!("expected ApiResponse, got {other:?}"),
        }
        assert_eq!(
            store
                .graph_snapshot()
                .account_by_id(&guid())
                .unwrap()
                .refresh_token,
            None
        );
        assert!(!dir.path().join("accountlist.json").exists());
        assert_eq!(received_bodies(&server).await.len(), 1);
    }

    #[tokio::test]
    async fn sign_in_timeout_is_auth_error_and_releases_the_guard() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let service = AuthService::with_token_endpoint("http://127.0.0.1:1/token");
        let opener = FakeOpener::new(FakeMode::NoRedirect);

        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_millis(150),
            )
            .await
            .unwrap_err();

        assert_eq!(
            auth_message(&error),
            "Timed out waiting for the sign-in response."
        );
        assert_eq!(opener.captured_urls().len(), 1);

        // Guard released on drop: a second attempt times out again
        // instead of reporting an in-progress sign-in.
        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &opener,
                CancellationToken::new(),
                Duration::from_millis(150),
            )
            .await
            .unwrap_err();
        assert_eq!(
            auth_message(&error),
            "Timed out waiting for the sign-in response."
        );
    }

    #[tokio::test]
    async fn sign_in_cancelled_before_start_never_opens_browser() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let service = AuthService::with_token_endpoint("http://127.0.0.1:1/token");
        let opener = FakeOpener::new(FakeMode::Redirect);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let error = service
            .sign_in_with_timeout(&store, guid(), &opener, cancel, Duration::from_secs(30))
            .await
            .unwrap_err();

        assert!(matches!(error, YoutubeError::Cancelled), "{error:?}");
        assert!(opener.captured_urls().is_empty());
    }

    #[tokio::test]
    async fn sign_in_unknown_account_is_auth_error_without_opening_browser() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(&dir, UserSettings::default(), vec![account(None, None)]);
        let service = AuthService::with_token_endpoint("http://127.0.0.1:1/token");
        let opener = FakeOpener::new(FakeMode::Redirect);
        let unknown = Uuid::parse_str("99999999-8888-7777-6666-555555555555").unwrap();

        let error = service
            .sign_in_with_timeout(
                &store,
                unknown,
                &opener,
                CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await
            .unwrap_err();

        assert!(auth_message(&error).contains("not found"), "{error:?}");
        assert!(opener.captured_urls().is_empty());
    }

    #[tokio::test]
    async fn concurrent_sign_in_for_same_account_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(store_with(
            &dir,
            UserSettings::default(),
            vec![account(None, None)],
        ));
        let service = Arc::new(AuthService::with_token_endpoint("http://127.0.0.1:1/token"));
        let opener = Arc::new(FakeOpener::new(FakeMode::NoRedirect));
        let cancel_first = CancellationToken::new();

        let first = {
            let store = store.clone();
            let service = service.clone();
            let opener = opener.clone();
            let cancel_task = cancel_first.clone();
            tokio::spawn(async move {
                service
                    .sign_in_with_timeout(
                        &store,
                        guid(),
                        &*opener,
                        cancel_task,
                        Duration::from_secs(60),
                    )
                    .await
            })
        };

        // Wait until the first flow has opened the browser (guard held).
        for _ in 0..500 {
            if !opener.captured_urls().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(opener.captured_urls().len(), 1);

        let second_opener = FakeOpener::new(FakeMode::Redirect);
        let error = service
            .sign_in_with_timeout(
                &store,
                guid(),
                &second_opener,
                CancellationToken::new(),
                Duration::from_secs(5),
            )
            .await
            .unwrap_err();
        assert!(
            auth_message(&error).contains("already in progress"),
            "{error:?}"
        );
        assert!(second_opener.captured_urls().is_empty());

        // Release the first flow via cancellation; it reports Cancelled.
        cancel_first.cancel();
        let first_result = tokio::time::timeout(Duration::from_secs(5), first)
            .await
            .expect("first sign-in task finishes after cancellation")
            .expect("first sign-in task does not panic");
        assert!(
            matches!(first_result, Err(YoutubeError::Cancelled)),
            "{first_result:?}"
        );
    }

    struct RecordingRemover(Arc<Mutex<Vec<Uuid>>>);

    impl TokenCacheRemover for RecordingRemover {
        fn remove(&self, account_guid: Uuid) {
            self.0.lock().unwrap().push(account_guid);
        }
    }

    #[test]
    fn sign_out_clears_default_slot_removes_cache_and_serializes() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(
            &dir,
            UserSettings::default(),
            vec![account(Some("default-token"), Some("custom-token"))],
        );
        let removed = Arc::new(Mutex::new(Vec::new()));
        let remover = RecordingRemover(removed.clone());

        sign_out(&store, guid(), &remover).unwrap();

        let graph = store.graph_snapshot();
        let stored = graph.account_by_id(&guid()).unwrap();
        assert_eq!(stored.refresh_token, None);
        assert_eq!(
            stored.refresh_token_custom_api_credentials.as_deref(),
            Some("custom-token")
        );
        assert_eq!(removed.lock().unwrap().as_slice(), [guid()]);

        let written: AccountListRaw = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("accountlist.json")).unwrap(),
        )
        .unwrap();
        let written_account = &written.youtube_accounts.unwrap()[0];
        assert_eq!(written_account.refresh_token, None);
        assert_eq!(
            written_account
                .refresh_token_custom_api_credentials
                .as_deref(),
            Some("custom-token")
        );
    }

    #[test]
    fn sign_out_with_custom_credentials_clears_custom_slot_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_with(
            &dir,
            custom_settings(),
            vec![account(Some("default-token"), Some("custom-token"))],
        );
        let removed = Arc::new(Mutex::new(Vec::new()));
        let remover = RecordingRemover(removed.clone());

        sign_out(&store, guid(), &remover).unwrap();

        let graph = store.graph_snapshot();
        let stored = graph.account_by_id(&guid()).unwrap();
        assert_eq!(stored.refresh_token.as_deref(), Some("default-token"));
        assert_eq!(stored.refresh_token_custom_api_credentials, None);
        assert_eq!(removed.lock().unwrap().as_slice(), [guid()]);
    }
}
