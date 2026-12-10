//! YouTube account, mirroring .NET `Drexel.VidUp.Business.YoutubeAccount`
//! (`VidUp.Business/YoutubeAccount.cs`): exactly the four `[JsonProperty]`
//! fields. JSON (de)serialization lives in the raw DTO layer (Task 7);
//! the domain type derives no serde.
//!
//! Security note: `refresh_token` fields are credentials. They must never
//! be passed to the frontend, emitted as events, or written to logs.

use uuid::Uuid;

/// A YouTube account with its OAuth refresh tokens.
#[derive(Clone, PartialEq, Eq)]
pub struct YoutubeAccount {
    pub guid: Uuid,
    pub name: String,
    pub refresh_token: Option<String>,
    pub refresh_token_custom_api_credentials: Option<String>,
}

impl std::fmt::Debug for YoutubeAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YoutubeAccount")
            .field("guid", &self.guid)
            .field("name", &self.name)
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "refresh_token_custom_api_credentials",
                &self
                    .refresh_token_custom_api_credentials
                    .as_ref()
                    .map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl YoutubeAccount {
    /// The token selected by the custom-credentials setting, mirroring
    /// C# `ActiveRefreshToken` (`YoutubeAccount.cs:41-52`): the custom
    /// API credentials token when `use_custom_youtube_api_credentials`
    /// is set, otherwise the regular refresh token.
    pub fn active_refresh_token(&self, use_custom_youtube_api_credentials: bool) -> Option<&str> {
        if use_custom_youtube_api_credentials {
            self.refresh_token_custom_api_credentials.as_deref()
        } else {
            self.refresh_token.as_deref()
        }
    }

    /// Whether the active token is present and non-blank, mirroring
    /// C# `IsAuthenticated` (rejects null/empty/whitespace tokens).
    pub fn is_authenticated(&self, use_custom_youtube_api_credentials: bool) -> bool {
        self.active_refresh_token(use_custom_youtube_api_credentials)
            .map(|token| !token.trim().is_empty())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn sample_account() -> YoutubeAccount {
        YoutubeAccount {
            guid: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
            name: "DefaultAccount".to_string(),
            refresh_token: Some("normal-token".to_string()),
            refresh_token_custom_api_credentials: Some("custom-token".to_string()),
        }
    }

    #[test]
    fn constructs_from_fixture_values() {
        let account = sample_account();
        assert_eq!(
            account.guid,
            Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap()
        );
        assert_eq!(account.name, "DefaultAccount");
        assert_eq!(account.refresh_token.as_deref(), Some("normal-token"));
    }

    #[test]
    fn active_refresh_token_honors_passed_flag() {
        let account = sample_account();
        assert_eq!(account.active_refresh_token(false), Some("normal-token"));
        assert_eq!(account.active_refresh_token(true), Some("custom-token"));
    }

    #[test]
    fn active_refresh_token_none_when_token_missing() {
        let account = YoutubeAccount {
            refresh_token: None,
            refresh_token_custom_api_credentials: None,
            ..sample_account()
        };
        assert_eq!(account.active_refresh_token(false), None);
        assert_eq!(account.active_refresh_token(true), None);
        assert!(!account.is_authenticated(false));
    }

    #[test]
    fn debug_redacts_refresh_tokens() {
        let mut account = sample_account();
        account.refresh_token = Some("SENTINEL_REFRESH_TOKEN".to_string());
        account.refresh_token_custom_api_credentials = Some("SENTINEL_CUSTOM_TOKEN".to_string());
        let debug = format!("{account:?}");
        assert!(!debug.contains("SENTINEL_REFRESH_TOKEN"), "{debug}");
        assert!(!debug.contains("SENTINEL_CUSTOM_TOKEN"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }

    #[test]
    fn is_authenticated_follows_active_token_and_rejects_blank() {
        let account = sample_account();
        assert!(account.is_authenticated(false));
        assert!(account.is_authenticated(true));
        let blank = YoutubeAccount {
            refresh_token: Some("   ".to_string()),
            ..sample_account()
        };
        assert!(!blank.is_authenticated(false));
        assert!(blank.is_authenticated(true));
    }
}
