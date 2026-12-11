//! YouTube error types and `StatusInformation` creators.
//!
//! Ports `VidUp.Youtube.Http.HttpStatusException`,
//! `VidUp.Youtube.AuthenticationService.AuthenticationException`,
//! `VidUp.Youtube.StatusInformationCreatorYoutube`, and the exception
//! overload of `VidUp.Business.StatusInformationCreator`.
//!
//! Deviation 1 (plan Global Constraints): the C# exception-wrapping
//! quirk — local auth errors constructed with `IsApiResponseError=true`
//! being caught and re-wrapped with `false` — is not replicated. Auth
//! failures are typed: [`YoutubeError::ApiResponse`] is only an HTTP
//! error response from the auth endpoint, while local auth failures
//! (timeout, validation, transport while authenticating) are
//! [`YoutubeError::Auth`]. Status-information flags follow the variant.
//!
//! Error bodies may contain sensitive material (token-endpoint
//! responses), so they are redacted in `Debug` (and kept out of
//! `Display`); the body stays available programmatically for the
//! quota check and for the status-information message, exactly as the
//! C# creator embeds it there.

use crate::domain::{StatusInformation, StatusInformationType};
use chrono::NaiveDateTime;

/// Mirrors .NET `HttpStatusException` as rendered by
/// `StatusInformationCreatorYoutube.Create(code, [source,] message, HttpStatusException)`
/// detail rendering: `{status} {reason} with content '{body}'.`
/// (`reason` is the C# exception `Message`, i.e. the HTTP reason phrase).
#[derive(Clone, PartialEq, Eq)]
pub struct HttpStatusError {
    pub status: u16,
    pub reason: String,
    pub body: Option<String>,
}

impl HttpStatusError {
    pub fn new(status: u16, reason: impl Into<String>, body: Option<String>) -> Self {
        Self {
            status,
            reason: reason.into(),
            body,
        }
    }

    /// C# quota check: body is non-null and contains `quotaExceeded`
    /// (case-sensitive ordinal substring).
    pub fn is_quota(&self) -> bool {
        self.body
            .as_deref()
            .is_some_and(|body| body.contains("quotaExceeded"))
    }
}

impl std::fmt::Debug for HttpStatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpStatusError")
            .field("status", &self.status)
            .field("reason", &self.reason)
            .field(
                "body",
                &self
                    .body
                    .as_ref()
                    .map(|body| format!("<redacted len={}>", body.len())),
            )
            .finish()
    }
}

impl std::fmt::Display for HttpStatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Body intentionally excluded; see the type-level redaction note.
        write!(f, "{} {}", self.status, self.reason)
    }
}

impl std::error::Error for HttpStatusError {}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum YoutubeError {
    /// Local authentication failure (timeout, state/code validation,
    /// transport while authenticating). `inner` is the pre-rendered
    /// cause description `{TypeName}: {message}` mirroring what the C#
    /// creator produced from `InnerException`; `None` renders as
    /// `no inner exception`.
    Auth {
        message: String,
        inner: Option<String>,
    },
    /// The authentication endpoint returned an HTTP error response.
    ApiResponse(HttpStatusError),
    /// A non-auth endpoint returned an HTTP error status.
    Http(HttpStatusError),
    /// Transport-level failure (no HTTP status), message stringified
    /// at the catch site.
    Transport(String),
    /// User-initiated cancellation.
    Cancelled,
    /// Response parsing failed, message stringified at the catch site.
    Parse(String),
}

impl YoutubeError {
    /// Local auth error without an inner cause (C# `AuthenticationException(message, false)`).
    pub fn auth(message: impl Into<String>) -> Self {
        Self::Auth {
            message: message.into(),
            inner: None,
        }
    }

    /// Local auth error wrapping a non-HTTP cause, rendered the way the
    /// C# creator rendered `InnerException` (`{TypeName}: {message}`).
    pub fn auth_with_inner(
        message: impl Into<String>,
        inner_type_name: &str,
        inner_message: &str,
    ) -> Self {
        Self::Auth {
            message: message.into(),
            inner: Some(format!("{inner_type_name}: {inner_message}")),
        }
    }

