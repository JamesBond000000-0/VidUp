//! Secret-free frontend DTOs for the command layer.
//!
//! Nothing here ever carries credentials: no refresh tokens, no
//! `client_secret`, no `resumable_session_uri`. `SettingsView`
//! exposes `has_client_secret`; `UploadView` exposes
//! `has_resumable_session`. Secrets are write-only on the way in
//! (see `commands::SettingsPatch`) and never echoed back.

use crate::domain::account::YoutubeAccount;
use crate::domain::enums::{
    StatusInformationType, TemplateMode, TraceLevel, UplStatus, Visibility,
};
use crate::domain::lists::AddFilesResult;
use crate::domain::playlist::Playlist;
use crate::domain::schedule::Schedule;
use crate::domain::status_information::StatusInformation;
use crate::domain::template::Template;
use crate::domain::upload::Upload;
use crate::domain::user_settings::UserSettings;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Account as shown on cards/settings: identity + authentication,
/// never tokens. `is_authenticated` reflects the current
/// `use_custom_youtube_api_credentials` setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountView {
    pub guid: Uuid,
    pub name: String,
    pub is_authenticated: bool,
}

impl AccountView {
    pub fn from_account(
        account: &YoutubeAccount,
        use_custom_youtube_api_credentials: bool,
    ) -> Self {
        Self {
            guid: account.guid,
            name: account.name.clone(),
            is_authenticated: account.is_authenticated(use_custom_youtube_api_credentials),
        }
    }
}

/// One upload card. All researched card fields; computed `file_exists`
/// / `file_length` / `tags_character_count`; secret-free:
/// `resumable_session_uri` is replaced by `has_resumable_session`;
/// `status_on_deserialization` is not exposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadView {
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
    pub publish_at: Option<NaiveDateTime>,
    pub status_information: Vec<StatusInformationView>,
    pub title: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub visibility: Visibility,
    pub bytes_sent: i64,
    pub video_id: Option<String>,
    pub not_exists_on_youtube: bool,
    pub video_language: Option<String>,
    pub description_language: Option<String>,
    pub category_id: Option<i32>,
    pub youtube_account_id: Uuid,
    // --- computed for the card ---
    pub file_exists: bool,
    pub file_length: u64,
    pub tags_character_count: usize,
    pub has_resumable_session: bool,
}

impl UploadView {
    pub fn from_upload(upload: &Upload) -> Self {
        let path = std::path::Path::new(&upload.file_path);
        let file_exists = path.is_file();
        let file_length = if file_exists {
            std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        Self {
            guid: upload.guid,
            created: upload.created,
            last_modified: upload.last_modified,
            upload_start: upload.upload_start,
            upload_end: upload.upload_end,
            file_path: upload.file_path.clone(),
            thumbnail_file_path: upload.thumbnail_file_path.clone(),
            playlist_id: upload.playlist_id.clone(),
            template_id: upload.template_id,
            status: upload.status,
            publish_at: upload.publish_at,
            status_information: upload
                .status_information
                .iter()
                .map(StatusInformationView::from_status_information)
                .collect(),
            title: upload.title.clone(),
            description: upload.description.clone(),
            tags: upload.tags.clone(),
            visibility: upload.visibility,
            bytes_sent: upload.bytes_sent,
            video_id: upload.video_id.clone(),
            not_exists_on_youtube: upload.not_exists_on_youtube,
            video_language: upload.video_language.clone(),
            description_language: upload.description_language.clone(),
            category_id: upload.category_id,
            youtube_account_id: upload.youtube_account_id,
            file_exists,
            file_length,
            tags_character_count: upload.tags_character_count(),
            has_resumable_session: upload
                .resumable_session_uri
                .as_deref()
                .map(|uri| !uri.trim().is_empty())
                .unwrap_or(false),
        }
    }
}

/// One `StatusInformation` entry on an upload (secret-free).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusInformationView {
    pub date_time: NaiveDateTime,
    pub code: String,
    pub message: String,
    pub status_information_type: StatusInformationType,
}

