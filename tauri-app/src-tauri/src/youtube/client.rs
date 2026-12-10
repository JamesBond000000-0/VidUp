//! Shared reqwest clients for the YouTube API.
//!
//! Both clients disable redirect following (`redirect::Policy::none()`),
//! matching C# `HttpClient` usage where 3xx responses must surface to
//! the caller (the upload engine depends on seeing 308 responses).
//! The standard client carries the 100-second timeout used for token
//! and API requests; Task 5 extends this module with the upload client
//! (infinite timeout) and the token cache service.

use std::time::Duration;

/// Timeout of the standard (token/API) client, mirroring the C#
/// `HttpClient` default-timeout usage in the YouTube services.
pub const STANDARD_CLIENT_TIMEOUT: Duration = Duration::from_secs(100);

/// Builds the standard reqwest client: 100-second request timeout and
/// no redirect following.
pub fn standard_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(STANDARD_CLIENT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("standard reqwest client build cannot fail with static config")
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
}
