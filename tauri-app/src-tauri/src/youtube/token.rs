//! Token endpoint response parsing.
//!
//! Ports `TokenResponseParser` (`VidUp.Youtube/AuthenticationService`).
//! `now` is injected instead of reading the wall clock (the C# code calls
//! `DateTime.Now`); the expiry is `now + expires_in` seconds.
//!
//! The C# parser deserializes into `Dictionary<string, string>`, so a JSON
//! number `3600` arrives as the string `"3600"`. That coercion is replicated
//! for `expires_in` only: JSON numbers and numeric strings are both accepted
//! (`Number -> string -> parse`, like the C# `int.TryParse`). Token fields
//! are accepted only as JSON strings.

use std::time::{Duration, Instant};

use super::error::YoutubeError;

/// Mirrors C# `AccessToken` (`Token`, `Expiry`). `Debug` redacts the token,
/// which is credential material, following the conventions in `error.rs`.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessToken {
    pub token: String,
    pub expiry: Instant,
}

impl std::fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessToken")
            .field("token", &format!("<redacted len={}>", self.token.len()))
            .field("expiry", &self.expiry)
            .finish()
    }
}

const MISSING_ACCESS_TOKEN: &str = "Token endpoint response does not contain an access_token.";
const INVALID_EXPIRES_IN: &str = "Token endpoint response does not contain a valid expires_in.";

/// Port of `TokenResponseParser.ParseAccessTokenResponse`.
///
/// A missing, non-string, or blank (empty/whitespace, C# `IsNullOrWhiteSpace`)
/// `access_token` — including a JSON `null` body, which deserializes to a
/// null dictionary in C# — is a [`YoutubeError::Parse`] with the C# message.
/// `expires_in` must parse as an `i32` (C# `int.TryParse`); there is no
/// positivity check, so zero/negative values yield a present/past expiry.
pub fn parse_access_token_response(json: &str, now: Instant) -> Result<AccessToken, YoutubeError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| YoutubeError::Parse(e.to_string()))?;
    let object = value.as_object();

    let token = object
        .and_then(|object| object.get("access_token"))
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| YoutubeError::Parse(MISSING_ACCESS_TOKEN.to_string()))?;

    let expires_in_seconds = object
        .and_then(|object| object.get("expires_in"))
        .and_then(parse_expires_in)
        .ok_or_else(|| YoutubeError::Parse(INVALID_EXPIRES_IN.to_string()))?;

    // C#: DateTime.Now.AddSeconds(expiresInSeconds); no positivity check.
    let expiry = if expires_in_seconds >= 0 {
        now.checked_add(Duration::from_secs(expires_in_seconds as u64))
    } else {
        now.checked_sub(Duration::from_secs(expires_in_seconds.unsigned_abs() as u64))
    }
    .ok_or_else(|| YoutubeError::Parse(INVALID_EXPIRES_IN.to_string()))?;

    Ok(AccessToken {
        token: token.to_string(),
        expiry,
    })
}

/// Port of `TokenResponseParser.GetRefreshTokenToStore`: the response's
/// `refresh_token` when present as a non-blank string, otherwise `existing`
/// (returned unchanged). Unparseable and `null` bodies also keep `existing`.
pub fn refresh_token_to_store(json: &str, existing: Option<&str>) -> Option<String> {
    let refresh_token = serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|value| {
            value
                .as_object()?
                .get("refresh_token")?
                .as_str()
                .filter(|token| !token.trim().is_empty())
                .map(str::to_string)
        });

    refresh_token.or_else(|| existing.map(str::to_string))
}

