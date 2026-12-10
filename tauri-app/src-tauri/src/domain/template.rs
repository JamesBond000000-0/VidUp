//! Upload template, mirroring .NET `Drexel.VidUp.Business.Template`
//! (`VidUp.Business/Template.cs:16-69`): exactly the `[JsonProperty]`
//! fields, in declaration order. Object references become domain-typed
//! ids: `uploads` -> `upload_ids`, `playlist` -> `playlist_id`,
//! `category` -> `category_id`, `youtubeAccount` -> `youtube_account_id`,
//! and `CultureInfo` languages become plain strings. JSON
//! (de)serialization lives in the raw DTO layer (Task 7); the domain
//! type derives no serde.

use crate::domain::automation_settings::AutomationSettings;
use crate::domain::enums::{ScheduleFrequency, TemplateMode, Visibility};
use crate::domain::schedule::{Schedule, ScheduleError, dotnet_min_naive};
use crate::domain::upload::{
    DomainError, Upload, default_title_for_path, truncate_to_minute_naive,
};
use chrono::NaiveDateTime;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// C# `string.IsNullOrWhiteSpace`.
fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// Matches of the C# regex `#([^#]+)#` over `source`
/// (`Upload.cs:609,638,664`), in order: a `#`, one or more non-`#`
/// characters, then a `#`; non-overlapping, leftmost. Hand-scanned to
/// avoid a regex dependency; an empty `##` is not a match and scanning
/// resumes after the first `#`, mirroring regex engine behavior.
fn placeholder_matches(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut matches = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '#' {
            index += 1;
            continue;
        }
        // The closing `#` is the next `#`: content cannot contain `#`.
        let mut closing = index + 1;
        while closing < chars.len() && chars[closing] != '#' {
            closing += 1;
        }
        if closing >= chars.len() {
            break;
        }
        if closing == index + 1 {
            // Empty content: not a match; advance by one like the regex
            // engine trying the next start position.
            index += 1;
            continue;
        }
        matches.push(chars[index + 1..closing].iter().collect());
        index = closing + 1;
    }
    matches
}

/// Sequential `#<n>#` substitution exactly as in
/// `copyTitleFromTemplateInternal` et al. (`Upload.cs:611-619`): for each
/// match index in order, replace every `#<n>#` in the target. Earlier
/// replacements may introduce a later `#<n>#` that is then substituted
/// too — that is the original behavior.
fn substitute_placeholders(target: &str, matches: &[String]) -> String {
    let mut result = target.to_string();
    for (index, text) in matches.iter().enumerate() {
        result = result.replace(&format!("#{index}#"), text);
    }
    result
}

/// The placeholder source string of `getPlaceholderContents`
/// (`Upload.cs:891-921`), with the sibling `.txt` body injected by the
/// caller as `placeholder_content` (empty when the caller found no `.txt`
/// file, which is unobservable: an empty body contributes no matches).
fn placeholder_source(file_path: &str, placeholder_content: &str) -> String {
    let mut source = Path::new(file_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_path.to_string());
    if !placeholder_content.is_empty() {
        source.push(' ');
        source.push_str(placeholder_content);
    }
    source
}

/// Same-full-path comparison on lowercased absolute paths, mirroring
/// `Path.GetFullPath(current).ToLower() != Path.GetFullPath(file).ToLower()`
/// (`Upload.cs:868`).
fn same_full_path_lower(left: &Path, right: &Path) -> bool {
    fn absolute_lower(path: &Path) -> String {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        absolute.to_string_lossy().to_lowercase()
    }
    absolute_lower(left) == absolute_lower(right)
}

/// One thumbnail scan pass (`Upload.cs:841-878`): first candidate (in the
/// caller's listing order) whose file-name stem matches the upload's stem
/// case-insensitively and whose extension is `.png`/`.jpg`/`.jpeg`
/// case-insensitively. With `exclude_self`, the upload file itself is
/// skipped (the sibling-directory scan only).
fn scan_thumbnail_candidates(
    file_path: &Path,
    candidates: &[PathBuf],
    exclude_self: bool,
) -> Option<String> {
    let stem = file_path.file_stem()?.to_string_lossy().to_lowercase();
    for candidate in candidates {
        let Some(candidate_stem) = candidate.file_stem() else {
            continue;
        };
        if candidate_stem.to_string_lossy().to_lowercase() != stem {
            continue;
        }
        let extension = candidate
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !matches!(extension.as_str(), "png" | "jpg" | "jpeg") {
            continue;
        }
        if exclude_self && same_full_path_lower(candidate, file_path) {
            continue;
        }
        return Some(candidate.to_string_lossy().into_owned());
    }
    None
}

/// Walks `advance` from `DateTime.MinValue` until a slot that is not in
/// `existing_publish_ats` (minute-normalized comparison, BUG-25) —
/// the collision loop of `autoSetPublishAtDateTimeInternal`
/// (`Upload.cs:792-807`), with the advance step injected. A step that
/// does not move strictly forward is an `InvalidSchedule` error rather
/// than silently returning the colliding slot (the C# loop would spin;
/// with the ported `Schedule` this is unreachable for non-SpecificDate
/// frequencies, whose next-slot calculation always advances).
fn find_free_publish_slot<F>(
    existing_publish_ats: &[NaiveDateTime],
    mut advance: F,
) -> Result<NaiveDateTime, ScheduleError>
where
    F: FnMut(NaiveDateTime) -> Result<NaiveDateTime, ScheduleError>,
{
    let mut next = advance(dotnet_min_naive())?;
    while existing_publish_ats
        .iter()
        .any(|existing| truncate_to_minute_naive(*existing) == truncate_to_minute_naive(next))
    {
        let advanced = advance(next)?;
        if advanced <= next {
            return Err(ScheduleError::InvalidSchedule(format!(
                "Schedule slot did not advance past {next} while searching for a free publish-at slot."
            )));
        }
        next = advanced;
    }
    Ok(next)
}

