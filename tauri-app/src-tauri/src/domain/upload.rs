//! A single file upload, mirroring .NET `Drexel.VidUp.Business.Upload`
//! (`VidUp.Business/Upload.cs:19-67`): exactly the `[JsonProperty]`
//! fields, in declaration order. Object references become domain-typed
//! ids (`template` -> `template_id`, `playlist` -> `playlist_id`,
//! `category` -> `category_id`, `youtubeAccount` ->
//! `youtube_account_id`), and `CultureInfo` languages become plain
//! strings. JSON keys differ from field names for two fields
//! (`status` is `uploadStatus`, `status_information` is
//! `statusInformation`); that mapping is owned by the raw DTO layer
//! (Task 7). The domain type derives no serde.

use crate::domain::enums::{UplStatus, Visibility};
use crate::domain::status_information::StatusInformation;
use chrono::NaiveDateTime;
use uuid::Uuid;

/// One upload and its persisted state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub guid: Uuid,
    pub created: NaiveDateTime,
    pub last_modified: NaiveDateTime,
    pub upload_start: Option<NaiveDateTime>,
    pub upload_end: Option<NaiveDateTime>,
    pub file_path: String,
    pub thumbnail_file_path: Option<String>,
    pub playlist_id: Option<String>,
    pub template_id: Option<Uuid>,
    pub status: UplStatus,
    /// The status as read from disk, recorded by
    /// [`Upload::normalize_after_load`]. Non-persisted: mirrors C#
    /// `uploadStatusOnDeserialization` (no `[JsonProperty]`), which the
    /// upload-progress loader uses to detect an interrupted upload.
    pub status_on_deserialization: Option<UplStatus>,
    pub publish_at: Option<NaiveDateTime>,
    pub status_information: Vec<StatusInformation>,
    pub title: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub visibility: Visibility,
    pub resumable_session_uri: Option<String>,
    pub bytes_sent: i64,
    pub video_id: Option<String>,
    pub not_exists_on_youtube: bool,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category_id: Option<i32>,
    pub youtube_account_id: Uuid,
}

impl Upload {
    /// Post-load normalization, mirroring C# `[OnDeserialized]`
    /// (`Upload.cs:518-539`): record the on-disk status in
    /// `status_on_deserialization`, then map a live `Uploading` status
    /// to `Stopped` (the upload was interrupted by the shutdown). The
    /// C# code assigns the field directly rather than through the
    /// `UploadStatus` setter, so there are no setter side effects —
    /// `status_information` and `tags` are preserved, not cleared.
    /// The null-to-empty `tags`/`status_information` normalization in
    /// the same C# method happens in the raw DTO layer (Task 7),
    /// because domain `Vec` fields cannot be `null`.
    pub fn normalize_after_load(&mut self) {
        self.status_on_deserialization = Some(self.status);
        if self.status == UplStatus::Uploading {
            self.status = UplStatus::Stopped;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{StatusInformationType, UplStatus, Visibility};
    use crate::domain::status_information::StatusInformation;
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn stamp() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn sample_upload(status: UplStatus) -> Upload {
        Upload {
            guid: Uuid::parse_str("22222222-3333-4444-5555-666666666666").unwrap(),
            created: stamp(),
            last_modified: stamp(),
            upload_start: Some(stamp()),
            upload_end: None,
            file_path: r"C:\Videos\first.mkv".to_string(),
            thumbnail_file_path: Some(r"C:\Videos\first.jpg".to_string()),
            playlist_id: Some("FirstPlaylistId".to_string()),
            template_id: Some(Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap()),
            status,
            status_on_deserialization: None,
            publish_at: None,
            status_information: vec![StatusInformation {
                date_time: stamp(),
                code: "500".to_string(),
                message: "Boom".to_string(),
                status_information_type: StatusInformationType::Other,
            }],
            title: "First Upload".to_string(),
            description: Some("First Description".to_string()),
            tags: vec!["tag".to_string()],
            visibility: Visibility::Unlisted,
            resumable_session_uri: Some("https://example.invalid/upload".to_string()),
            bytes_sent: 42,
            video_id: Some("dQw4w9WgXcQ".to_string()),
            not_exists_on_youtube: false,
            video_language: Some("en-US".to_string()),
            description_language: None,
            category_id: Some(24),
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
        }
    }

    #[test]
    fn constructs_from_fixture_values() {
        let upload = sample_upload(UplStatus::ReadyForUpload);
        assert_eq!(
            upload.guid,
            Uuid::parse_str("22222222-3333-4444-5555-666666666666").unwrap()
        );
        assert_eq!(upload.created, stamp());
        assert_eq!(upload.last_modified, stamp());
        assert_eq!(upload.upload_start, Some(stamp()));
        assert_eq!(upload.upload_end, None);
        assert_eq!(upload.file_path, r"C:\Videos\first.mkv");
        assert_eq!(upload.playlist_id.as_deref(), Some("FirstPlaylistId"));
        assert_eq!(
            upload.template_id,
            Some(Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap())
        );
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
        assert_eq!(upload.status_on_deserialization, None);
        assert_eq!(upload.publish_at, None);
        assert_eq!(upload.status_information.len(), 1);
        assert_eq!(upload.title, "First Upload");
        assert_eq!(upload.visibility, Visibility::Unlisted);
        assert_eq!(upload.bytes_sent, 42);
        assert_eq!(upload.video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert!(!upload.not_exists_on_youtube);
        assert_eq!(upload.category_id, Some(24));
        assert_eq!(
            upload.youtube_account_id,
            Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap()
        );
        assert_eq!(upload.clone(), upload);
    }

    #[test]
    fn normalize_after_load_records_status_on_deserialization() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.normalize_after_load();
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
        assert_eq!(
            upload.status_on_deserialization,
            Some(UplStatus::ReadyForUpload)
        );
    }

    #[test]
    fn normalize_after_load_uploading_becomes_stopped_without_clearing() {
        let mut upload = sample_upload(UplStatus::Uploading);
        upload.normalize_after_load();
        assert_eq!(upload.status_on_deserialization, Some(UplStatus::Uploading));
        assert_eq!(upload.status, UplStatus::Stopped);
        // Mirrors the C# direct field assignment: no setter side effects,
        // so status information and tags are preserved.
        assert_eq!(upload.status_information.len(), 1);
        assert_eq!(upload.tags, vec!["tag".to_string()]);
    }
}
