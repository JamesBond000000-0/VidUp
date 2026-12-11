//! `uploads.json`: a root JSON array of upload records
//! (`Upload.cs:19-67`, 24 persisted fields in declaration order).
//! Reference fields are ID strings (`playlist`, `template`,
//! `youtubeAccount`); the JSON keys `uploadStatus`/
//! `statusInformation` differ from the domain field names.

use crate::domain::enums::{StatusInformationType, UplStatus, Visibility};
use crate::persistence::bytes::{
    default_min, deserialize_null_as_empty, deserialize_opt_wall_clock, deserialize_wall_clock,
    serialize_opt_wall_clock, serialize_wall_clock,
};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn default_upload_status() -> UplStatus {
    UplStatus::ReadyForUpload
}
fn default_visibility() -> Visibility {
    Visibility::Public
}
fn default_status_information_type() -> StatusInformationType {
    StatusInformationType::empty()
}

/// One `statusInformation` entry (nested object,
/// `StatusInformation.cs:9-16`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatusInformationRaw {
    #[serde(
        serialize_with = "serialize_wall_clock",
        deserialize_with = "deserialize_wall_clock",
        default = "default_min"
    )]
    pub date_time: NaiveDateTime,
    pub code: String,
    pub message: String,
    #[serde(default = "default_status_information_type")]
    pub status_information_type: StatusInformationType,
}

impl Default for StatusInformationRaw {
    fn default() -> Self {
        Self {
            date_time: default_min(),
            code: String::new(),
            message: String::new(),
            status_information_type: default_status_information_type(),
        }
    }
}

/// One persisted upload record.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UploadRaw {
    pub guid: Uuid,
    #[serde(
        serialize_with = "serialize_wall_clock",
        deserialize_with = "deserialize_wall_clock",
        default = "default_min"
    )]
    pub created: NaiveDateTime,
    #[serde(
        serialize_with = "serialize_wall_clock",
        deserialize_with = "deserialize_wall_clock",
        default = "default_min"
    )]
    pub last_modified: NaiveDateTime,
    #[serde(
        serialize_with = "serialize_opt_wall_clock",
        deserialize_with = "deserialize_opt_wall_clock",
        default
    )]
    pub upload_start: Option<NaiveDateTime>,
    #[serde(
        serialize_with = "serialize_opt_wall_clock",
        deserialize_with = "deserialize_opt_wall_clock",
        default
    )]
    pub upload_end: Option<NaiveDateTime>,
    pub file_path: String,
    pub thumbnail_file_path: Option<String>,
    pub playlist: Option<String>,
    pub template: Option<Uuid>,
    #[serde(rename = "uploadStatus", default = "default_upload_status")]
    pub status: UplStatus,
    #[serde(
        serialize_with = "serialize_opt_wall_clock",
        deserialize_with = "deserialize_opt_wall_clock",
        default
    )]
    pub publish_at: Option<NaiveDateTime>,
    #[serde(default, deserialize_with = "deserialize_null_as_empty")]
    pub status_information: Vec<StatusInformationRaw>,
    pub title: String,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_as_empty")]
    pub tags: Vec<String>,
    #[serde(default = "default_visibility")]
    pub visibility: Visibility,
    pub resumable_session_uri: Option<String>,
    pub bytes_sent: i64,
    pub video_id: Option<String>,
    pub not_exists_on_youtube: bool,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category: Option<i32>,
    pub youtube_account: Uuid,
}

impl Default for UploadRaw {
    fn default() -> Self {
        Self {
            guid: Uuid::default(),
            created: default_min(),
            last_modified: default_min(),
            upload_start: None,
            upload_end: None,
            file_path: String::new(),
            thumbnail_file_path: None,
            playlist: None,
            template: None,
            status: default_upload_status(),
            publish_at: None,
            status_information: Vec::new(),
            title: String::new(),
            description: None,
            tags: Vec::new(),
            visibility: default_visibility(),
            resumable_session_uri: None,
            bytes_sent: 0,
            video_id: None,
            not_exists_on_youtube: false,
            video_language: None,
            description_language: None,
            category: None,
            youtube_account: Uuid::default(),
        }
    }
}

impl std::fmt::Debug for UploadRaw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadRaw")
            .field("guid", &self.guid)
            .field("created", &self.created)
            .field("last_modified", &self.last_modified)
            .field("upload_start", &self.upload_start)
            .field("upload_end", &self.upload_end)
            .field("file_path", &self.file_path)
            .field("thumbnail_file_path", &self.thumbnail_file_path)
            .field("playlist", &self.playlist)
            .field("template", &self.template)
            .field("status", &self.status)
            .field("publish_at", &self.publish_at)
            .field("status_information", &self.status_information)
            .field("title", &self.title)
            .field("description", &self.description)
            .field("tags", &self.tags)
            .field("visibility", &self.visibility)
            .field(
                "resumable_session_uri",
                &self.resumable_session_uri.as_ref().map(|_| "<redacted>"),
            )
            .field("bytes_sent", &self.bytes_sent)
            .field("video_id", &self.video_id)
            .field("not_exists_on_youtube", &self.not_exists_on_youtube)
            .field("video_language", &self.video_language)
            .field("description_language", &self.description_language)
            .field("category", &self.category)
            .field("youtube_account", &self.youtube_account)
            .finish()
    }
}

/// Root shape of `uploads.json` (a bare array).
pub type AllUploadsRaw = Vec<UploadRaw>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_resumable_session_uri() {
        let raw = UploadRaw {
            resumable_session_uri: Some(
                "https://example.invalid/SENTINEL_RAW_SESSION_URI".to_string(),
            ),
            ..Default::default()
        };
        let debug = format!("{raw:?}");
        assert!(!debug.contains("SENTINEL_RAW_SESSION_URI"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }
}