impl StatusInformationView {
    pub fn from_status_information(info: &StatusInformation) -> Self {
        Self {
            date_time: info.date_time,
            code: info.code.clone(),
            message: info.message.clone(),
            status_information_type: info.status_information_type,
        }
    }
}

/// Reusable template, secret-free mirror of the domain template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateView {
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
    pub automation_settings: Option<AutomationSettingsView>,
}

/// Per-template automation options, secret-free mirror.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationSettingsView {
    pub add_new_files_automatically: bool,
    pub file_filter: Option<String>,
    pub deviating_folder_path: Option<String>,
    pub add_with_status: UplStatus,
    pub start_uploading_after_add: bool,
    pub execute_after_each_path: Option<String>,
    pub execute_after_template_path: Option<String>,
    pub execute_after_all_path: Option<String>,
}

impl AutomationSettingsView {
    fn from_automation_settings(
        settings: &crate::domain::automation_settings::AutomationSettings,
    ) -> Self {
        Self {
            add_new_files_automatically: settings.add_new_files_automatically,
            file_filter: settings.file_filter.clone(),
            deviating_folder_path: settings.deviating_folder_path.clone(),
            add_with_status: settings.add_with_status,
            start_uploading_after_add: settings.start_uploading_after_add,
            execute_after_each_path: settings.execute_after_each_path.clone(),
            execute_after_template_path: settings.execute_after_template_path.clone(),
            execute_after_all_path: settings.execute_after_all_path.clone(),
        }
    }
}

impl TemplateView {
    pub fn from_template(template: &Template) -> Self {
        Self {
            guid: template.guid,
            created: template.created,
            last_modified: template.last_modified,
            name: template.name.clone(),
            title: template.title.clone(),
            description: template.description.clone(),
            tags: template.tags.clone(),
            visibility: template.visibility,
            upload_ids: template.upload_ids.clone(),
            image_file_path: template.image_file_path.clone(),
            template_mode: template.template_mode,
            root_folder_path: template.root_folder_path.clone(),
            part_of_file_name: template.part_of_file_name.clone(),
            thumbnail_folder_path: template.thumbnail_folder_path.clone(),
            thumbnail_fallback_file_path: template.thumbnail_fallback_file_path.clone(),
            is_default: template.is_default,
            placeholder_folder_path: template.placeholder_folder_path.clone(),
            playlist_id: template.playlist_id.clone(),
            use_publish_at_schedule: template.use_publish_at_schedule,
            publish_at_schedule: template.publish_at_schedule.clone(),
            set_playlist_after_publication: template.set_playlist_after_publication,
            video_language: template.video_language.clone(),
            description_language: template.description_language.clone(),
            category_id: template.category_id,
            youtube_account_id: template.youtube_account_id,
            enable_automation: template.enable_automation,
            automation_settings: template
                .automation_settings
                .as_ref()
                .map(AutomationSettingsView::from_automation_settings),
        }
    }
}

/// Playlist as shown in pickers: id, title, owning account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlaylistView {
    pub id: String,
    pub title: String,
    pub account_id: Uuid,
}

/// Result of `add_files`: newly added uploads + C# `AddFilesResult`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddFilesOutput {
    pub added: Vec<UploadView>,
    pub result: AddFilesResultView,
}

/// Secret-free mirror of domain `AddFilesResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AddFilesResultView {
    pub template_auto_added: bool,
    pub start_auto_upload: bool,
}

impl From<AddFilesResult> for AddFilesResultView {
    fn from(result: AddFilesResult) -> Self {
        Self {
            template_auto_added: result.template_auto_added,
            start_auto_upload: result.start_auto_upload,
        }
    }
}

/// `upload:added` payload (Phase 6d): GUIDs of the uploads a
/// folder-watch intake just added to the graph. Emitted only by
/// the watcher consumer path (manual/dialog/drop intake already
/// refreshes locally). Field name is snake_case on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadAddedView {
    pub guids: Vec<Uuid>,
}

/// One Finished upload attached to a template, for the finished-uploads view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateFinishedUploadView {
    pub video_id: Option<String>,
    pub title: String,
    pub exists_on_youtube: bool,
}