/// A reusable upload template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub guid: Uuid,
    pub created: NaiveDateTime,
    pub last_modified: NaiveDateTime,
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub visibility: Visibility,
    pub upload_ids: Vec<Uuid>,
    pub image_file_path: Option<String>,
    pub template_mode: TemplateMode,
    pub root_folder_path: Option<String>,
    pub part_of_file_name: Option<String>,
    pub thumbnail_folder_path: Option<String>,
    pub thumbnail_fallback_file_path: Option<String>,
    pub is_default: bool,
    pub placeholder_folder_path: Option<String>,
    pub playlist_id: Option<String>,
    pub use_publish_at_schedule: bool,
    pub publish_at_schedule: Option<Schedule>,
    pub set_playlist_after_publication: bool,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category_id: Option<i32>,
    pub youtube_account_id: Uuid,
    pub enable_automation: bool,
    pub automation_settings: Option<AutomationSettings>,
}

impl Template {
    /// Post-load normalization, mirroring C# `[OnDeserialized]`
    /// (`Template.cs:383-398`, BUG-23): explicit `null` `uploads`/`tags`
    /// are restored to empty lists. In the domain type both are `Vec`,
    /// which cannot be `null`, so the null-to-empty mapping happens in
    /// the raw DTO layer (Task 7) before construction — this helper is
    /// therefore a deliberate no-op kept for symmetry with
    /// [`Upload::normalize_after_load`](crate::domain::upload::Upload::normalize_after_load)
    /// and for future post-load invariants.
    pub fn normalize_after_load(&mut self) {}

    /// Copies this template's values onto `upload`, mirroring the
    /// `Upload.Template` setter + `copyTemplateValuesInternal`
    /// (`Upload.cs:91-129`, `:567-579`, `:586-762`):
    ///
    /// - the template's YouTube account must equal the upload's, else
    ///   [`DomainError::AccountMismatch`] (upload untouched);
    /// - title: template title with `#n#` substitution, else the
    ///   file-name stem; description: template description with
    ///   substitution only when non-blank (upload value kept otherwise);
    ///   tags: template tags with per-tag substitution only when
    ///   non-empty (upload value kept otherwise);
    /// - visibility assigned directly (not through the visibility
    ///   setter, so `publish_at` is *not* cleared here — the C# copy
    ///   helper writes the field);
    /// - playlist: copied, or `None` when
    ///   `set_playlist_after_publication` is set;
    /// - video/description languages and category copied unconditionally;
    /// - the upload's `template_id` and account are set to this
    ///   template's, and `last_modified` becomes `now`.
    ///
    /// `placeholder_content` is the sibling `.txt` placeholder body
    /// (empty when there is none), injected by the caller so this stays
    /// pure; the substitution source is the upload's file name plus that
    /// body (`Upload.cs:891-921`).
    ///
    /// Deliberately not included (separate methods, per the brief):
    /// thumbnail auto-detection ([`Template::find_thumbnail`]) and
    /// publish-at slot search ([`Template::compute_publish_at`]). Also
    /// deliberately not done, matching the C# copy helpers' direct field
    /// writes: no verify-and-pause pass, so copying an over-limit title
    /// does not change the upload's status. Registering the upload in
    /// this template's `upload_ids` needs `&mut self` and is the
    /// caller's job (see `lists::add_files`).
    pub fn apply_to_upload(
        &self,
        upload: &mut Upload,
        now: NaiveDateTime,
        placeholder_content: &str,
    ) -> Result<(), DomainError> {
        if self.youtube_account_id != upload.youtube_account_id {
            return Err(DomainError::AccountMismatch);
        }
        let matches =
            placeholder_matches(&placeholder_source(&upload.file_path, placeholder_content));

        match &self.title {
            Some(title) if !is_blank(title) => {
                upload.title = substitute_placeholders(title, &matches);
            }
            _ => {
                upload.title = default_title_for_path(&upload.file_path);
            }
        }
        if let Some(description) = self.description.as_deref().filter(|d| !is_blank(d)) {
            upload.description = Some(substitute_placeholders(description, &matches));
        }
        if !self.tags.is_empty() {
            upload.tags = self
                .tags
                .iter()
                .map(|tag| substitute_placeholders(tag, &matches))
                .collect();
        }
        upload.visibility = self.visibility;
        upload.playlist_id = if self.set_playlist_after_publication {
            None
        } else {
            self.playlist_id.clone()
        };
        upload.video_language = self.video_language.clone();
        upload.description_language = self.description_language.clone();
        upload.category_id = self.category_id;
        upload.youtube_account_id = self.youtube_account_id;
        upload.template_id = Some(self.guid);
        upload.last_modified = now;
        Ok(())
    }

