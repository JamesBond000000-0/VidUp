//! `settings.json`: the flat `UserSettings` object
//! (`VidUp.Utils/UserSettings.cs:10-59`, 17 fields in declaration
//! order).

use crate::domain::enums::TraceLevel;
use crate::persistence::bytes::{default_min, deserialize_wall_clock, serialize_wall_clock};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

fn default_trace_level() -> TraceLevel {
    TraceLevel::Normal
}

/// Persisted user settings (raw DTO of `domain::UserSettings`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsRaw {
    pub trace: bool,
    #[serde(default = "default_trace_level")]
    pub trace_level: TraceLevel,
    pub auto_set_playlists: bool,
    #[serde(
        serialize_with = "serialize_wall_clock",
        deserialize_with = "deserialize_wall_clock",
        default = "default_min"
    )]
    pub last_auto_add_to_playlist: NaiveDateTime,
    pub window_width: Option<i32>,
    pub window_height: Option<i32>,
    pub window_left: Option<i32>,
    pub window_top: Option<i32>,
    pub video_languages_filter: Option<Vec<String>>,
    pub postpone_post_upload_action_process_name: Option<String>,
    #[serde(rename = "useCustomYouTubeApiCredentials")]
    pub use_custom_youtube_api_credentials: bool,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub network_package_size_in_bytes: i32,
    pub keep_last_upload_per_template: bool,
    pub keep_last_upload_per_template_side: bool,
    pub automation_delay_in_seconds: i32,
}

impl std::fmt::Debug for SettingsRaw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsRaw")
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

impl Default for SettingsRaw {
    /// C# field defaults: false/0/null, `Normal`, `DateTime.MinValue`.
    fn default() -> Self {
        Self {
            trace: false,
            trace_level: default_trace_level(),
            auto_set_playlists: false,
            last_auto_add_to_playlist: default_min(),
            window_width: None,
            window_height: None,
            window_left: None,
            window_top: None,
            video_languages_filter: None,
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

    #[test]
    fn debug_redacts_client_secret() {
        let raw = SettingsRaw {
            client_secret: Some("SENTINEL_RAW_CLIENT_SECRET".to_string()),
            ..Default::default()
        };
        let debug = format!("{raw:?}");
        assert!(!debug.contains("SENTINEL_RAW_CLIENT_SECRET"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }
}