/// Schedule overview projection (`get_schedule_overview`): this month's
/// publish calendar for the schedule-enabled templates, computed
/// server-side (the frontend never re-derives next dates). Field names
/// are the wire contract for the Phase 5a Task 3 dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduleOverviewView {
    pub month_label: String,
    pub weeks: Vec<ScheduleWeekView>,
    pub legend: Vec<ScheduleLegendView>,
}

/// One Monday-first calendar week; always exactly 7 day cells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduleWeekView {
    pub days: Vec<ScheduleDayView>,
}

/// One calendar cell. `day: None` is a filler cell belonging to the
/// previous/next month; `entries` is empty when nothing publishes that
/// day (the frontend renders the C# `-` chip for empty in-month days).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduleDayView {
    pub day: Option<i32>,
    pub entries: Vec<ScheduleEntryView>,
}

/// One publish event on a day: wall-clock `"hh:mm"`, the template it
/// belongs to, and its legend color (`"#RRGGBB"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduleEntryView {
    pub time: String,
    pub template_name: String,
    pub color: String,
}

/// Legend row: only templates with at least one event this month, in
/// palette-assignment order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduleLegendView {
    pub template_name: String,
    pub color: String,
}

/// `fetch_youtube_playlists` result: secret-free playlists + optional status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FetchYoutubePlaylistsView {
    pub playlists: Vec<PlaylistView>,
    pub status_information: Option<StatusInformationView>,
}

/// `create_youtube_playlist` result (Phase 7a §4.1): the created
/// playlist on success (`status_information` is `None`), or `None`
/// plus the ERR0015/ERR0016 status on an auth/quota failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateYoutubePlaylistView {
    pub playlist: Option<PlaylistView>,
    pub status_information: Option<StatusInformationView>,
}

/// Outcome of `run_auto_set_playlists` (manual trigger; C#
/// `PlaylistRibbonViewModel.autoSetPlaylistsAsync`): whether the run
/// completed without removals/failures, per-outcome counts, the
/// `StatusInformation` messages the run produced (INF/ERR codes as in
/// C#), and the new `last_auto_add_to_playlist` timestamp persisted by
/// the run. Secret-free: messages are the services' curated texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutoSetPlaylistsResultView {
    pub success: bool,
    pub added_count: usize,
    pub already_in_playlist_count: usize,
    pub not_public_count: usize,
    pub removed_playlist_count: usize,
    pub not_existing_upload_count: usize,
    pub failed_add_count: usize,
    pub messages: Vec<StatusInformationView>,
    pub last_auto_add_to_playlist: NaiveDateTime,
}

/// `auto-setting-playlists-changed` payload (C#
/// `AutoSettingPlaylistsStateChangedMessage`): `success` is only the
/// severity/color signal; `running` drives the active indicator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutoSettingPlaylistsChangedView {
    pub success: bool,
    pub running: bool,
    pub message: String,
}

/// Seed for the auto-set indicator, carried by `get_initial_state` so a
/// scheduler event emitted before the frontend subscribed is not lost:
/// derived purely from (settings snapshot, running flag, now).
/// `next_run_at` is the formatted next scheduled run
/// (`%Y-%m-%d %H:%M:%S`), `None` when auto-set is disabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutoSetTimerView {
    pub enabled: bool,
    pub running: bool,
    pub next_run_at: Option<String>,
    pub message: String,
}

/// Counts removed by `delete_account`'s cascade (the account's
/// uploads, templates and playlists). Secret-free.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteAccountResultView {
    pub removed_uploads: usize,
    pub removed_templates: usize,
    pub removed_playlists: usize,
}

impl PlaylistView {
    pub fn from_playlist(playlist: &Playlist) -> Self {
        Self {
            id: playlist.playlist_id.clone(),
            title: playlist.title.clone(),
            account_id: playlist.youtube_account_id,
        }
    }
}

/// User settings view: exactly the 17 persisted fields minus
/// `client_secret`, plus `has_client_secret`. The secret itself is
/// write-only (`SettingsPatch::client_secret`) and never returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsView {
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
    pub network_package_size_in_bytes: i32,
    pub keep_last_upload_per_template: bool,
    pub keep_last_upload_per_template_side: bool,
    pub automation_delay_in_seconds: i32,
    pub has_client_secret: bool,
}