    /// True only for HTTP variants whose body contains `quotaExceeded`
    /// (case-sensitive), exactly like the C# creator's check.
    pub fn is_quota(&self) -> bool {
        match self {
            Self::ApiResponse(http) | Self::Http(http) => http.is_quota(),
            _ => false,
        }
    }

    fn type_name(&self) -> &'static str {
        match self {
            Self::Auth { .. } => "Auth",
            Self::ApiResponse(_) => "ApiResponse",
            Self::Http(_) => "Http",
            Self::Transport(_) => "Transport",
            Self::Cancelled => "Cancelled",
            Self::Parse(_) => "Parse",
        }
    }

    fn generic_message(&self) -> String {
        match self {
            Self::Auth { message, .. } => message.clone(),
            Self::ApiResponse(http) | Self::Http(http) => http.to_string(),
            Self::Transport(message) | Self::Parse(message) => message.clone(),
            Self::Cancelled => "cancelled".to_string(),
        }
    }

    /// Port of the `StatusInformationCreatorYoutube.Create(code, message, e)`
    /// overloads, dispatching on the typed variant (the HTTP and generic
    /// arms delegate to [`create_http_status_information`] /
    /// [`create_generic_status_information`] with no source).
    ///
    /// The domain type is a plain struct with public fields and no
    /// constructor/`now` support, so — like the C# `StatusInformation`
    /// constructor's `DateTime.Now` — the timestamp is the current
    /// local wall clock taken here.
    pub fn to_status_information(&self, code: &str, message: &str) -> StatusInformation {
        match self {
            Self::Auth { inner, .. } => {
                let inner_description = inner.as_deref().unwrap_or("no inner exception");
                make_status_information(
                    code,
                    format!("{message} Authentication error: {inner_description}."),
                    StatusInformationType::AuthenticationError,
                )
            }
            Self::ApiResponse(http) => make_status_information(
                code,
                format!(
                    "{message} Authentication error Server denied authentication: \
                     {} {} with content '{}'.",
                    http.status,
                    http.reason,
                    http.body.as_deref().unwrap_or_default()
                ),
                StatusInformationType::AuthenticationError
                    | StatusInformationType::AuthenticationApiResponseError,
            ),
            Self::Http(http) => create_http_status_information(code, None, message, http),
            Self::Transport(_) | Self::Cancelled | Self::Parse(_) => {
                create_generic_status_information(
                    code,
                    None,
                    message,
                    self.type_name(),
                    &self.generic_message(),
                )
            }
        }
    }
}

impl std::fmt::Display for YoutubeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auth {
                message,
                inner: Some(inner),
            } => write!(f, "{message}: {inner}"),
            Self::Auth {
                message,
                inner: None,
            } => f.write_str(message),
            Self::ApiResponse(http) | Self::Http(http) => write!(f, "{http}"),
            Self::Transport(message) | Self::Parse(message) => f.write_str(message),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for YoutubeError {}

fn now_local() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

fn make_status_information(
    code: &str,
    message: String,
    status_information_type: StatusInformationType,
) -> StatusInformation {
    StatusInformation {
        date_time: now_local(),
        code: code.to_string(),
        message,
        status_information_type,
    }
}

fn is_blank(message: &str) -> bool {
    message.trim().is_empty()
}

fn source_prefix(source: Option<&str>) -> String {
    // C#: `source != null` -> `"{source}: "`, even for an empty source.
    source.map_or_else(String::new, |source| format!("{source}: "))
}

/// Port of `StatusInformationCreatorYoutube.Create(code, source, message, HttpStatusException)`
/// (the no-source C# overload passes `source: null`): `QuotaError` when
/// the body contains `quotaExceeded`, else `Other`; blank message
/// becomes `"Server denied request"`; message format is
/// `{source: }{message} {status} {reason} with content '{body}'.`
/// with a missing body rendered as empty (C# null interpolation).
pub fn create_http_status_information(
    code: &str,
    source: Option<&str>,
    message: &str,
    http: &HttpStatusError,
) -> StatusInformation {
    let status_information_type = if http.is_quota() {
        StatusInformationType::QuotaError
    } else {
        StatusInformationType::Other
    };
    let message = if is_blank(message) {
        "Server denied request"
    } else {
        message
    };
    make_status_information(
        code,
        format!(
            "{}{} {} {} with content '{}'.",
            source_prefix(source),
            message,
            http.status,
            http.reason,
            http.body.as_deref().unwrap_or_default()
        ),
        status_information_type,
    )
}

