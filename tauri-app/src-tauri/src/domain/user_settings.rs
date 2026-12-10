//! User settings, mirroring .NET `UserSettings` (`VidUp.Utils/UserSettings.cs`):
//! exactly the 17 `[JsonProperty]` fields. JSON (de)serialization lives
//! in the raw DTO layer (Task 7); the domain type derives no serde.

use crate::domain::enums::TraceLevel;
use crate::domain::schedule::dotnet_min_naive;
use chrono::NaiveDateTime;

/// User/application settings.
#[derive(Debug, Clone, PartialEq, Eq)]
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