impl SettingsView {
    pub fn from_settings(settings: &UserSettings) -> Self {
        Self {
            trace: settings.trace,
            trace_level: settings.trace_level,
            auto_set_playlists: settings.auto_set_playlists,
            last_auto_add_to_playlist: settings.last_auto_add_to_playlist,
            window_width: settings.window_width,
            window_height: settings.window_height,
            window_left: settings.window_left,
            window_top: settings.window_top,
            video_languages_filter: settings.video_languages_filter.clone(),
            postpone_post_upload_action_process_name: settings
                .postpone_post_upload_action_process_name
                .clone(),
            use_custom_youtube_api_credentials: settings.use_custom_youtube_api_credentials,
            client_id: settings.client_id.clone(),
            network_package_size_in_bytes: settings.network_package_size_in_bytes,
            keep_last_upload_per_template: settings.keep_last_upload_per_template,
            keep_last_upload_per_template_side: settings.keep_last_upload_per_template_side,
            automation_delay_in_seconds: settings.automation_delay_in_seconds,
            has_client_secret: settings
                .client_secret
                .as_deref()
                .is_some_and(|secret| !secret.is_empty()),
        }
    }
}

/// YouTube video category `{id,name}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CategoryView {
    pub id: i32,
    pub name: String,
}

/// Culture candidate `{name, english_name, selected}`;
/// `selected` = name in current `video_languages_filter`; selected
/// entries are listed first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CultureView {
    pub name: String,
    pub english_name: String,
    pub selected: bool,
}

/// Status-bar statistics. The seven C# `MainWindowViewModel` items;
/// [`StatsView::idle`] computes the values for the idle state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatsView {
    pub total_progress_percentage: f32,
    pub current_file_percent: String,
    pub current_file_time_left: String,
    pub current_file_mb_left: String,
    pub current_upload_speed_in_kilo_bytes_per_second: String,
    pub total_time_left: String,
    pub total_mb_left: String,
}

impl StatsView {
    /// Idle (not uploading) stats, mirroring `MainWindowViewModel`
    /// when `appStatus != Uploading`: per-file items are `"n/a"`,
    /// `total_progress_percentage` is `0`; `total_mb_left` is the
    /// remaining bytes of files to upload (resume-uploads variant
    /// when `resume_uploads`), in whole MiB with `N0` formatting.
    /// `resume_uploads` defaults to `true` in app wiring (C#
    /// `UploadRibbonViewModel.resumeUploads`); it is a non-persistent
    /// session toggle. `start_uploads(resume_uploads)` overrides it
    /// per run.
    pub fn idle(views: &[crate::youtube::stats::UploadStatView], resume_uploads: bool) -> Self {
        let remaining_bytes = if resume_uploads {
            crate::youtube::stats::get_remaining_bytes_of_files_to_upload_including_resumable(
                views,
                &[],
            )
        } else {
            crate::youtube::stats::get_remaining_bytes_of_files_to_upload(views, &[])
        };
        let remaining_mb =
            (remaining_bytes as f32 / crate::youtube::stats::BYTE_MEGA_BYTE_FACTOR as f32) as i64;
        Self {
            total_progress_percentage: 0.0,
            current_file_percent: "n/a".to_string(),
            current_file_time_left: "n/a".to_string(),
            current_file_mb_left: "n/a".to_string(),
            current_upload_speed_in_kilo_bytes_per_second: "n/a".to_string(),
            total_time_left: "n/a".to_string(),
            total_mb_left: format_thousands(remaining_mb),
        }
    }
}

/// C# `int.ToString("N0")` (thousands separators, invariant-style
/// comma; C# uses current culture, documented approximation).
fn format_thousands(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if negative { format!("-{out}") } else { out }
}

/// Frontend `get_initial_state` payload.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InitialState {
    pub uploads: Vec<UploadView>,
    pub templates: Vec<TemplateView>,
    pub playlists: Vec<PlaylistView>,
    pub accounts: Vec<AccountView>,
    pub settings: SettingsView,
    pub load: LoadView,
    pub auto_set_timer: AutoSetTimerView,
}