    /// Thumbnail auto-detection over caller-supplied candidates
    /// (`Upload.cs:841-889`): first match in `thumbnail_folder_candidates`
    /// (only consulted when a thumbnail folder path is configured — the
    /// caller passes an empty list when the folder does not exist, which
    /// is how the C# `Directory.Exists` gate is injected), then first
    /// match in `upload_dir_candidates` excluding the upload file
    /// itself, then the configured fallback path returned as-is (the C#
    /// code assigns it without an existence check). `None` when nothing
    /// matches and no fallback is configured.
    pub fn find_thumbnail_in_candidates(
        &self,
        file_path: &Path,
        thumbnail_folder_candidates: &[PathBuf],
        upload_dir_candidates: &[PathBuf],
    ) -> Option<String> {
        if let Some(found) = self
            .thumbnail_folder_path
            .as_deref()
            .filter(|folder| !is_blank(folder))
            .and_then(|_| scan_thumbnail_candidates(file_path, thumbnail_folder_candidates, false))
        {
            return Some(found);
        }
        if let Some(found) = scan_thumbnail_candidates(file_path, upload_dir_candidates, true) {
            return Some(found);
        }
        if let Some(fallback) = self
            .thumbnail_fallback_file_path
            .as_deref()
            .filter(|fallback| !is_blank(fallback))
        {
            return Some(fallback.to_string());
        }
        None
    }

    /// Thumbnail auto-detection with an existence predicate only: builds
    /// `<stem>.png/.jpg/.jpeg` candidates in the thumbnail folder and in
    /// the upload's directory, keeps those for which `exists` holds, and
    /// applies the same priority as
    /// [`Template::find_thumbnail_in_candidates`].
    ///
    /// Deviation from a directory listing scan (inherent to the
    /// exists-only injection): constructed candidate names use the
    /// upload's stem spelling and impose extension priority
    /// png > jpg > jpeg, where the C# scan takes the directory listing's
    /// first case-insensitive stem match. On Windows the existence check
    /// is case-insensitive, so stem/extension case variants still hit;
    /// use the candidates variant where exact listing semantics matter.
    pub fn find_thumbnail(
        &self,
        file_path: &Path,
        exists: impl Fn(&Path) -> bool,
    ) -> Option<String> {
        let stem = file_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let build = |dir: &Path| -> Vec<PathBuf> {
            [".png", ".jpg", ".jpeg"]
                .iter()
                .map(|ext| dir.join(format!("{stem}{ext}")))
                .filter(|candidate| exists(candidate))
                .collect()
        };
        let thumbnail_folder_candidates = match &self.thumbnail_folder_path {
            Some(folder) if !is_blank(folder) => build(Path::new(folder)),
            _ => Vec::new(),
        };
        let upload_dir_candidates = match file_path.parent() {
            Some(dir) => build(dir),
            None => Vec::new(),
        };
        self.find_thumbnail_in_candidates(
            file_path,
            &thumbnail_folder_candidates,
            &upload_dir_candidates,
        )
    }

    /// C# `autoSetThumbnail` applied to an upload (`Upload.cs:841-889`):
    /// assigns the found thumbnail (see [`Template::find_thumbnail`]),
    /// leaves `thumbnail_file_path` untouched when nothing is found and
    /// no fallback is configured, and always stamps `last_modified`.
    pub fn auto_set_thumbnail(
        &self,
        upload: &mut Upload,
        now: NaiveDateTime,
        exists: impl Fn(&Path) -> bool,
    ) {
        let file_path = PathBuf::from(&upload.file_path);
        if let Some(found) = self.find_thumbnail(&file_path, exists) {
            upload.thumbnail_file_path = Some(found);
        }
        upload.last_modified = now;
    }

    /// Next free publish-at slot (`Upload.cs:769-815`): `None` when no
    /// publish-at schedule is configured. `SpecificDate` returns its
    /// computed date directly (the C# code runs no collision loop for
    /// it); other frequencies walk consecutive schedule slots
    /// (minute-normalized comparison, BUG-25) until one is not in
    /// `existing_publish_ats`.
    ///
    /// The caller injects the publish-ats to avoid: those of the
    /// template's *other* uploads that pass the C# relevance filter
    /// (`Upload.cs:797-803` — not self; when `ignore_uploads_before` is
    /// set, uploads whose start is null or after it). That filter needs
    /// each upload's start time, so it stays caller-side; passing all
    /// other publish-ats unfiltered is a safe over-approximation.
    ///
    /// If the schedule's slot calculation ever fails to advance past a
    /// colliding slot, this returns `Err(InvalidSchedule)` instead of
    /// handing back the colliding slot (see `find_free_publish_slot`).
    pub fn compute_publish_at(
        &self,
        existing_publish_ats: &[NaiveDateTime],
        now: NaiveDateTime,
    ) -> Result<Option<NaiveDateTime>, ScheduleError> {
        if !self.use_publish_at_schedule {
            return Ok(None);
        }
        let Some(schedule) = &self.publish_at_schedule else {
            return Ok(None);
        };
        let min = dotnet_min_naive();
        if schedule.schedule_frequency == ScheduleFrequency::SpecificDate {
            return Ok(Some(schedule.get_next_date_time(min, false, now)?));
        }
        let slot = find_free_publish_slot(existing_publish_ats, |after| {
            schedule.get_next_date_time(after, false, now)
        })?;
        Ok(Some(slot))
    }

