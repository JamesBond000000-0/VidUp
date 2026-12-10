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
use crate::domain::quarter_hour::rounded_to_next_quarter_hour;
use crate::domain::status_information::StatusInformation;
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use std::path::Path;
use thiserror::Error;
use uuid::Uuid;

/// YouTube title limit in UTF-16 code units (C# `YoutubeLimits.TitleLimit`).
pub const TITLE_LIMIT: usize = 100;
/// YouTube description limit (C# `YoutubeLimits.DescriptionLimit`).
pub const DESCRIPTION_LIMIT: usize = 5000;
/// YouTube tags limit, measured by [`tags_character_count`]
/// (C# `YoutubeLimits.TagsLimit`).
pub const TAGS_LIMIT: usize = 500;
/// YouTube file-size limit: 125 GiB (C# `YoutubeLimits.FileSizeLimit`).
pub const FILE_SIZE_LIMIT: u64 = 125 * 1024 * 1024 * 1024;

/// Why an upload fails [`Upload::verify_for_upload`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VerifyError {
    #[error("title exceeds {limit} characters ({actual} characters)")]
    TitleTooLong { actual: usize, limit: usize },
    #[error("description exceeds {limit} characters ({actual} characters)")]
    DescriptionTooLong { actual: usize, limit: usize },
    #[error("tags exceed {limit} characters ({actual} characters)")]
    TagsTooLong { actual: usize, limit: usize },
    #[error("file exceeds {limit} bytes ({actual} bytes)")]
    FileTooLarge { actual: u64, limit: u64 },
}

/// Domain-rule violations from upload/template behaviors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("upload does not verify for upload: {0}")]
    UploadNotVerifiable(VerifyError),
    #[error("Template's YouTube account must be the same as the upload's account.")]
    AccountMismatch,
}

/// C# `string.Length`: the number of UTF-16 code units.
fn utf16_len(value: &str) -> usize {
    value.encode_utf16().count()
}

/// C# `string.IsNullOrWhiteSpace`.
fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// C# `Path.GetFileNameWithoutExtension(filePath)` (`Upload.cs:513-516`).
pub(crate) fn default_title_for_path(file_path: &str) -> String {
    Path::new(file_path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_path.to_string())
}

/// [`rounded_to_next_quarter_hour`] on a naive wall-clock value (via UTC,
/// as in `Schedule::new`), matching the C# helper's naive tick semantics.
pub(crate) fn round_to_quarter_hour_naive(value: NaiveDateTime) -> NaiveDateTime {
    let utc = chrono::TimeZone::from_utc_datetime(&chrono::Utc, &value);
    rounded_to_next_quarter_hour(utc).naive_utc()
}

/// Naive `TruncateToMinute` (C# `QuarterHourCalculator.TruncateToMinute`,
/// BUG-25): seconds and sub-seconds dropped.
pub(crate) fn truncate_to_minute_naive(value: NaiveDateTime) -> NaiveDateTime {
    value
        - Duration::seconds(i64::from(value.second()))
        - Duration::nanoseconds(i64::from(value.nanosecond()))
}

/// `TagsCharacterCount` (`Upload.cs:208-231`): per tag, its UTF-16 length
/// plus 2 when the tag contains a space (quotation marks); plus one comma
/// per separator when there is more than one tag.
pub fn tags_character_count(tags: &[String]) -> usize {
    let mut length = 0;
    for tag in tags {
        length += utf16_len(tag);
        if tag.contains(' ') {
            length += 2;
        }
    }
    if tags.len() > 1 {
        length += tags.len() - 1;
    }
    length
}

/// One upload and its persisted state.
#[derive(Clone, PartialEq, Eq)]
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