/// DTO-side view of `LoadOutcomeSummary`, ONE consistent snake_case
/// scheme for all fields (internal `ReserializeFlags` persists
/// camelCase; this view does not reuse it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoadView {
    pub reserialize: ReserializeView,
    pub backup_recovered_files: Vec<String>,
}

/// Re-serialize repair flags, snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ReserializeView {
    pub all_uploads: bool,
    pub upload_list: bool,
    pub template_list: bool,
    pub playlist_list: bool,
    pub youtube_account_list: bool,
}

impl From<&crate::LoadOutcomeSummary> for LoadView {
    fn from(summary: &crate::LoadOutcomeSummary) -> Self {
        let reserialize = summary.reserialize;
        Self {
            reserialize: ReserializeView {
                all_uploads: reserialize.all_uploads,
                upload_list: reserialize.upload_list,
                template_list: reserialize.template_list,
                playlist_list: reserialize.playlist_list,
                youtube_account_list: reserialize.youtube_account_list,
            },
            backup_recovered_files: summary.backup_recovered_files.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Upload-runner event payloads (Task 5). All fields are secret-free;
// resumable session URIs never cross the Tauri boundary.
// ---------------------------------------------------------------------------

/// `upload:starting` payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UploadStartingDto {
    pub upload_guid: Uuid,
}

/// `upload:finished` payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UploadFinishedDto {
    pub upload_guid: Uuid,
}

/// `upload:bytes-sent` payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UploadBytesSentDto {
    pub upload_guid: Uuid,
    pub bytes_sent: u64,
}

/// `upload:stats-updated` payload. Durations are seconds (f64), `None`
/// serializes as JSON `null`. Values are aggregate counters only.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct UploadStatsDto {
    pub total_progress_percentage: f32,
    pub current_file_percent: i32,
    pub current_file_mb_left: i32,
    pub current_file_time_left: Option<f64>,
    pub total_mb_left: i32,
    pub total_time_left: Option<f64>,
    pub current_speed_in_bytes_per_second: i64,
    pub current_speed_in_kilo_bytes_per_second: i64,
}

impl UploadStatsDto {
    pub fn from_snapshot(stats: &crate::youtube::stats::UploadStatsSnapshot) -> Self {
        Self {
            total_progress_percentage: stats.total_progress_percentage,
            current_file_percent: stats.current_file_percent,
            current_file_mb_left: stats.current_file_mb_left,
            current_file_time_left: stats.current_file_time_left.map(chrono_duration_to_seconds),
            total_mb_left: stats.total_mb_left,
            total_time_left: stats.total_time_left.map(chrono_duration_to_seconds),
            current_speed_in_bytes_per_second: stats.current_speed_in_bytes_per_second,
            current_speed_in_kilo_bytes_per_second: stats.current_speed_in_kilo_bytes_per_second,
        }
    }
}

/// Converts a chrono duration to seconds, preserving fractional seconds.
pub fn chrono_duration_to_seconds(duration: chrono::Duration) -> f64 {
    duration.num_seconds() as f64 + duration.subsec_nanos() as f64 / 1_000_000_000.0
}

/// `upload:resumable-session-uri-set` payload. Only the upload id is
/// emitted; the session URI itself remains server-side / persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ResumableSessionUriSetDto {
    pub upload_guid: Uuid,
}

/// `upload:session-started` payload: no session secrets or payload fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct SessionStartedDto {}

/// Session-level uploader outcome (`upload:session-finished`), converted
/// from `UploaderResult`; field names are snake_case on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UploaderResultDto {
    pub result: UploaderResultKind,
    pub data_sent: bool,
    pub upload_stopped: bool,
}

/// Serialized `UploaderResult` enum-string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum UploaderResultKind {
    NothingDone,
    NoDataSent,
    DataSent,
}

/// Acknowledgement returned immediately by `start_uploads`; the final
/// session result arrives only in `upload:session-finished`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StartUploadsAck {
    pub accepted: bool,
}