/// Port of `StatusInformationCreator.Create(code, source, message, Exception)`:
/// `Other` flag, blank message becomes `"Something went wrong"`, message
/// format `{source: }{message}: {error_type}: {error_message}` (no
/// trailing period), where `error_type` replaces the C# runtime type
/// name (`e.GetType().Name`).
pub fn create_generic_status_information(
    code: &str,
    source: Option<&str>,
    message: &str,
    error_type: &str,
    error_message: &str,
) -> StatusInformation {
    let message = if is_blank(message) {
        "Something went wrong"
    } else {
        message
    };
    make_status_information(
        code,
        format!(
            "{}{}: {}: {}",
            source_prefix(source),
            message,
            error_type,
            error_message
        ),
        StatusInformationType::Other,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Transcribed from VidUp.Test/StatusInformationCreatorTests.cs (5 cases).
    // C# inputs map to the typed Rust variants per Global Constraints
    // deviation 1: an AuthenticationException with IsApiResponseError=true
    // wrapping an HttpStatusException becomes YoutubeError::ApiResponse;
    // a non-HTTP inner exception stays a local Auth error carrying the
    // inner description ("{TypeName}: {message}") the C# creator rendered.

    #[test]
    fn create_api_response_error_with_http_status_inner_uses_status_details() {
        // C#: new AuthenticationException("auth failed",
        //     new HttpStatusException("Unauthorized", 401, "bad token"), true)
        let exception = YoutubeError::ApiResponse(HttpStatusError {
            status: 401,
            reason: "Unauthorized".to_string(),
            body: Some("bad token".to_string()),
        });

        let result = exception.to_status_information("ERR", "msg");

        assert!(result.message.contains("401"), "{}", result.message);
        assert!(result.message.contains("bad token"), "{}", result.message);
        assert!(result.is_authentication_api_response_error());
        assert!(result.is_authentication_error());
        assert_eq!(
            result.message,
            "msg Authentication error Server denied authentication: \
             401 Unauthorized with content 'bad token'."
        );
        assert_eq!(result.code, "ERR");
    }

    #[test]
    fn create_auth_error_with_generic_inner_does_not_throw() {
        // C#: new AuthenticationException("auth failed",
        //     new InvalidOperationException("something else"), true)
        // Typed deviation: a non-HTTP inner is not an API response, so this
        // is a local Auth error (no ApiResponse flag / "Server denied
        // authentication" text), keeping the inner type name in the message.
        let exception = YoutubeError::auth_with_inner(
            "auth failed",
            "InvalidOperationException",
            "something else",
        );

        let result = exception.to_status_information("ERR", "msg");

        assert!(
            result.message.contains("InvalidOperationException"),
            "{}",
            result.message
        );
        assert_eq!(
            result.message,
            "msg Authentication error: InvalidOperationException: something else."
        );
        assert!(result.is_authentication_error());
        assert!(!result.is_authentication_api_response_error());
    }

    #[test]
    fn create_without_inner_exception_does_not_throw() {
        // C#: new AuthenticationException("auth failed", false)
        let exception = YoutubeError::auth("auth failed");

        let result = exception.to_status_information("ERR", "msg");

        assert!(
            result.message.contains("no inner exception"),
            "{}",
            result.message
        );
        assert_eq!(
            result.message,
            "msg Authentication error: no inner exception."
        );
        assert!(result.is_authentication_error());
        assert!(!result.is_authentication_api_response_error());
    }

    #[test]
    fn create_http_status_with_null_content_does_not_throw() {
        // C#: new HttpStatusException("error", 500, null)
        //     Create("ERR", "source", "msg", exception)
        let exception = HttpStatusError {
            status: 500,
            reason: "error".to_string(),
            body: None,
        };

        let result = create_http_status_information("ERR", Some("source"), "msg", &exception);

        assert!(result.is_other_error());
        assert!(!result.is_quota_error());
        assert_eq!(result.message, "source: msg 500 error with content ''.");
    }

    #[test]
    fn create_http_status_with_quota_content_is_quota_error() {
        // C#: new HttpStatusException("error", 403, "{\"error\":\"quotaExceeded\"}")
        //     Create("ERR", "source", "msg", exception)
        let exception = HttpStatusError {
            status: 403,
            reason: "error".to_string(),
            body: Some("{\"error\":\"quotaExceeded\"}".to_string()),
        };

        let result = create_http_status_information("ERR", Some("source"), "msg", &exception);

        assert!(result.is_quota_error());
        assert_eq!(
            result.message,
            "source: msg 403 error with content '{\"error\":\"quotaExceeded\"}'."
        );
        assert!(exception.is_quota());
        assert!(YoutubeError::Http(exception).is_quota());
    }

    #[test]
    fn is_quota_is_case_sensitive_substring_on_body() {
        for body in [
            "quotaexceeded",
            "QuotaExceeded",
            "QUOTAEXCEEDED",
            "quota exceeded",
        ] {
            let exception = HttpStatusError {
                status: 403,
                reason: "Forbidden".to_string(),
                body: Some(body.to_string()),
            };
            assert!(!exception.is_quota(), "{body}");
            let result = create_http_status_information("ERR", None, "msg", &exception);
            assert!(result.is_other_error(), "{body}: {}", result.message);
        }
        // No body / non-HTTP variants are never quota errors.
        assert!(!YoutubeError::auth("auth failed").is_quota());
        assert!(!YoutubeError::Transport("quotaExceeded".to_string()).is_quota());
        assert!(!YoutubeError::Cancelled.is_quota());
    }

    #[test]
    fn http_creator_blank_message_becomes_server_denied_request() {
        let exception = HttpStatusError {
            status: 500,
            reason: "error".to_string(),
            body: None,
        };

        let result = create_http_status_information("ERR", None, "  ", &exception);
        assert_eq!(
            result.message,
            "Server denied request 500 error with content ''."
        );
        assert!(result.is_other_error());

        // YoutubeError::Http dispatch uses the no-source overload.
        let dispatched = YoutubeError::Http(exception).to_status_information("ERR", "msg");
        assert_eq!(dispatched.message, "msg 500 error with content ''.");
    }

    #[test]
    fn generic_creator_formats_type_and_message_and_blank_becomes_something_wrong() {
        let result = create_generic_status_information(
            "ERR",
            Some("source"),
            "msg",
            "InvalidOperationException",
            "boom",
        );
        assert_eq!(
            result.message,
            "source: msg: InvalidOperationException: boom"
        );
        assert!(result.is_other_error());

        let blank = create_generic_status_information(
            "ERR",
            None,
            " ",
            "InvalidOperationException",
            "boom",
        );
        assert_eq!(
            blank.message,
            "Something went wrong: InvalidOperationException: boom"
        );
        assert!(blank.is_other_error());
    }

    #[test]
    fn transport_dispatches_to_generic_creator() {
        let result = YoutubeError::Transport("connection reset".to_string())
            .to_status_information("ERR0027", "Upload failed.");
        assert!(result.is_other_error());
        assert_eq!(
            result.message,
            "Upload failed.: Transport: connection reset"
        );
        assert_eq!(result.code, "ERR0027");
    }

    #[test]
    fn debug_redacts_http_body_but_keeps_status() {
        let secret = "super-secret-token-body";
        let http = HttpStatusError {
            status: 401,
            reason: "Unauthorized".to_string(),
            body: Some(secret.to_string()),
        };

        let http_debug = format!("{http:?}");
        assert!(http_debug.contains("401"), "{http_debug}");
        assert!(http_debug.contains("<redacted"), "{http_debug}");
        assert!(!http_debug.contains(secret), "{http_debug}");

        for error in [
            YoutubeError::Http(http.clone()),
            YoutubeError::ApiResponse(http.clone()),
        ] {
            let debug = format!("{error:?}");
            assert!(debug.contains("401"), "{debug}");
            assert!(debug.contains("<redacted"), "{debug}");
            assert!(!debug.contains(secret), "{debug}");
            // The body remains available programmatically for quota checks.
            assert!(matches!(
                error,
                YoutubeError::Http(_) | YoutubeError::ApiResponse(_)
            ));
        }
        assert_eq!(http.body.as_deref(), Some(secret));
    }
}
