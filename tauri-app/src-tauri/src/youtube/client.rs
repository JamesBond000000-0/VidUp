//! Shared reqwest clients for the YouTube API.
//!
//! Both clients disable redirect following (`redirect::Policy::none()`),
//! matching C# `HttpClient` usage where 3xx responses must surface to
//! the caller (the upload engine depends on seeing 308 responses).
//! The standard client carries the 100-second timeout used for token
//! and API requests; the upload client has no request timeout
//! (C# `Timeout.InfiniteTimeSpan`).
//!
//! Sharing (implementer's choice, brief Task 5): one process-wide
//! instance of each client behind a [`std::sync::OnceLock`], mirroring
//! the C# static `HttpHelper.standardClient`/`uploadClient` fields.
//! The accessors return a clone of the shared handle (reqwest clients
//! are cheap connection-pool handles), so `TokenService` and
//! `AuthService` share the same pools instead of building per-service
//! clients.

use std::sync::OnceLock;
use std::time::Duration;

/// Timeout of the standard (token/API) client, mirroring the C#
/// `HttpClient` default-timeout usage in the YouTube services.
pub const STANDARD_CLIENT_TIMEOUT: Duration = Duration::from_secs(100);

static STANDARD_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static UPLOAD_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

/// The shared standard reqwest client: 100-second request timeout and
/// no redirect following.
pub fn standard_client() -> reqwest::Client {
    STANDARD_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(STANDARD_CLIENT_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("standard reqwest client build cannot fail with static config")
        })
        .clone()
}

/// The shared upload reqwest client: no request timeout (C#
/// `Timeout.InfiniteTimeSpan` on `uploadClient`) and no redirect
/// following (308 responses must reach the resumable-upload engine).
pub fn upload_client() -> reqwest::Client {
    UPLOAD_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("upload reqwest client build cannot fail with static config")
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn standard_client_does_not_follow_redirects() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/redirect"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "/target"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/target"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let response = standard_client()
            .get(format!("{}/redirect", server.uri()))
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 302);
    }

    #[tokio::test]
    async fn upload_client_does_not_follow_redirects() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/redirect"))
            .respond_with(ResponseTemplate::new(308).insert_header("location", "/target"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/target"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let response = upload_client()
            .get(format!("{}/redirect", server.uri()))
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 308);
    }

    #[tokio::test]
    async fn upload_client_waits_for_slow_response() {
        // No (short) timeout: a delayed response still completes. The
        // truly infinite timeout is structural (no `.timeout(..)` call).
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow"))
            .respond_with(
                ResponseTemplate::new(200).set_delay(std::time::Duration::from_millis(300)),
            )
            .mount(&server)
            .await;

        let response = upload_client()
            .get(format!("{}/slow", server.uri()))
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 200);
    }
}