/// C# `PostUploadAction`: what to do after an upload session finishes.
/// Session-only (never persisted). The variant names are exactly the
/// frontend `PostUploadAction` union strings in `types.ts`; default
/// serde naming puts them on the wire as PascalCase strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PostUploadAction {
    None,
    FlashTaskbar,
    Close,
    SleepMode,
    Hibernate,
    Shutdown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::account::YoutubeAccount;
    use crate::domain::enums::StatusInformationType;
    use crate::domain::enums::TemplateMode;
    use crate::domain::enums::{UplStatus, Visibility};
    use crate::domain::playlist::Playlist;
    use crate::domain::status_information::StatusInformation;
    use crate::domain::template::Template;
    use crate::domain::upload::Upload;
    use crate::domain::user_settings::UserSettings;
    use chrono::{NaiveDate, NaiveDateTime};
    use uuid::Uuid;

    const SENTINEL_REFRESH_TOKEN: &str = "SENTINEL_REFRESH_TOKEN";
    const SENTINEL_REFRESH_TOKEN_CUSTOM: &str = "SENTINEL_REFRESH_TOKEN_CUSTOM";
    const SENTINEL_CLIENT_SECRET: &str = "SENTINEL_CLIENT_SECRET";
    const SENTINEL_SESSION_URI: &str = "SENTINEL_SESSION_URI";

    fn stamp() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn sample_account() -> YoutubeAccount {
        YoutubeAccount {
            guid: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
            name: "DefaultAccount".to_string(),
            refresh_token: Some(SENTINEL_REFRESH_TOKEN.to_string()),
            refresh_token_custom_api_credentials: Some(SENTINEL_REFRESH_TOKEN_CUSTOM.to_string()),
        }
    }

    fn sample_upload() -> Upload {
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
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: Some(UplStatus::Uploading),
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
            resumable_session_uri: Some(SENTINEL_SESSION_URI.to_string()),
            bytes_sent: 42,
            video_id: Some("dQw4w9WgXcQ".to_string()),
            not_exists_on_youtube: false,
            video_language: Some("en-US".to_string()),
            description_language: None,
            category_id: Some(24),
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
        }
    }

    fn sample_template() -> Template {
        Template {
            guid: Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc66").unwrap(),
            created: stamp(),
            last_modified: stamp(),
            name: "First Template".to_string(),
            title: Some("First Title".to_string()),
            description: Some("First Description".to_string()),
            tags: vec!["one".to_string()],
            visibility: Visibility::Private,
            upload_ids: vec![Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap()],
            image_file_path: None,
            template_mode: TemplateMode::FolderBased,
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: true,
            placeholder_folder_path: None,
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
            enable_automation: false,
            automation_settings: None,
        }
    }

    #[test]
    fn account_view_is_secret_free_and_carries_authentication() {
        let account = sample_account();
        let view = AccountView::from_account(&account, false);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains(SENTINEL_REFRESH_TOKEN), "{json}");
        assert!(!json.contains(SENTINEL_REFRESH_TOKEN_CUSTOM), "{json}");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let object = value.as_object().unwrap();
        assert!(!object.contains_key("refresh_token"), "{json}");
        assert!(
            !object.contains_key("refresh_token_custom_api_credentials"),
            "{json}"
        );
        assert_eq!(value["guid"], account.guid.to_string());
        assert_eq!(value["name"], "DefaultAccount");
        assert_eq!(value["is_authenticated"], true);
        // custom-credentials flag switches which token is checked
        let custom = AccountView::from_account(&account, true);
        assert!(custom.is_authenticated);
    }

    #[test]
    fn settings_view_is_secret_free_and_reports_has_client_secret() {
        let mut settings = UserSettings::default();
        settings.client_secret = Some(SENTINEL_CLIENT_SECRET.to_string());
        settings.client_id = Some("client-id".to_string());
        let view = SettingsView::from_settings(&settings);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains(SENTINEL_CLIENT_SECRET), "{json}");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let object = value.as_object().unwrap();
        assert!(!object.contains_key("client_secret"), "{json}");
        assert_eq!(value["has_client_secret"], true);
        // 17 fields minus client_secret plus has_client_secret
        assert_eq!(object.len(), 17, "{json}");
        let no_secret = SettingsView::from_settings(&UserSettings::default());
        assert!(!no_secret.has_client_secret);
        // Legacy disk value Some("") must not misreport a secret (final-review #5).
        let mut empty_secret = UserSettings::default();
        empty_secret.client_secret = Some(String::new());
        assert!(!SettingsView::from_settings(&empty_secret).has_client_secret);
    }

    #[test]
    fn upload_view_is_secret_free_with_computed_fields_and_no_excluded_fields() {
        let upload = sample_upload();
        let view = UploadView::from_upload(&upload);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains(SENTINEL_SESSION_URI), "{json}");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let object = value.as_object().unwrap();
        assert!(!object.contains_key("resumable_session_uri"), "{json}");
        assert!(!object.contains_key("status_on_deserialization"), "{json}");
        assert_eq!(value["has_resumable_session"], true);
        assert_eq!(value["tags_character_count"], 3);
        assert!(value.get("file_exists").unwrap().is_boolean());
        assert!(value.get("file_length").unwrap().is_number());
        assert_eq!(value["title"], "First Upload");
        assert_eq!(value["status"], "ReadyForUpload");
        assert_eq!(value["visibility"], "Unlisted");
    }

    #[test]
    fn upload_view_has_resumable_session_is_false_when_missing_or_blank() {
        let mut upload = sample_upload();
        upload.resumable_session_uri = None;
        assert!(!UploadView::from_upload(&upload).has_resumable_session);
        upload.resumable_session_uri = Some("   ".to_string());
        assert!(!UploadView::from_upload(&upload).has_resumable_session);
    }

    #[test]
    fn template_view_mirrors_domain_fields_secret_free() {
        let template = sample_template();
        let view = TemplateView::from_template(&template);
        let json = serde_json::to_string(&view).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["guid"], template.guid.to_string());
        assert_eq!(value["name"], "First Template");
        assert_eq!(value["title"], "First Title");
        assert_eq!(value["template_mode"], "FolderBased");
        assert_eq!(
            value["youtube_account_id"],
            template.youtube_account_id.to_string()
        );
    }

    #[test]
    fn playlist_view_maps_id_title_account() {
        let playlist = Playlist {
            playlist_id: "FirstPlaylistId".to_string(),
            title: "First Playlist".to_string(),
            created: stamp(),
            last_modified: stamp(),
            not_exists_on_youtube: false,
            youtube_account_id: Uuid::parse_str("8aa4ba25-5c5e-4206-86f1-9de211b34bd0").unwrap(),
        };
        let view = PlaylistView::from_playlist(&playlist);
        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(value["id"], "FirstPlaylistId");
        assert_eq!(value["title"], "First Playlist");
        assert_eq!(value["account_id"], playlist.youtube_account_id.to_string());
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 3, "{value}");
    }

    #[test]
    fn stats_view_idle_totals_computed_for_idle_state() {
        use crate::youtube::stats::{BYTE_MEGA_BYTE_FACTOR, UploadStatView};
        let views = vec![
            UploadStatView {
                guid: Uuid::new_v4(),
                status: UplStatus::ReadyForUpload,
                file_length: BYTE_MEGA_BYTE_FACTOR,
                bytes_sent: 0,
                is_authenticated: true,
                file_exists: true,
            },
            UploadStatView {
                guid: Uuid::new_v4(),
                status: UplStatus::Finished,
                file_length: 100 * BYTE_MEGA_BYTE_FACTOR,
                bytes_sent: 0,
                is_authenticated: true,
                file_exists: true,
            },
        ];
        let stats = StatsView::idle(&views, false);
        assert_eq!(stats.total_progress_percentage, 0.0);
        assert_eq!(stats.current_file_percent, "n/a");
        assert_eq!(stats.current_file_time_left, "n/a");
        assert_eq!(stats.current_file_mb_left, "n/a");
        assert_eq!(stats.current_upload_speed_in_kilo_bytes_per_second, "n/a");
        assert_eq!(stats.total_time_left, "n/a");
        assert_eq!(stats.total_mb_left, "1");
    }
}