impl std::fmt::Debug for Upload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upload")
            .field("guid", &self.guid)
            .field("created", &self.created)
            .field("last_modified", &self.last_modified)
            .field("upload_start", &self.upload_start)
            .field("upload_end", &self.upload_end)
            .field("file_path", &self.file_path)
            .field("thumbnail_file_path", &self.thumbnail_file_path)
            .field("playlist_id", &self.playlist_id)
            .field("template_id", &self.template_id)
            .field("status", &self.status)
            .field("status_on_deserialization", &self.status_on_deserialization)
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
            .field("category_id", &self.category_id)
            .field("youtube_account_id", &self.youtube_account_id)
            .finish()
    }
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
        if self.status_on_deserialization.is_some() {
            return;
        }
        self.status_on_deserialization = Some(self.status);
        if self.status == UplStatus::Uploading {
            self.status = UplStatus::Stopped;
        }
    }

    /// C# `TagsCharacterCount` (`Upload.cs:208-231`); see the free
    /// [`tags_character_count`] function for the exact rule.
    pub fn tags_character_count(&self) -> usize {
        crate::domain::upload::tags_character_count(&self.tags)
    }

    /// YouTube-limit check (`Upload.cs:941-956`), in C# check order:
    /// title, description, tags, file size. Lengths are UTF-16 code-unit
    /// counts (C# `string.Length`).
    ///
    /// Deviation from the C# `VerifyForUpload()`: the file length is an
    /// injected parameter (`file_length`) instead of being read from the
    /// filesystem through the lazy `FileLength` getter (BUG-26), keeping
    /// this check pure. Callers that know the length (the store/service
    /// layer) pass it here.
    pub fn verify_for_upload(&self, file_length: u64) -> Result<(), VerifyError> {
        self.verify_core(file_length)
    }

    fn verify_core(&self, file_length: u64) -> Result<(), VerifyError> {
        let title_len = utf16_len(&self.title);
        if title_len > TITLE_LIMIT {
            return Err(VerifyError::TitleTooLong {
                actual: title_len,
                limit: TITLE_LIMIT,
            });
        }
        if let Some(description) = &self.description {
            let description_len = utf16_len(description);
            if description_len > DESCRIPTION_LIMIT {
                return Err(VerifyError::DescriptionTooLong {
                    actual: description_len,
                    limit: DESCRIPTION_LIMIT,
                });
            }
        }
        let tags_len = self.tags_character_count();
        if tags_len > TAGS_LIMIT {
            return Err(VerifyError::TagsTooLong {
                actual: tags_len,
                limit: TAGS_LIMIT,
            });
        }
        if file_length > FILE_SIZE_LIMIT {
            return Err(VerifyError::FileTooLarge {
                actual: file_length,
                limit: FILE_SIZE_LIMIT,
            });
        }
        Ok(())
    }

    /// C# `verifyAndSetUploadStatus` (`Upload.cs:958-964`): force the
    /// status field to `Paused` (bypassing the [`Upload::set_status`]
    /// gate and its side effects) when verification fails.
    ///
    /// `file_length` is the injected file length (0 for a missing file,
    /// matching the C# `FileLength` getter; see
    /// [`Upload::verify_and_set_upload_status_with_length`]).
    pub(crate) fn verify_and_set_upload_status(&mut self, file_length: u64) {
        if self.verify_core(file_length).is_err() {
            self.status = UplStatus::Paused;
        }
    }

    /// [`Upload::verify_and_set_upload_status`] with an explicit file
    /// length, applying the full check including the file-size limit.
    pub fn verify_and_set_upload_status_with_length(&mut self, file_length: u64) {
        self.verify_and_set_upload_status(file_length);
    }

    /// Delegating wrapper kept for the brief's no-length signature:
    /// passes file length 0, i.e. "missing file" semantics (the C#
    /// `FileLength` getter returns 0 when the file does not exist,
    /// `Upload.cs:335-350`), so the file-size gate cannot fire here.
    /// Callers that know the length must use
    /// [`Upload::set_status_with_length`] — the canonical path, matching
    /// C# where the setter verifies against the real `FileLength`
    /// (`Upload.cs:136,941-950`).
    pub fn set_status(
        &mut self,
        new_status: UplStatus,
        now: NaiveDateTime,
    ) -> Result<(), DomainError> {
        self.set_status_with_length(new_status, now, 0)
    }

    /// C# `UploadStatus` setter (`Upload.cs:131-177`) with the injected
    /// file length: when verification (including the file-size limit)
    /// fails, only `Paused` may be set — any other target returns
    /// [`DomainError::UploadNotVerifiable`] without mutating the upload.
    ///
    /// Side effects on success: `ReadyForUpload` clears the resumable
    /// session, bytes sent, upload start/end, and status information;
    /// `Uploading` sets the start time only if unset and clears status
    /// information; `Finished` sets the end time; `Stopped` clears
    /// status information; `Paused`/`Failed` have no side effects.
    /// `last_modified` becomes `now` (the injected `DateTime.Now`).
    pub fn set_status_with_length(
        &mut self,
        new_status: UplStatus,
        now: NaiveDateTime,
        file_length: u64,
    ) -> Result<(), DomainError> {
        if new_status != UplStatus::Paused {
            self.verify_core(file_length)
                .map_err(DomainError::UploadNotVerifiable)?;
        }
        self.status = new_status;
        match new_status {
            UplStatus::ReadyForUpload => {
                self.resumable_session_uri = None;
                self.bytes_sent = 0;
                self.upload_start = None;
                self.upload_end = None;
                self.status_information.clear();
            }
            UplStatus::Uploading => {
                // Set only on initial upload start, not on continued upload.
                if self.upload_start.is_none() {
                    self.upload_start = Some(now);
                }
                self.status_information.clear();
            }
            UplStatus::Finished => {
                self.upload_end = Some(now);
            }
            UplStatus::Stopped => {
                self.status_information.clear();
            }
            UplStatus::Paused | UplStatus::Failed => {}
        }
        self.last_modified = now;
        Ok(())
    }

    /// C# `Title` setter (`Upload.cs:282-300`): a null/blank value falls
    /// back to the file-name stem; afterwards an invalid upload is forced
    /// to `Paused` (see [`Upload::verify_and_set_upload_status`]).
    ///
    /// Delegating wrapper with file length 0 ("missing file" semantics,
    /// as in [`Upload::set_status`]); use
    /// [`Upload::set_title_with_length`] where the length is known.
    pub fn set_title(&mut self, title: &str, now: NaiveDateTime) {
        self.set_title_with_length(title, now, 0);
    }

    /// [`Upload::set_title`] with the injected file length applied to
    /// the post-edit verification (canonical path).
    pub fn set_title_with_length(&mut self, title: &str, now: NaiveDateTime, file_length: u64) {
        self.title = if is_blank(title) {
            default_title_for_path(&self.file_path)
        } else {
            title.to_string()
        };
        self.last_modified = now;
        self.verify_and_set_upload_status(file_length);
    }

    /// C# `Description` setter (`Upload.cs:302-314`). Delegating wrapper
    /// with file length 0; see [`Upload::set_description_with_length`].
    pub fn set_description(&mut self, description: Option<String>, now: NaiveDateTime) {
        self.set_description_with_length(description, now, 0);
    }

    /// [`Upload::set_description`] with the injected file length applied
    /// to the post-edit verification (canonical path).
    pub fn set_description_with_length(
        &mut self,
        description: Option<String>,
        now: NaiveDateTime,
        file_length: u64,
    ) {
        self.description = description;
        self.last_modified = now;
        self.verify_and_set_upload_status(file_length);
    }

    /// C# `SetTags` (`Upload.cs:541-547`). Delegating wrapper with file
    /// length 0; see [`Upload::set_tags_with_length`].
    pub fn set_tags(&mut self, tags: Vec<String>, now: NaiveDateTime) {
        self.set_tags_with_length(tags, now, 0);
    }

    /// [`Upload::set_tags`] with the injected file length applied to the
    /// post-edit verification (canonical path).
    pub fn set_tags_with_length(
        &mut self,
        tags: Vec<String>,
        now: NaiveDateTime,
        file_length: u64,
    ) {
        self.tags = tags;
        self.last_modified = now;
        self.verify_and_set_upload_status(file_length);
    }

    /// C# `PublishAt` setter (`Upload.cs:184-201`): `Some` forces
    /// visibility `Private` and rounds to the next quarter hour; `None`
    /// clears only (visibility untouched).
    ///
    /// The brief's signature carries no `now`, so `last_modified` is left
    /// to the caller (the C# setter stamps `DateTime.Now`).
    pub fn set_publish_at(&mut self, at: Option<NaiveDateTime>) {
        match at {
            Some(value) => {
                self.visibility = Visibility::Private;
                self.publish_at = Some(round_to_quarter_hour_naive(value));
            }
            None => {
                self.publish_at = None;
            }
        }
    }

    /// C# `Visibility` setter (`Upload.cs:316-333`): any non-`Private`
    /// value clears `publish_at`. Like [`Upload::set_publish_at`], this
    /// carries no `now`; `last_modified` is the caller's responsibility.
    pub fn set_visibility(&mut self, visibility: Visibility) {
        if visibility != Visibility::Private {
            self.publish_at = None;
        }
        self.visibility = visibility;
    }

    /// C# `SetPublishAtTime` (`Upload.cs:817-830`): sets the time part of
    /// `publish_at` (seconds forced to zero), keeping the date. Without a
    /// publish date this is a no-op (BUG-27) instead of throwing.
    pub fn set_publish_at_time(&mut self, quarter_hour: NaiveTime) {
        let Some(current) = self.publish_at else {
            return;
        };
        let time = NaiveTime::from_hms_opt(quarter_hour.hour(), quarter_hour.minute(), 0)
            .expect("hour/minute from a NaiveTime are in range");
        self.publish_at = Some(current.date().and_time(time));
    }

    /// C# `SetPublishAtDate` (`Upload.cs:832-839`): sets the date part of
    /// `publish_at`, keeping the existing time (hour/minute) or midnight
    /// when no publish date was set. Note this sets `publish_at` even
    /// when it was `None`, without touching visibility (C# field write).
    pub fn set_publish_at_date(&mut self, publish_date: NaiveDate) {
        let time = self
            .publish_at
            .map(|current| {
                NaiveTime::from_hms_opt(current.hour(), current.minute(), 0)
                    .expect("hour/minute from a NaiveDateTime are in range")
            })
            .unwrap_or_else(|| NaiveTime::from_hms_opt(0, 0, 0).expect("midnight is a valid time"));
        self.publish_at = Some(publish_date.and_time(time));
    }

    /// C# `ResetPublishAt` (`Upload.cs:923-929`): publish-at = now
    /// truncated to the minute, plus 24 hours, rounded to the next
    /// quarter hour; visibility forced `Private`. Like the C# original,
    /// `last_modified` is not updated.
    pub fn reset_publish_at(&mut self, now: NaiveDateTime) {
        let base = truncate_to_minute_naive(now) + Duration::hours(24);
        self.publish_at = Some(round_to_quarter_hour_naive(base));
        self.visibility = Visibility::Private;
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

    fn at(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    ) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, minute, second)
            .unwrap()
    }

    fn later() -> chrono::NaiveDateTime {
        at(2023, 1, 2, 3, 4, 5)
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
    fn normalize_after_load_is_idempotent_on_second_call() {
        let mut upload = sample_upload(UplStatus::Uploading);
        upload.normalize_after_load();
        upload.normalize_after_load();
        assert_eq!(upload.status_on_deserialization, Some(UplStatus::Uploading));
        assert_eq!(upload.status, UplStatus::Stopped);
        assert_eq!(upload.status_information.len(), 1);
        assert_eq!(upload.tags, vec!["tag".to_string()]);
    }

    #[test]
    fn debug_redacts_resumable_session_uri() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.resumable_session_uri =
            Some("https://example.invalid/SENTINEL_SESSION_URI".to_string());
        let debug = format!("{upload:?}");
        assert!(!debug.contains("SENTINEL_SESSION_URI"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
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

    // --- Task 6: verify_for_upload / tags_character_count ---
    // Transcribed from Upload.cs:208-231 (tags count) and
    // UploadVerifyTests.cs (small/oversized file, SetPublishAtTime cases),
    // with the file length injected instead of read from disk.

    #[test]
    fn tags_character_count_matches_csharp_rule() {
        // tag.Length each, +2 per tag containing a space (quotation marks),
        // +(count-1) commas when more than one tag. No +2 for commas inside
        // a tag (Upload.cs:216-227).
        assert_eq!(tags_character_count(&[]), 0);
        assert_eq!(tags_character_count(&["abc".to_string()]), 3);
        assert_eq!(
            tags_character_count(&["abc".to_string(), "de".to_string()]),
            6
        );
        assert_eq!(tags_character_count(&["a b".to_string()]), 5);
        assert_eq!(
            tags_character_count(&["a b".to_string(), "c,d".to_string()]),
            9
        );
        let upload = sample_upload(UplStatus::ReadyForUpload);
        assert_eq!(upload.tags_character_count(), 3);
    }

    #[test]
    fn verify_for_upload_small_file_returns_true() {
        // UploadVerifyTests.VerifyForUpload_SmallFile_ReturnsTrue (1024 bytes).
        let upload = sample_upload(UplStatus::ReadyForUpload);
        assert_eq!(upload.verify_for_upload(1024), Ok(()));
    }

    #[test]
    fn verify_for_upload_file_at_limit_returns_true_and_over_limit_returns_false() {
        // UploadVerifyTests.VerifyForUpload_OversizedFile_ReturnsFalse
        // (FileSizeLimit + 1); the exact limit itself passes.
        let upload = sample_upload(UplStatus::ReadyForUpload);
        assert_eq!(upload.verify_for_upload(FILE_SIZE_LIMIT), Ok(()));
        assert_eq!(
            upload.verify_for_upload(FILE_SIZE_LIMIT + 1),
            Err(VerifyError::FileTooLarge {
                actual: FILE_SIZE_LIMIT + 1,
                limit: FILE_SIZE_LIMIT,
            })
        );
    }

    #[test]
    fn verify_for_upload_title_limit_uses_utf16_length() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.title = "a".repeat(100);
        assert_eq!(upload.verify_for_upload(1024), Ok(()));
        upload.title = "a".repeat(101);
        assert_eq!(
            upload.verify_for_upload(1024),
            Err(VerifyError::TitleTooLong {
                actual: 101,
                limit: 100
            })
        );
        // C# string.Length counts UTF-16 code units: a supplementary-plane
        // character is 2 units, so 99 ASCII + 1 emoji is 101 by that count
        // (but only 100 Rust chars).
        upload.title = format!("{}\u{1F600}", "a".repeat(99));
        assert_eq!(upload.title.chars().count(), 100);
        assert!(upload.verify_for_upload(1024).is_err());
    }

    #[test]
    fn verify_for_upload_description_limit() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.description = None;
        assert_eq!(upload.verify_for_upload(1024), Ok(()));
        upload.description = Some("d".repeat(5000));
        assert_eq!(upload.verify_for_upload(1024), Ok(()));
        upload.description = Some("d".repeat(5001));
        assert_eq!(
            upload.verify_for_upload(1024),
            Err(VerifyError::DescriptionTooLong {
                actual: 5001,
                limit: 5000
            })
        );
    }

    #[test]
    fn verify_for_upload_tags_limit_uses_tags_character_count() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.tags = vec!["a".repeat(500)];
        assert_eq!(upload.verify_for_upload(1024), Ok(()));
        upload.tags = vec!["a".repeat(501)];
        assert_eq!(
            upload.verify_for_upload(1024),
            Err(VerifyError::TagsTooLong {
                actual: 501,
                limit: 500
            })
        );
    }

    // --- Task 6: status setter side effects (Upload.cs:131-177) ---

    fn marked_upload() -> Upload {
        let mut upload = sample_upload(UplStatus::Paused);
        upload.upload_start = Some(stamp());
        upload.upload_end = Some(stamp());
        upload
    }

    #[test]
    fn set_status_ready_for_upload_clears_session_bytes_start_end_and_info() {
        let mut upload = marked_upload();
        upload
            .set_status(UplStatus::ReadyForUpload, later())
            .unwrap();
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
        assert_eq!(upload.resumable_session_uri, None);
        assert_eq!(upload.bytes_sent, 0);
        assert_eq!(upload.upload_start, None);
        assert_eq!(upload.upload_end, None);
        assert!(upload.status_information.is_empty());
        assert_eq!(upload.last_modified, later());
    }

    #[test]
    fn set_status_uploading_sets_start_only_if_unset_and_clears_info() {
        let mut upload = marked_upload();
        upload.upload_start = None;
        upload.set_status(UplStatus::Uploading, later()).unwrap();
        assert_eq!(upload.status, UplStatus::Uploading);
        assert_eq!(upload.upload_start, Some(later()));
        assert!(upload.status_information.is_empty());
        // Uploading does not touch end/session/bytes.
        assert_eq!(upload.upload_end, Some(stamp()));
        assert_eq!(upload.bytes_sent, 42);

        // Continued upload: an existing start is preserved.
        let mut upload = marked_upload();
        upload.set_status(UplStatus::Uploading, later()).unwrap();
        assert_eq!(upload.upload_start, Some(stamp()));
    }

    #[test]
    fn set_status_finished_sets_end_and_keeps_info() {
        let mut upload = marked_upload();
        upload.set_status(UplStatus::Finished, later()).unwrap();
        assert_eq!(upload.status, UplStatus::Finished);
        assert_eq!(upload.upload_end, Some(later()));
        assert_eq!(upload.status_information.len(), 1);
        assert_eq!(upload.upload_start, Some(stamp()));
    }

    #[test]
    fn set_status_stopped_clears_info_only() {
        let mut upload = marked_upload();
        upload.set_status(UplStatus::Stopped, later()).unwrap();
        assert_eq!(upload.status, UplStatus::Stopped);
        assert!(upload.status_information.is_empty());
        assert_eq!(upload.upload_start, Some(stamp()));
        assert_eq!(upload.upload_end, Some(stamp()));
        assert_eq!(upload.bytes_sent, 42);
    }

    #[test]
    fn set_status_paused_and_failed_have_no_side_effects() {
        for target in [UplStatus::Paused, UplStatus::Failed] {
            let mut upload = marked_upload();
            upload.set_status(target, later()).unwrap();
            assert_eq!(upload.status, target);
            assert_eq!(upload.status_information.len(), 1);
            assert_eq!(upload.upload_start, Some(stamp()));
            assert_eq!(upload.upload_end, Some(stamp()));
            assert_eq!(upload.bytes_sent, 42);
            assert!(upload.resumable_session_uri.is_some());
            assert_eq!(upload.last_modified, later());
        }
    }

    #[test]
    fn set_status_non_paused_rejected_when_verification_fails() {
        let mut upload = marked_upload();
        upload.title = "a".repeat(101);
        let before = upload.clone();
        for target in [
            UplStatus::ReadyForUpload,
            UplStatus::Uploading,
            UplStatus::Finished,
            UplStatus::Stopped,
            UplStatus::Failed,
        ] {
            assert!(upload.set_status(target, later()).is_err());
            assert_eq!(upload, before);
        }
        // Only Paused may be set while invalid (Upload.cs:136-142).
        upload.set_status(UplStatus::Paused, later()).unwrap();
        assert_eq!(upload.status, UplStatus::Paused);
        assert_eq!(upload.last_modified, later());
    }

    // --- Task 6: publish-at / visibility interaction
    // (Upload.cs:184-201, :316-333, :817-839, :923-929) ---

    #[test]
    fn set_publish_at_some_rounds_to_quarter_hour_and_forces_private() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        assert_eq!(upload.visibility, Visibility::Unlisted);
        upload.set_publish_at(Some(at(2026, 1, 1, 10, 16, 37)));
        assert_eq!(upload.visibility, Visibility::Private);
        assert_eq!(upload.publish_at, Some(at(2026, 1, 1, 10, 30, 0)));
        // Exactly on a quarter hour stays.
        upload.set_publish_at(Some(at(2026, 1, 1, 10, 15, 0)));
        assert_eq!(upload.publish_at, Some(at(2026, 1, 1, 10, 15, 0)));
    }

    #[test]
    fn set_publish_at_none_clears_only() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_publish_at(None);
        assert_eq!(upload.publish_at, None);
        assert_eq!(upload.visibility, Visibility::Unlisted);

        upload.set_publish_at(Some(at(2026, 1, 1, 10, 0, 0)));
        upload.set_publish_at(None);
        assert_eq!(upload.publish_at, None);
        // Visibility forced to Private by the Some call is left alone.
        assert_eq!(upload.visibility, Visibility::Private);
    }

    #[test]
    fn set_visibility_non_private_clears_publish_at() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.publish_at = Some(at(2026, 1, 1, 10, 0, 0));
        upload.set_visibility(Visibility::Private);
        assert_eq!(upload.publish_at, Some(at(2026, 1, 1, 10, 0, 0)));
        upload.set_visibility(Visibility::Public);
        assert_eq!(upload.visibility, Visibility::Public);
        assert_eq!(upload.publish_at, None);

        upload.publish_at = Some(at(2026, 1, 1, 10, 0, 0));
        upload.set_visibility(Visibility::Unlisted);
        assert_eq!(upload.visibility, Visibility::Unlisted);
        assert_eq!(upload.publish_at, None);
    }

    #[test]
    fn set_publish_at_time_without_publish_at_does_not_throw_and_stays_null() {
        // UploadVerifyTests.SetPublishAtTime_WithoutPublishAt_... (BUG-27).
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        assert_eq!(upload.publish_at, None);
        upload.set_publish_at_time(chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap());
        assert_eq!(upload.publish_at, None);
    }

    #[test]
    fn set_publish_at_time_with_publish_at_sets_time_keeps_date() {
        // UploadVerifyTests.SetPublishAtTime_WithPublishAt_SetsTimeKeepsDate;
        // seconds in the supplied time are dropped (C# constructs the
        // DateTime with second = 0).
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.publish_at = Some(at(2026, 3, 4, 0, 0, 0));
        upload.set_publish_at_time(chrono::NaiveTime::from_hms_opt(10, 30, 45).unwrap());
        assert_eq!(upload.publish_at, Some(at(2026, 3, 4, 10, 30, 0)));
    }

    #[test]
    fn set_publish_at_date_keeps_minute_time_or_uses_midnight() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_publish_at_date(NaiveDate::from_ymd_opt(2026, 5, 6).unwrap());
        assert_eq!(upload.publish_at, Some(at(2026, 5, 6, 0, 0, 0)));

        upload.publish_at = Some(at(2026, 1, 1, 10, 30, 45));
        upload.set_publish_at_date(NaiveDate::from_ymd_opt(2026, 5, 6).unwrap());
        assert_eq!(upload.publish_at, Some(at(2026, 5, 6, 10, 30, 0)));
    }

    #[test]
    fn reset_publish_at_sets_rounded_24h_future_and_private() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.reset_publish_at(at(2023, 1, 2, 3, 4, 5));
        assert_eq!(upload.visibility, Visibility::Private);
        assert_eq!(upload.publish_at, Some(at(2023, 1, 3, 3, 15, 0)));
    }

    // --- Task 6: title/description/tags setters pause on invalid
    // (Upload.cs:282-314, :541-547, verifyAndSetUploadStatus :958-964) ---

    #[test]
    fn title_description_and_tags_setters_pause_upload_when_invalid() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_title(&"a".repeat(101), later());
        assert_eq!(upload.title.len(), 101);
        assert_eq!(upload.status, UplStatus::Paused);
        assert_eq!(upload.last_modified, later());

        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_description(Some("d".repeat(5001)), later());
        assert_eq!(upload.status, UplStatus::Paused);

        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_tags(vec!["a".repeat(501)], later());
        assert_eq!(upload.status, UplStatus::Paused);
    }

    #[test]
    fn title_setter_blank_uses_default_title_and_valid_setters_keep_status() {
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_title("   ", later());
        assert_eq!(upload.title, "first");
        assert_eq!(upload.status, UplStatus::ReadyForUpload);

        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_title("New Title", later());
        upload.set_description(Some("New Description".to_string()), later());
        upload.set_tags(vec!["new".to_string()], later());
        assert_eq!(upload.title, "New Title");
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
    }

    // --- Fix round 1, finding 1: file-size gate on the canonical
    // length-aware paths (C# Upload.cs:136,941-950; BUG-26) ---

    #[test]
    fn set_status_with_length_oversized_file_blocks_non_paused() {
        let mut upload = marked_upload();
        let before = upload.clone();
        for target in [
            UplStatus::ReadyForUpload,
            UplStatus::Uploading,
            UplStatus::Finished,
            UplStatus::Stopped,
            UplStatus::Failed,
        ] {
            assert_eq!(
                upload.set_status_with_length(target, later(), FILE_SIZE_LIMIT + 1),
                Err(DomainError::UploadNotVerifiable(
                    VerifyError::FileTooLarge {
                        actual: FILE_SIZE_LIMIT + 1,
                        limit: FILE_SIZE_LIMIT,
                    }
                ))
            );
            assert_eq!(upload, before);
        }
        // Paused remains settable, and exactly-at-limit passes the gate.
        upload
            .set_status_with_length(UplStatus::Paused, later(), FILE_SIZE_LIMIT + 1)
            .unwrap();
        assert_eq!(upload.status, UplStatus::Paused);

        let mut upload = marked_upload();
        upload
            .set_status_with_length(UplStatus::ReadyForUpload, later(), FILE_SIZE_LIMIT)
            .unwrap();
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
    }

    #[test]
    fn length_aware_setters_pause_on_oversized_file() {
        // The edited value itself is valid; only the injected length
        // fails verification, mirroring C# verifyAndSetUploadStatus
        // reading the real FileLength.
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_title_with_length("Fine Title", later(), FILE_SIZE_LIMIT + 1);
        assert_eq!(upload.title, "Fine Title");
        assert_eq!(upload.status, UplStatus::Paused);

        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_description_with_length(Some("Fine".to_string()), later(), FILE_SIZE_LIMIT + 1);
        assert_eq!(upload.status, UplStatus::Paused);

        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_tags_with_length(vec!["fine".to_string()], later(), FILE_SIZE_LIMIT + 1);
        assert_eq!(upload.status, UplStatus::Paused);

        // At the limit the same edits keep the upload ready.
        let mut upload = sample_upload(UplStatus::ReadyForUpload);
        upload.set_title_with_length("Fine Title", later(), FILE_SIZE_LIMIT);
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
    }
}