    /// Applies [`Template::compute_publish_at`] to an upload the way
    /// `autoSetPublishAtDateTimeInternal` does (`Upload.cs:769-815`):
    /// with a schedule, visibility is forced `Private` and the slot is
    /// assigned directly (no quarter-hour rounding — schedule times are
    /// already minute-granular); without one, `publish_at` is cleared
    /// and visibility is left alone. `last_modified` becomes `now`.
    pub fn apply_publish_at(
        &self,
        upload: &mut Upload,
        existing_publish_ats: &[NaiveDateTime],
        now: NaiveDateTime,
    ) -> Result<(), ScheduleError> {
        match self.compute_publish_at(existing_publish_ats, now)? {
            Some(slot) => {
                upload.visibility = Visibility::Private;
                upload.publish_at = Some(slot);
            }
            None => {
                upload.publish_at = None;
            }
        }
        upload.last_modified = now;
        Ok(())
    }

    /// Advances the schedule's `uploaded_until` over consecutive finished
    /// slots (`Template.cs:533-563`), with `now` standing in for the C#
    /// `DateTime.Now` reads inside `GetNextDateTime`.
    ///
    /// Guards (all `Ok(())` no-ops): schedule unused, schedule missing,
    /// `SpecificDate` frequency, or empty input.
    ///
    /// Caller pre-filtering — the input must be the publish-ats of this
    /// template's uploads passing the C# predicate
    /// (`Template.cs:539-541`), transcribed exactly:
    /// `(upload.UploadStart == null || upload.UploadStart > schedule.IgnoreUploadsBefore) && upload.UploadStatus == Finished`.
    /// C# lifted-comparison semantics matter here: `DateTime? > DateTime?`
    /// evaluates to `false` when either operand is null. So when
    /// `IgnoreUploadsBefore` is `null`, the second disjunct is always
    /// `false` and **only uploads with `UploadStart == null` pass** (plus
    /// the `Finished` requirement and, at `Template.cs:543`, a non-null
    /// `PublishAt` after `uploadedUntil` — lifted `>` again excludes
    /// null publish-ats). This differs from the similarly named filter
    /// in `autoSetPublishAtDateTimeInternal` (`Upload.cs:797-799`), which
    /// is a ternary: when `IgnoreUploadsBefore` is null *all* other
    /// uploads are relevant there. Same field, opposite null behavior:
    /// do not reuse one filter for the other.
    ///
    /// This method then applies the remaining C# steps (`Template.cs:
    /// 543-561`): drop entries not after the current `uploaded_until`,
    /// sort ascending by publish-at; `next = GetNextDateTime(MinValue,
    /// false)` (with `now` clamped as in C#: `now + 24h`, `startDate`,
    /// and `uploadedUntil` all raise the search base); per entry, a
    /// minute-equal publish-at advances `uploaded_until` to that slot
    /// and fetches the following slot; an entry after the (possibly
    /// newly fetched) next slot stops the walk immediately. Schedule
    /// errors propagate as `Err` (C# throws), after any advances already
    /// written — partial progress persists, as in C#.
    pub fn set_schedule_progress_with_now(
        &mut self,
        finished_publish_ats: &[NaiveDateTime],
        now: NaiveDateTime,
    ) -> Result<(), ScheduleError> {
        if !self.use_publish_at_schedule || finished_publish_ats.is_empty() {
            return Ok(());
        }
        let Some(schedule) = &mut self.publish_at_schedule else {
            return Ok(());
        };
        if schedule.schedule_frequency == ScheduleFrequency::SpecificDate {
            return Ok(());
        }
        let original_uploaded_until = schedule.uploaded_until;
        let mut relevant: Vec<NaiveDateTime> = finished_publish_ats
            .iter()
            .copied()
            .filter(|publish_at| *publish_at > original_uploaded_until)
            .collect();
        relevant.sort_unstable();

        let min = dotnet_min_naive();
        let mut next = schedule.get_next_date_time(min, false, now)?;
        for publish_at in relevant {
            if truncate_to_minute_naive(publish_at) == truncate_to_minute_naive(next) {
                schedule.uploaded_until = next;
                next = schedule.get_next_date_time(min, false, now)?;
            }
            if publish_at > next {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Brief-signature wrapper delegating to
    /// [`Template::set_schedule_progress_with_now`] with
    /// `now = DateTime.MinValue`. Explicit divergence from C#: with no
    /// real `now`, `GetNextDateTime`'s `Now + 24h` clamp never engages,
    /// so the walk enumerates slots from the schedule start (start-date
    /// and uploaded-until clamps dominate) instead of from tomorrow —
    /// past finished slots advance `uploaded_until` here but not in C#.
    /// Schedule errors are swallowed (C# propagates the exception);
    /// advances written before an error still persist.
    pub fn set_schedule_progress(&mut self, finished_publish_ats: &[NaiveDateTime]) {
        let _ = self.set_schedule_progress_with_now(finished_publish_ats, dotnet_min_naive());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::automation_settings::AutomationSettings;
    use crate::domain::enums::{ScheduleFrequency, TemplateMode, UplStatus, Visibility};
    use crate::domain::schedule_time::ScheduleTime;
    use crate::domain::upload::Upload;
    use chrono::NaiveDate;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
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

    fn min_stamp() -> chrono::NaiveDateTime {
        at(1, 1, 1, 0, 0, 0)
    }

    fn upload_for_template() -> Upload {
        Upload {
            guid: Uuid::parse_str("22222222-3333-4444-5555-666666666666").unwrap(),
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: r"C:\Videos\clip.mkv".to_string(),
            thumbnail_file_path: None,
            playlist_id: Some("OldPlaylist".to_string()),
            template_id: None,
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "Old Title".to_string(),
            description: Some("Old Description".to_string()),
            tags: vec!["oldtag".to_string()],
            visibility: Visibility::Public,
            resumable_session_uri: None,
            bytes_sent: 0,
            video_id: None,
            not_exists_on_youtube: false,
            video_language: Some("fr-FR".to_string()),
            description_language: Some("fr-FR".to_string()),
            category_id: Some(1),
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
        }
    }

    fn daily_schedule() -> Schedule {
        let mut schedule = Schedule::new(at(2021, 12, 1, 0, 0, 0));
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = at(2022, 1, 1, 10, 0, 0);
        schedule.daily_day_frequency = 1;
        schedule.daily_default_time = ScheduleTime::from_hms(10, 0, 0).unwrap();
        schedule.daily_has_advanced_schedule = false;
        schedule
    }

    fn scheduled_template() -> Template {
        let mut template = sample_template();
        template.use_publish_at_schedule = true;
        template.publish_at_schedule = Some(daily_schedule());
        template
    }

    fn sample_template() -> Template {
        Template {
            guid: Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap(),
            created: stamp(),
            last_modified: stamp(),
            name: "First Template".to_string(),
            title: Some("First Title".to_string()),
            description: Some("First Description".to_string()),
            tags: vec!["one".to_string(), "two".to_string()],
            visibility: Visibility::Private,
            upload_ids: vec![Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap()],
            image_file_path: Some(r"C:\Images\first.jpg".to_string()),
            template_mode: TemplateMode::FolderBased,
            root_folder_path: Some(r"C:\Root".to_string()),
            part_of_file_name: Some("part".to_string()),
            thumbnail_folder_path: Some(r"C:\Thumbs".to_string()),
            thumbnail_fallback_file_path: Some(r"C:\Thumbs\fallback.jpg".to_string()),
            is_default: true,
            placeholder_folder_path: Some(r"C:\Placeholder".to_string()),
            playlist_id: Some("FirstPlaylistId".to_string()),
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: true,
            video_language: Some("en-US".to_string()),
            description_language: Some("de-DE".to_string()),
            category_id: Some(24),
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
            enable_automation: true,
            automation_settings: Some(AutomationSettings {
                add_with_status: UplStatus::Paused,
                ..AutomationSettings::default()
            }),
        }
    }

    #[test]
    fn constructs_from_fixture_values() {
        let template = sample_template();
        assert_eq!(
            template.guid,
            Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap()
        );
        assert_eq!(template.created, stamp());
        assert_eq!(template.last_modified, stamp());
        assert_eq!(template.name, "First Template");
        assert_eq!(template.title.as_deref(), Some("First Title"));
        assert_eq!(template.description.as_deref(), Some("First Description"));
        assert_eq!(template.tags, vec!["one".to_string(), "two".to_string()]);
        assert_eq!(template.visibility, Visibility::Private);
        assert_eq!(
            template.upload_ids,
            vec![Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap()]
        );
        assert_eq!(template.template_mode, TemplateMode::FolderBased);
        assert_eq!(template.playlist_id.as_deref(), Some("FirstPlaylistId"));
        assert_eq!(template.category_id, Some(24));
        assert_eq!(
            template.youtube_account_id,
            Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap()
        );
        assert!(template.is_default);
        assert!(!template.use_publish_at_schedule);
        assert_eq!(template.publish_at_schedule, None);
        assert!(template.set_playlist_after_publication);
        assert_eq!(template.video_language.as_deref(), Some("en-US"));
        assert_eq!(template.description_language.as_deref(), Some("de-DE"));
        assert!(template.enable_automation);
        assert_eq!(
            template
                .automation_settings
                .as_ref()
                .map(|settings| settings.add_with_status),
            Some(UplStatus::Paused)
        );
        assert_eq!(template.clone(), template);
    }

    #[test]
    fn normalize_after_load_preserves_domain_values() {
        let mut template = sample_template();
        let before = template.clone();
        template.normalize_after_load();
        assert_eq!(template, before);
    }

    // --- Task 6: Template::apply_to_upload (Upload.cs:567-762) ---

    #[test]
    fn apply_to_upload_account_mismatch_errors_and_leaves_upload_unchanged() {
        let template = sample_template();
        let mut upload = upload_for_template();
        upload.youtube_account_id =
            Uuid::parse_str("99999999-8888-7777-6666-555555555555").unwrap();
        let before = upload.clone();
        assert!(template.apply_to_upload(&mut upload, later(), "").is_err());
        assert_eq!(upload, before);
    }

    #[test]
    fn apply_to_upload_copies_values_and_nulls_playlist_when_set_after_publication() {
        let template = sample_template();
        let template_id = template.guid;
        let mut upload = upload_for_template();
        template.apply_to_upload(&mut upload, later(), "").unwrap();
        assert_eq!(upload.title, "First Title");
        assert_eq!(upload.description.as_deref(), Some("First Description"));
        assert_eq!(upload.tags, vec!["one".to_string(), "two".to_string()]);
        assert_eq!(upload.visibility, Visibility::Private);
        // sample_template has set_playlist_after_publication = true.
        assert_eq!(upload.playlist_id, None);
        assert_eq!(upload.video_language.as_deref(), Some("en-US"));
        assert_eq!(upload.description_language.as_deref(), Some("de-DE"));
        assert_eq!(upload.category_id, Some(24));
        assert_eq!(upload.template_id, Some(template_id));
        assert_eq!(upload.last_modified, later());
    }

    #[test]
    fn apply_to_upload_copies_playlist_when_not_set_after_publication() {
        let mut template = sample_template();
        template.set_playlist_after_publication = false;
        let mut upload = upload_for_template();
        template.apply_to_upload(&mut upload, later(), "").unwrap();
        assert_eq!(upload.playlist_id.as_deref(), Some("FirstPlaylistId"));
    }

    #[test]
    fn apply_to_upload_blank_template_values_keep_or_default_upload_values() {
        // Clear-template case: whitespace title falls back to the file-name
        // stem; whitespace description and empty tags leave the upload's
        // existing values untouched (Upload.cs:631-650, :600-624).
        let mut template = sample_template();
        template.title = Some("   ".to_string());
        template.description = Some(String::new());
        template.tags = Vec::new();
        let mut upload = upload_for_template();
        upload.file_path = r"C:\Videos\meeting.mkv".to_string();
        template.apply_to_upload(&mut upload, later(), "").unwrap();
        assert_eq!(upload.title, "meeting");
        assert_eq!(upload.description.as_deref(), Some("Old Description"));
        assert_eq!(upload.tags, vec!["oldtag".to_string()]);
    }

    #[test]
    fn apply_to_upload_placeholder_substitution_from_filename_only() {
        // getPlaceholderContents (Upload.cs:891-921) starts with the file
        // name; #<n># segments in the file name feed #0#, #1#, ... in the
        // template strings (regex #([^#]+)#, Upload.cs:609-619).
        let mut template = sample_template();
        template.title = Some("T #0#".to_string());
        template.description = Some("D #0#".to_string());
        template.tags = vec!["#0#".to_string(), "plain".to_string()];
        let mut upload = upload_for_template();
        upload.file_path = r"C:\Videos\clip #alpha#.mkv".to_string();
        template.apply_to_upload(&mut upload, later(), "").unwrap();
        assert_eq!(upload.title, "T alpha");
        assert_eq!(upload.description.as_deref(), Some("D alpha"));
        assert_eq!(upload.tags, vec!["alpha".to_string(), "plain".to_string()]);
    }

    #[test]
    fn apply_to_upload_placeholder_substitution_with_injected_txt_content() {
        // The caller injects the sibling .txt placeholder body; segments in
        // it follow the file-name segments in match order.
        let mut template = sample_template();
        template.title = Some("#0#/#1#".to_string());
        let mut upload = upload_for_template();
        upload.file_path = r"C:\Videos\clip.mkv".to_string();
        template
            .apply_to_upload(&mut upload, later(), "#one# and #two#")
            .unwrap();
        assert_eq!(upload.title, "one/two");
    }

    #[test]
    fn apply_to_upload_placeholder_without_match_leaves_literal() {
        let mut template = sample_template();
        template.title = Some("#0#".to_string());
        let mut upload = upload_for_template();
        upload.file_path = r"C:\Videos\plain.mkv".to_string();
        template.apply_to_upload(&mut upload, later(), "").unwrap();
        assert_eq!(upload.title, "#0#");
    }

    // --- Task 6: thumbnail auto-detection (Upload.cs:841-889) ---

    #[test]
    fn find_thumbnail_uses_thumb_folder_then_sibling_then_fallback() {
        let template = sample_template();
        let file_path = Path::new(r"C:\Videos\Video1.mkv");

        let in_thumb_folder: HashSet<PathBuf> =
            HashSet::from([PathBuf::from(r"C:\Thumbs\Video1.jpg")]);
        assert_eq!(
            template.find_thumbnail(file_path, |p: &Path| in_thumb_folder.contains(p)),
            Some(r"C:\Thumbs\Video1.jpg".to_string())
        );

        let in_sibling_dir: HashSet<PathBuf> =
            HashSet::from([PathBuf::from(r"C:\Videos\Video1.png")]);
        assert_eq!(
            template.find_thumbnail(file_path, |p: &Path| in_sibling_dir.contains(p)),
            Some(r"C:\Videos\Video1.png".to_string())
        );

        // Fallback is assigned without an existence check (Upload.cs:880-886).
        let nowhere: HashSet<PathBuf> = HashSet::new();
        assert_eq!(
            template.find_thumbnail(file_path, |p: &Path| nowhere.contains(p)),
            Some(r"C:\Thumbs\fallback.jpg".to_string())
        );

        let mut template = template;
        template.thumbnail_fallback_file_path = None;
        assert_eq!(
            template.find_thumbnail(file_path, |p: &Path| nowhere.contains(p)),
            None
        );
    }

    #[test]
    fn find_thumbnail_in_candidates_is_case_insensitive_and_excludes_self() {
        let mut template = sample_template();
        template.thumbnail_fallback_file_path = None;
        let file_path = Path::new(r"C:\Videos\Video1.mkv");
        let thumb_candidates = vec![
            PathBuf::from(r"C:\Thumbs\other.png"),
            PathBuf::from(r"C:\Thumbs\VIDEO1.JPG"),
        ];
        assert_eq!(
            template.find_thumbnail_in_candidates(file_path, &thumb_candidates, &[]),
            Some(r"C:\Thumbs\VIDEO1.JPG".to_string())
        );

        // Sibling scan excludes the upload file itself (Upload.cs:868).
        template.thumbnail_folder_path = None;
        let png_file = Path::new(r"C:\Videos\clip.png");
        let sibling_candidates = vec![
            PathBuf::from(r"C:\Videos\clip.png"),
            PathBuf::from(r"C:\Other\clip.jpg"),
        ];
        assert_eq!(
            template.find_thumbnail_in_candidates(png_file, &[], &sibling_candidates),
            Some(r"C:\Other\clip.jpg".to_string())
        );

        // A blank thumbnail folder disables the thumbnail-folder scan.
        template.thumbnail_folder_path = Some("  ".to_string());
        assert_eq!(
            template.find_thumbnail_in_candidates(file_path, &thumb_candidates, &[]),
            None
        );
    }

    #[test]
    fn auto_set_thumbnail_assigns_only_when_found_but_always_updates_last_modified() {
        let template = sample_template();
        let mut upload = upload_for_template();
        upload.file_path = r"C:\Videos\Video1.mkv".to_string();
        let in_sibling_dir: HashSet<PathBuf> =
            HashSet::from([PathBuf::from(r"C:\Videos\Video1.png")]);
        template.auto_set_thumbnail(&mut upload, later(), |p: &Path| in_sibling_dir.contains(p));
        assert_eq!(
            upload.thumbnail_file_path.as_deref(),
            Some(r"C:\Videos\Video1.png")
        );
        assert_eq!(upload.last_modified, later());

        // Not found and no fallback: existing thumbnail path is kept.
        let mut template = sample_template();
        template.thumbnail_folder_path = None;
        template.thumbnail_fallback_file_path = None;
        let mut upload = upload_for_template();
        upload.file_path = r"C:\Videos\Video1.mkv".to_string();
        upload.thumbnail_file_path = Some("keep.jpg".to_string());
        let nowhere: HashSet<PathBuf> = HashSet::new();
        template.auto_set_thumbnail(&mut upload, later(), |p: &Path| nowhere.contains(p));
        assert_eq!(upload.thumbnail_file_path.as_deref(), Some("keep.jpg"));
        assert_eq!(upload.last_modified, later());
    }

    // --- Task 6: publish-at slot search (Upload.cs:769-815) ---

    #[test]
    fn compute_publish_at_daily_skips_colliding_slots() {
        let template = scheduled_template();
        let now = at(2021, 12, 31, 0, 0, 0);
        assert_eq!(
            template.compute_publish_at(&[], now).unwrap(),
            Some(at(2022, 1, 2, 10, 0, 0))
        );
        assert_eq!(
            template
                .compute_publish_at(&[at(2022, 1, 2, 10, 0, 0)], now)
                .unwrap(),
            Some(at(2022, 1, 3, 10, 0, 0))
        );
        // Seconds on a stored publish time must not defeat the slot check
        // (BUG-25: minute-normalized comparison).
        assert_eq!(
            template
                .compute_publish_at(&[at(2022, 1, 2, 10, 0, 45), at(2022, 1, 3, 10, 0, 0)], now)
                .unwrap(),
            Some(at(2022, 1, 4, 10, 0, 0))
        );
    }

    #[test]
    fn compute_publish_at_specific_date_ignores_collisions() {
        let mut template = scheduled_template();
        let schedule = template.publish_at_schedule.as_mut().unwrap();
        schedule.schedule_frequency = ScheduleFrequency::SpecificDate;
        schedule.specific_date_date_time = at(2022, 6, 1, 12, 0, 0);
        assert_eq!(
            template
                .compute_publish_at(&[at(2022, 6, 1, 12, 0, 0)], at(2022, 1, 1, 0, 0, 0))
                .unwrap(),
            Some(at(2022, 6, 1, 12, 0, 0))
        );
    }

    #[test]
    fn compute_and_apply_publish_at_without_schedule() {
        let template = sample_template();
        assert_eq!(template.compute_publish_at(&[], stamp()).unwrap(), None);

        let mut upload = upload_for_template();
        upload.publish_at = Some(at(2022, 2, 2, 2, 2, 2));
        template
            .apply_publish_at(&mut upload, &[], later())
            .unwrap();
        // No schedule: publishAt cleared, visibility untouched (Upload.cs:777-780).
        assert_eq!(upload.publish_at, None);
        assert_eq!(upload.visibility, Visibility::Public);
        assert_eq!(upload.last_modified, later());
    }

    #[test]
    fn apply_publish_at_with_schedule_forces_private_and_sets_slot() {
        let template = scheduled_template();
        let mut upload = upload_for_template();
        template
            .apply_publish_at(&mut upload, &[], at(2021, 12, 31, 0, 0, 0))
            .unwrap();
        assert_eq!(upload.visibility, Visibility::Private);
        assert_eq!(upload.publish_at, Some(at(2022, 1, 2, 10, 0, 0)));
        assert_eq!(upload.last_modified, at(2021, 12, 31, 0, 0, 0));
    }

    // --- Task 6: Template::set_schedule_progress (Template.cs:533-563) ---
    // The caller passes publish-ats of Finished uploads already filtered by
    // the ignore-uploads-before rule (which compares UploadStart, not
    // available here); this method applies the >uploadedUntil filter, the
    // sort, and the consecutive-slot walk.

    #[test]
    fn set_schedule_progress_advances_over_consecutive_slots() {
        let mut template = scheduled_template();
        template.set_schedule_progress(&[at(2022, 1, 2, 10, 0, 0), at(2022, 1, 3, 10, 0, 0)]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            at(2022, 1, 3, 10, 0, 0)
        );
    }

    #[test]
    fn set_schedule_progress_stops_at_first_gap() {
        let mut template = scheduled_template();
        template.set_schedule_progress(&[at(2022, 1, 2, 10, 0, 0), at(2022, 1, 4, 10, 0, 0)]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            at(2022, 1, 2, 10, 0, 0)
        );
    }

    #[test]
    fn set_schedule_progress_no_advance_when_first_publish_at_is_after_next_slot() {
        let mut template = scheduled_template();
        template.set_schedule_progress(&[at(2022, 1, 5, 10, 0, 0)]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            min_stamp()
        );
    }

    #[test]
    fn set_schedule_progress_filters_already_uploaded_and_truncates_seconds() {
        let mut template = scheduled_template();
        template
            .publish_at_schedule
            .as_mut()
            .unwrap()
            .uploaded_until = at(2022, 1, 2, 10, 0, 0);
        // The Jan 2 entry is not > uploadedUntil and is filtered out before
        // the walk; a seconds-bearing publish time still matches its slot.
        template.set_schedule_progress(&[at(2022, 1, 2, 10, 0, 0), at(2022, 1, 3, 10, 0, 30)]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            at(2022, 1, 3, 10, 0, 0)
        );
    }

    #[test]
    fn set_schedule_progress_guards_specific_date_disabled_and_empty() {
        let mut template = scheduled_template();
        template.set_schedule_progress(&[]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            min_stamp()
        );

        let mut template = scheduled_template();
        template
            .publish_at_schedule
            .as_mut()
            .unwrap()
            .schedule_frequency = ScheduleFrequency::SpecificDate;
        template.set_schedule_progress(&[at(2022, 1, 2, 10, 0, 0)]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            min_stamp()
        );

        let mut template = scheduled_template();
        template.use_publish_at_schedule = false;
        template.set_schedule_progress(&[at(2022, 1, 2, 10, 0, 0)]);
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            min_stamp()
        );
    }

    // --- Fix round 1, finding 2: canonical now-clamped progress walk
    // (Template.cs:546 GetNextDateTime(MinValue, false) with real Now) ---

    #[test]
    fn set_schedule_progress_with_now_uses_real_now_clamp() {
        // Daily schedule from 2022-01-01 10:00 (slots at Jan 2, 3, ...).
        // With now = 2022-01-10 09:00, C#'s GetNextDateTime clamps the
        // search base to now + 24h, so the first candidate slot is
        // 2022-01-11 10:00 — the finished Jan 2/3 publish-ats lie before
        // it, never match, and uploadedUntil does not advance. (The
        // brief-signature wrapper with MinValue now advances to Jan 3
        // for the same input; see the consecutive-slots test above.)
        let mut template = scheduled_template();
        template
            .set_schedule_progress_with_now(
                &[at(2022, 1, 2, 10, 0, 0), at(2022, 1, 3, 10, 0, 0)],
                at(2022, 1, 10, 9, 0, 0),
            )
            .unwrap();
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            min_stamp()
        );

        // With now before the slots (2021-12-31), the clamp does not
        // skip them and the walk advances over both, as in C#.
        let mut template = scheduled_template();
        template
            .set_schedule_progress_with_now(
                &[at(2022, 1, 2, 10, 0, 0), at(2022, 1, 3, 10, 0, 0)],
                at(2021, 12, 31, 0, 0, 0),
            )
            .unwrap();
        assert_eq!(
            template
                .publish_at_schedule
                .as_ref()
                .unwrap()
                .uploaded_until,
            at(2022, 1, 3, 10, 0, 0)
        );

        // Schedule errors propagate (C# throws); a zero daily frequency
        // is rejected by the ported schedule calculation.
        let mut template = scheduled_template();
        template
            .publish_at_schedule
            .as_mut()
            .unwrap()
            .daily_day_frequency = 0;
        let result = template
            .set_schedule_progress_with_now(&[at(2022, 1, 2, 10, 0, 0)], at(2021, 12, 31, 0, 0, 0));
        assert!(matches!(
            result,
            Err(crate::domain::schedule::ScheduleError::InvalidSchedule(_))
        ));
    }

    // --- Fix round 1, finding 3: non-advancing slot search is an error ---

    #[test]
    fn find_free_publish_slot_non_advancing_is_an_error() {
        // The ported Schedule's get_next_date_time always advances for
        // non-SpecificDate frequencies, so the guard is unreachable via
        // a real schedule; test it through the injected advance step
        // (closest reachable setup) instead.
        let existing = [at(2022, 1, 2, 10, 0, 0)];
        let first = at(2022, 1, 2, 10, 0, 0);
        let result = find_free_publish_slot(&existing, |after| {
            Ok(if after < first { first } else { after })
        });
        assert!(matches!(
            result,
            Err(crate::domain::schedule::ScheduleError::InvalidSchedule(_))
        ));

        // An advancing step finds the next free slot normally.
        let following = at(2022, 1, 3, 10, 0, 0);
        let result = find_free_publish_slot(&existing, |after| {
            Ok(if after < first { first } else { following })
        });
        assert_eq!(result.unwrap(), following);
    }
}