/// Replicates C# `int.TryParse` over the `Dictionary<string, string>`
/// coercion: a JSON number is stringified first (`3600` -> `"3600"`, so
/// `3600.5` -> `"3600.5"` fails), and numeric strings are accepted with the
/// leading/trailing whitespace and sign `TryParse` allows.
fn parse_expires_in(value: &serde_json::Value) -> Option<i32> {
    match value {
        serde_json::Value::Number(number) => number.to_string().parse::<i32>().ok(),
        serde_json::Value::String(text) => text.trim().parse::<i32>().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Transcribed from VidUp.Test/TokenResponseParserTests.cs (7 cases).
    // The C# expiry window (now+3590s..now+3610s) collapses to an exact
    // equality here because `now` is injected.

    fn parse_error_message(result: Result<AccessToken, YoutubeError>) -> String {
        match result {
            Err(YoutubeError::Parse(message)) => message,
            Err(other) => panic!("expected Parse error, got {other:?}"),
            Ok(token) => panic!("expected Parse error, got Ok({token:?})"),
        }
    }

    #[test]
    fn valid_response_returns_token_and_expiry() {
        let now = Instant::now();

        let token = parse_access_token_response(
            "{\"access_token\":\"ya29.token\",\"expires_in\":3600,\"token_type\":\"Bearer\"}",
            now,
        )
        .unwrap();

        assert_eq!(token.token, "ya29.token");
        assert_eq!(token.expiry, now + Duration::from_secs(3600));
    }

    #[test]
    fn missing_access_token_is_parse_error() {
        let message = parse_error_message(parse_access_token_response(
            "{\"expires_in\":3600}",
            Instant::now(),
        ));
        assert_eq!(message, MISSING_ACCESS_TOKEN);
    }

    #[test]
    fn missing_expires_in_is_parse_error() {
        let message = parse_error_message(parse_access_token_response(
            "{\"access_token\":\"ya29.token\"}",
            Instant::now(),
        ));
        assert_eq!(message, INVALID_EXPIRES_IN);
    }

    #[test]
    fn refresh_token_to_store_response_has_token_returns_response_token() {
        let result = refresh_token_to_store(
            "{\"access_token\":\"a\",\"refresh_token\":\"new-refresh\"}",
            Some("old-refresh"),
        );
        assert_eq!(result.as_deref(), Some("new-refresh"));
    }

    #[test]
    fn refresh_token_to_store_response_missing_keeps_existing() {
        let result = refresh_token_to_store(
            "{\"access_token\":\"a\",\"expires_in\":3600}",
            Some("old-refresh"),
        );
        assert_eq!(result.as_deref(), Some("old-refresh"));
    }

    #[test]
    fn refresh_token_to_store_response_empty_token_keeps_existing() {
        let result = refresh_token_to_store(
            "{\"access_token\":\"a\",\"refresh_token\":\"\"}",
            Some("old-refresh"),
        );
        assert_eq!(result.as_deref(), Some("old-refresh"));
    }

    #[test]
    fn refresh_token_to_store_response_missing_and_no_existing_returns_none() {
        let result = refresh_token_to_store("{\"access_token\":\"a\",\"expires_in\":3600}", None);
        assert_eq!(result, None);
    }

    // Blank / null edges from the research notes.

    #[test]
    fn blank_access_token_is_parse_error() {
        for json in [
            "{\"access_token\":\"\",\"expires_in\":3600}",
            "{\"access_token\":\"   \",\"expires_in\":3600}",
            "{\"access_token\":null,\"expires_in\":3600}",
        ] {
            let message = parse_error_message(parse_access_token_response(json, Instant::now()));
            assert_eq!(message, MISSING_ACCESS_TOKEN, "{json}");
        }
    }

    #[test]
    fn null_content_is_parse_error_and_keeps_existing_refresh_token() {
        let message = parse_error_message(parse_access_token_response("null", Instant::now()));
        assert_eq!(message, MISSING_ACCESS_TOKEN);

        assert_eq!(
            refresh_token_to_store("null", Some("old-refresh")).as_deref(),
            Some("old-refresh")
        );
        assert_eq!(refresh_token_to_store("null", None), None);
    }

    #[test]
    fn numeric_string_expires_in_is_accepted_like_csharp_dictionary_coercion() {
        let now = Instant::now();
        let token =
            parse_access_token_response("{\"access_token\":\"t\",\"expires_in\":\"3600\"}", now)
                .unwrap();
        assert_eq!(token.expiry, now + Duration::from_secs(3600));
    }

    #[test]
    fn non_positive_expires_in_is_not_rejected() {
        // C# has no positivity check: AddSeconds(negative) yields a past expiry.
        let now = Instant::now();
        let token = parse_access_token_response("{\"access_token\":\"t\",\"expires_in\":-60}", now)
            .unwrap();
        assert_eq!(token.expiry, now - Duration::from_secs(60));

        let token =
            parse_access_token_response("{\"access_token\":\"t\",\"expires_in\":0}", now).unwrap();
        assert_eq!(token.expiry, now);
    }

    #[test]
    fn invalid_expires_in_is_parse_error() {
        for json in [
            "{\"access_token\":\"t\",\"expires_in\":\"abc\"}",
            "{\"access_token\":\"t\",\"expires_in\":3600.5}",
            "{\"access_token\":\"t\",\"expires_in\":null}",
            "{\"access_token\":\"t\",\"expires_in\":2147483648}",
        ] {
            let message = parse_error_message(parse_access_token_response(json, Instant::now()));
            assert_eq!(message, INVALID_EXPIRES_IN, "{json}");
        }
    }

    #[test]
    fn non_string_access_token_is_parse_error() {
        // Tokens are accepted only as JSON strings (no number coercion).
        let message = parse_error_message(parse_access_token_response(
            "{\"access_token\":123,\"expires_in\":3600}",
            Instant::now(),
        ));
        assert_eq!(message, MISSING_ACCESS_TOKEN);
    }

    #[test]
    fn malformed_json_is_parse_error_and_refresh_falls_back_to_existing() {
        assert!(matches!(
            parse_access_token_response("not json", Instant::now()),
            Err(YoutubeError::Parse(_))
        ));
        assert!(matches!(
            parse_access_token_response("", Instant::now()),
            Err(YoutubeError::Parse(_))
        ));
        assert_eq!(
            refresh_token_to_store("not json", Some("old-refresh")).as_deref(),
            Some("old-refresh")
        );
        assert_eq!(refresh_token_to_store("not json", None), None);
    }

    #[test]
    fn whitespace_refresh_token_keeps_existing() {
        let result = refresh_token_to_store(
            "{\"access_token\":\"a\",\"refresh_token\":\"   \"}",
            Some("old-refresh"),
        );
        assert_eq!(result.as_deref(), Some("old-refresh"));
    }

    #[test]
    fn debug_redacts_token() {
        let token = AccessToken {
            token: "super-secret-token".to_string(),
            expiry: Instant::now(),
        };
        let debug = format!("{token:?}");
        assert!(debug.contains("<redacted"), "{debug}");
        assert!(!debug.contains("super-secret-token"), "{debug}");
    }
}
