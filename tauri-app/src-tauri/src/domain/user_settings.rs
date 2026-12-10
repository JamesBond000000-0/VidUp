//! User settings, mirroring .NET `UserSettings` (`VidUp.Utils/UserSettings.cs`):
//! exactly the 17 `[JsonProperty]` fields. JSON (de)serialization lives
//! in the raw DTO layer (Task 7); the domain type derives no serde.

use crate::domain::enums::TraceLevel;
use crate::domain::schedule::dotnet_min_naive;
use chrono::NaiveDateTime;

/// User/application settings.
#[derive(Clone, PartialEq, Eq)]
pub struct UserSettings {
    pub trace: bool,
    pub trace_level: TraceLevel,
    pub auto_set_playlists: bool,
    pub last_auto_add_to_playlist: NaiveDateTime,
    pub window_width: Option<i32>,
    pub window_height: Option<i32>,
    pub window_left: Option<i32>,
    pub window_top: Option<i32>,
    pub video_languages_filter: Vec<String>,
    pub postpone_post_upload_action_process_name: Option<String>,
    pub use_custom_youtube_api_credentials: bool,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub network_package_size_in_bytes: i32,
    pub keep_last_upload_per_template: bool,
    pub keep_last_upload_per_template_side: bool,
    pub automation_delay_in_seconds: i32,
}

impl std::fmt::Debug for UserSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserSettings")
            .field("trace", &self.trace)
            .field("trace_level", &self.trace_level)
            .field("auto_set_playlists", &self.auto_set_playlists)
            .field("last_auto_add_to_playlist", &self.last_auto_add_to_playlist)
            .field("window_width", &self.window_width)
            .field("window_height", &self.window_height)
            .field("window_left", &self.window_left)
            .field("window_top", &self.window_top)
            .field("video_languages_filter", &self.video_languages_filter)
            .field(
                "postpone_post_upload_action_process_name",
                &self.postpone_post_upload_action_process_name,
            )
            .field(
                "use_custom_youtube_api_credentials",
                &self.use_custom_youtube_api_credentials,
            )
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "network_package_size_in_bytes",
                &self.network_package_size_in_bytes,
            )
            .field(
                "keep_last_upload_per_template",
                &self.keep_last_upload_per_template,
            )
            .field(
                "keep_last_upload_per_template_side",
                &self.keep_last_upload_per_template_side,
            )
            .field(
                "automation_delay_in_seconds",
                &self.automation_delay_in_seconds,
            )
            .finish()
    }
}

impl Default for UserSettings {
    /// Researched defaults: all `false`/`0`/`None`/empty; `trace_level`
    /// is the zero member `Normal` and `last_auto_add_to_playlist` is
    /// .NET `DateTime.MinValue` (`0001-01-01T00:00:00`).
    fn default() -> Self {
        Self {
            trace: false,
            trace_level: TraceLevel::Normal,
            auto_set_playlists: false,
            last_auto_add_to_playlist: dotnet_min_naive(),
            window_width: None,
            window_height: None,
            window_left: None,
            window_top: None,
            video_languages_filter: Vec::new(),
            postpone_post_upload_action_process_name: None,
            use_custom_youtube_api_credentials: false,
            client_id: None,
            client_secret: None,
            network_package_size_in_bytes: 0,
            keep_last_upload_per_template: false,
            keep_last_upload_per_template_side: false,
            automation_delay_in_seconds: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::TraceLevel;
    use chrono::NaiveDate;

    #[test]
    fn default_equals_researched_defaults() {
        let dotnet_min = NaiveDate::from_ymd_opt(1, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let expected = UserSettings {
            trace: false,
            trace_level: TraceLevel::Normal,
            auto_set_playlists: false,
            last_auto_add_to_playlist: dotnet_min,
            window_width: None,
            window_height: None,
            window_left: None,
            window_top: None,
            video_languages_filter: Vec::new(),
            postpone_post_upload_action_process_name: None,
            use_custom_youtube_api_credentials: false,
            client_id: None,
            client_secret: None,
            network_package_size_in_bytes: 0,
            keep_last_upload_per_template: false,
            keep_last_upload_per_template_side: false,
            automation_delay_in_seconds: 0,
        };
        assert_eq!(UserSettings::default(), expected);
    }

    #[test]
    fn debug_redacts_client_secret() {
        let settings = UserSettings {
            client_secret: Some("SENTINEL_CLIENT_SECRET".to_string()),
            ..Default::default()
        };
        let debug = format!("{settings:?}");
        assert!(!debug.contains("SENTINEL_CLIENT_SECRET"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }

    #[test]
    fn default_last_auto_add_to_playlist_is_dotnet_min_value() {
        assert_eq!(
            UserSettings::default().last_auto_add_to_playlist,
            NaiveDate::from_ymd_opt(1, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        );
        assert_eq!(UserSettings::default().trace_level, TraceLevel::Normal);
    }
}
