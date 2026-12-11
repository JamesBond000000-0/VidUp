//! OAuth client credential resolution.
//!
//! Ports the credential selection in
//! `VidUp.Youtube/AuthenticationService/YoutubeAuthentication.cs`
//! (`GetNewAccessTokenAsync` / `SetRefreshTokenOnYoutubeAccountAsync`):
//! when `UseCustomYouTubeApiCredentials` is set, the settings values are
//! used; otherwise the build-time `Credentials.ClientId`/`ClientSecret`
//! defaults apply. In Rust the defaults come from
//! `option_env!("VIDUP_YOUTUBE_CLIENT_ID")` /
//! `option_env!("VIDUP_YOUTUBE_CLIENT_SECRET")` at build time (empty
//! strings when absent, matching the C# source-build defaults).
//!
//! Resolution always happens from a single settings snapshot taken by
//! the caller, so a flow never observes a mix of old and new settings.
//! Empty credentials are returned as-is (Global Constraints deviation 8:
//! Google surfaces the missing-parameter error; there is no client-side
//! early rejection).

use crate::domain::user_settings::UserSettings;

/// Snapshot of the credential-related settings fields, mirroring
/// `UserSettings.UseCustomYouTubeApiCredentials` / `ClientId` /
/// `ClientSecret` (`VidUp.Utils/UserSettings.cs`).
#[derive(Clone, PartialEq, Eq)]
pub struct CredentialSnapshot {
    pub use_custom_youtube_api_credentials: bool,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

impl CredentialSnapshot {
    /// Captures the credential fields from a settings snapshot.
    pub fn from_settings(settings: &UserSettings) -> Self {
        Self {
            use_custom_youtube_api_credentials: settings.use_custom_youtube_api_credentials,
            client_id: settings.client_id.clone(),
            client_secret: settings.client_secret.clone(),
        }
    }
}

impl std::fmt::Debug for CredentialSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredentialSnapshot")
            .field(
                "use_custom_youtube_api_credentials",
                &self.use_custom_youtube_api_credentials,
            )
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// Resolves the `(client_id, client_secret)` pair for a flow: the custom
/// settings values when `use_custom_youtube_api_credentials` is set
/// (`None` becomes `""`, as C# passes the possibly-null settings strings
/// straight to the token request), otherwise the build-time defaults.
pub fn resolve_credentials(snapshot: &CredentialSnapshot) -> (String, String) {
    if snapshot.use_custom_youtube_api_credentials {
        (
            snapshot.client_id.clone().unwrap_or_default(),
            snapshot.client_secret.clone().unwrap_or_default(),
        )
    } else {
        (
            option_env!("VIDUP_YOUTUBE_CLIENT_ID")
                .unwrap_or_default()
                .to_string(),
            option_env!("VIDUP_YOUTUBE_CLIENT_SECRET")
                .unwrap_or_default()
                .to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_credentials_resolve_from_snapshot() {
        let snapshot = CredentialSnapshot {
            use_custom_youtube_api_credentials: true,
            client_id: Some("custom-client-id".to_string()),
            client_secret: Some("custom-client-secret".to_string()),
        };

        let (client_id, client_secret) = resolve_credentials(&snapshot);

        assert_eq!(client_id, "custom-client-id");
        assert_eq!(client_secret, "custom-client-secret");
    }

    #[test]
    fn custom_credentials_missing_values_resolve_to_empty_strings() {
        // C# assigns the (possibly null) settings strings directly and
        // sends them as-is; no client-side rejection (deviation 8).
        let snapshot = CredentialSnapshot {
            use_custom_youtube_api_credentials: true,
            client_id: None,
            client_secret: None,
        };

        assert_eq!(
            resolve_credentials(&snapshot),
            (String::new(), String::new())
        );
    }

    #[test]
    fn default_credentials_resolve_from_build_time_env() {
        let snapshot = CredentialSnapshot {
            use_custom_youtube_api_credentials: false,
            // Ignored on the default path, like C# `Credentials.*`.
            client_id: Some("ignored-id".to_string()),
            client_secret: Some("ignored-secret".to_string()),
        };

        let (client_id, client_secret) = resolve_credentials(&snapshot);

        assert_eq!(
            client_id,
            option_env!("VIDUP_YOUTUBE_CLIENT_ID").unwrap_or_default()
        );
        assert_eq!(
            client_secret,
            option_env!("VIDUP_YOUTUBE_CLIENT_SECRET").unwrap_or_default()
        );
    }

    #[test]
    fn snapshot_from_settings_copies_credential_fields() {
        let mut settings = UserSettings::default();
        settings.use_custom_youtube_api_credentials = true;
        settings.client_id = Some("settings-id".to_string());
        settings.client_secret = Some("settings-secret".to_string());

        let snapshot = CredentialSnapshot::from_settings(&settings);

        assert!(snapshot.use_custom_youtube_api_credentials);
        assert_eq!(snapshot.client_id.as_deref(), Some("settings-id"));
        assert_eq!(snapshot.client_secret.as_deref(), Some("settings-secret"));
    }

    #[test]
    fn debug_redacts_client_secret() {
        let snapshot = CredentialSnapshot {
            use_custom_youtube_api_credentials: true,
            client_id: Some("id".to_string()),
            client_secret: Some("SENTINEL_CLIENT_SECRET".to_string()),
        };

        let debug = format!("{snapshot:?}");

        assert!(!debug.contains("SENTINEL_CLIENT_SECRET"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }
}
