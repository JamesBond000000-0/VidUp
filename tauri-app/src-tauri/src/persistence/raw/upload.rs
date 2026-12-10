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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Root shape of `uploads.json` (a bare array).
pub type AllUploadsRaw = Vec<UploadRaw>;
