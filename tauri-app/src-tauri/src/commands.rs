//! Tauri command layer over the single shared `ContentStore`.
//!
//! All frontend-facing payloads are secret-free DTOs (`dto.rs`).
//! No refresh tokens, client secrets, or session URIs cross to the
//! frontend; `client_secret` on [`SettingsPatch`] is write-only.

use crate::AppState;
use crate::domain::enums::{ScheduleFrequency, TraceLevel};
use crate::dto::{
    AccountView, AddFilesOutput, AddFilesResultView, AutoSetPlaylistsResultView, AutoSetTimerView,
    AutoSettingPlaylistsChangedView, CategoryView, CreateYoutubePlaylistView, CultureView,
    DeleteAccountResultView, FetchYoutubePlaylistsView, InitialState, PlaylistView,
    PostUploadAction, ResumableSessionUriSetDto, ScheduleDayView, ScheduleEntryView,
    ScheduleLegendView, ScheduleOverviewView, ScheduleWeekView, SessionStartedDto, SettingsView,
    StatusInformationView, TemplateFinishedUploadView, TemplateView, UploadAddedView,
    UploadBytesSentDto, UploadFinishedDto, UploadStartingDto, UploadStatsDto, UploadView,
};
use crate::os_windows::SleepInhibitionHandle;
pub use crate::dto::{StartUploadsAck, UploaderResultDto, UploaderResultKind};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::Deserialize;
use tauri::{Emitter, Manager};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Settings patch
// ---------------------------------------------------------------------------

/// Partial settings patch; absent fields keep current values.
/// `client_secret` is write-only three-state:
/// - absent = keep current secret
/// - explicit `null` = keep current secret
/// - `""` = clear to `None`
/// - non-empty string = set
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SettingsPatch {
    #[serde(default)]
    pub trace: Option<bool>,
    #[serde(default)]
    pub trace_level: Option<TraceLevel>,
    #[serde(default)]
    pub auto_set_playlists: Option<bool>,
    #[serde(default)]
    pub last_auto_add_to_playlist: Option<NaiveDateTime>,
    #[serde(default)]
    pub window_width: Option<i32>,
    #[serde(default)]
    pub window_height: Option<i32>,
    #[serde(default)]
    pub window_left: Option<i32>,
    #[serde(default)]
    pub window_top: Option<i32>,
    #[serde(default)]
    pub video_languages_filter: Option<Vec<String>>,
    #[serde(default)]
    pub postpone_post_upload_action_process_name: Option<String>,
    #[serde(default)]
    pub use_custom_youtube_api_credentials: Option<bool>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub client_secret: Option<Option<String>>,
    #[serde(default)]
    pub network_package_size_in_bytes: Option<i32>,
    #[serde(default)]
    pub keep_last_upload_per_template: Option<bool>,
    #[serde(default)]
    pub keep_last_upload_per_template_side: Option<bool>,
    #[serde(default)]
    pub automation_delay_in_seconds: Option<i32>,
}

/// Serde helper: run inner deserialization only when the field is
/// present; `null` yields `Some(None)`, `""`/value `Some(Some(..))`.
/// Pair with `#[serde(default)]` so an absent field is `None`.
fn deserialize_some<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

/// `Debug` redacts the write-only secret; `client_secret` never
/// appears in logs.
impl std::fmt::Debug for SettingsPatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsPatch")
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
                &self
                    .client_secret
                    .as_ref()
                    .map(|inner| inner.as_ref().map(|_| "<redacted>")),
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

// ---------------------------------------------------------------------------
// Initial state / settings
// ---------------------------------------------------------------------------

pub fn get_initial_state_impl(state: &AppState) -> InitialState {
    let graph = state.store.graph_snapshot();
    let settings = state.store.settings_snapshot();
    let use_custom_youtube_api_credentials = settings.use_custom_youtube_api_credentials;

    InitialState {
        uploads: graph
            .upload_list_uploads()
            .iter()
            .map(UploadView::from_upload)
            .collect(),
        templates: graph
            .templates
            .iter()
            .map(TemplateView::from_template)
            .collect(),
        playlists: graph
            .playlists
            .iter()
            .map(PlaylistView::from_playlist)
            .collect(),
        accounts: graph
            .accounts
            .iter()
            .map(|account| AccountView::from_account(account, use_custom_youtube_api_credentials))
            .collect(),
        settings: SettingsView::from_settings(&settings),
        load: crate::dto::LoadView::from(&state.load_outcome),
        auto_set_timer: derive_auto_set_timer(
            &settings,
            state
                .auto_set_running
                .load(std::sync::atomic::Ordering::SeqCst),
            now_wall_clock(),
        ),
    }
}

/// `get_initial_state` command: full secret-free frontend snapshot.
#[tauri::command]
pub fn get_initial_state(state: tauri::State<AppState>) -> InitialState {
    get_initial_state_impl(state.inner())
}

pub fn get_settings_impl(state: &AppState) -> SettingsView {
    SettingsView::from_settings(&state.store.settings_snapshot())
}

/// `get_settings` command.
#[tauri::command]
pub fn get_settings(state: tauri::State<AppState>) -> SettingsView {
    get_settings_impl(state.inner())
}

/// Pure trigger check (C# `SettingsViewModel` + controller ruling):
/// clear the shared token cache when the custom-credentials flag,
/// `client_id`, or `client_secret` value actually changes
/// (old vs new comparison); `clear_all()`.
pub fn token_cache_needs_clear(
    old_settings: &crate::domain::user_settings::UserSettings,
    new_settings: &crate::domain::user_settings::UserSettings,
) -> bool {
    old_settings.use_custom_youtube_api_credentials
        != new_settings.use_custom_youtube_api_credentials
        || old_settings.client_id != new_settings.client_id
        || old_settings.client_secret != new_settings.client_secret
}

pub fn update_settings_impl(
    state: &AppState,
    patch: SettingsPatch,
) -> Result<SettingsView, String> {
    let old_settings = state.store.settings_snapshot();
    let mut new_settings = old_settings.clone();

    if let Some(value) = patch.trace {
        new_settings.trace = value;
    }
    if let Some(value) = patch.trace_level {
        new_settings.trace_level = value;
    }
    if let Some(value) = patch.auto_set_playlists {
        new_settings.auto_set_playlists = value;
    }
    if let Some(value) = patch.last_auto_add_to_playlist {
        new_settings.last_auto_add_to_playlist = value;
    }
    if let Some(value) = patch.window_width {
        new_settings.window_width = Some(value);
    }
    if let Some(value) = patch.window_height {
        new_settings.window_height = Some(value);
    }
    if let Some(value) = patch.window_left {
        new_settings.window_left = Some(value);
    }
    if let Some(value) = patch.window_top {
        new_settings.window_top = Some(value);
    }
    if let Some(value) = patch.video_languages_filter {
        new_settings.video_languages_filter = value;
    }
    if let Some(value) = patch.postpone_post_upload_action_process_name {
        new_settings.postpone_post_upload_action_process_name = Some(value);
    }
    if let Some(value) = patch.use_custom_youtube_api_credentials {
        new_settings.use_custom_youtube_api_credentials = value;
    }
    if let Some(value) = patch.client_id {
        new_settings.client_id = Some(value);
    }
    match patch.client_secret {
        // absent = keep; explicit null = keep
        None | Some(None) => {}
        Some(Some(value)) => {
            if value.is_empty() {
                new_settings.client_secret = None; // "" = clear to empty
            } else {
                new_settings.client_secret = Some(value); // value = set
            }
        }
    }
    if let Some(value) = patch.network_package_size_in_bytes {
        new_settings.network_package_size_in_bytes = value;
    }
    if let Some(value) = patch.keep_last_upload_per_template {
        new_settings.keep_last_upload_per_template = value;
    }
    if let Some(value) = patch.keep_last_upload_per_template_side {
        new_settings.keep_last_upload_per_template_side = value;
    }
    if let Some(value) = patch.automation_delay_in_seconds {
        new_settings.automation_delay_in_seconds = value;
    }

    let clear_cache = token_cache_needs_clear(&old_settings, &new_settings);

    state.store.set_settings(new_settings);
    if clear_cache {
        state.token_service.clear_all();
    }

    // Re-init tracer from the post-patch snapshot BEFORE serialize
    // (final-review #6): a serialize failure must not leave the tracer
    // on stale settings while the in-memory settings already changed.
    let effective = state.store.settings_snapshot();
    let data_dir = state.store.paths().dir.clone();
    state.tracer.init(&effective, &data_dir);

    // immediate serialize (C# `JsonSerializationSettings.SerializeSettings`)
    state
        .store
        .serialize_settings()
        .map_err(|error| error.to_string())?;

    // Phase 6a timer: wake the scheduler only when the effective
    // auto-set toggle actually changed (design §4.3).
    if old_settings.auto_set_playlists != effective.auto_set_playlists {
        state.auto_set_notify.notify_waiters();
    }

    Ok(SettingsView::from_settings(&effective))
}

/// `update_settings` command: partial patch; secret-free result;
/// clears token cache on credential changes; immediate serialize.
#[tauri::command]
pub fn update_settings(
    state: tauri::State<AppState>,
    patch: SettingsPatch,
) -> Result<SettingsView, String> {
    update_settings_impl(state.inner(), patch)
}

// ---------------------------------------------------------------------------
// Categories / cultures
// ---------------------------------------------------------------------------

pub fn get_categories_impl(_state: &AppState) -> Vec<CategoryView> {
    crate::domain::category::CATEGORIES
        .iter()
        .map(|category| CategoryView {
            id: category.id,
            name: category.name.to_string(),
        })
        .collect()
}

/// `get_categories` command: all YouTube categories `{id,name}`.
#[tauri::command]
pub fn get_categories(state: tauri::State<AppState>) -> Vec<CategoryView> {
    get_categories_impl(state.inner())
}

pub fn get_cultures_impl(state: &AppState, filter: Option<String>) -> Vec<CultureView> {
    let settings = state.store.settings_snapshot();
    crate::cultures::get_cultures(filter, &settings.video_languages_filter)
}

/// `get_cultures` command: embedded BCP47 candidates; `selected`
/// (name in `video_languages_filter`) always first; case-insensitive
/// substring match on `name`/`english_name`; empty filter = no filter.
#[tauri::command]
pub fn get_cultures(state: tauri::State<AppState>, filter: Option<String>) -> Vec<CultureView> {
    get_cultures_impl(state.inner(), filter)
}

// ---------------------------------------------------------------------------
// Upload / template / playlist commands (Task 3)
// ---------------------------------------------------------------------------

/// Partial upload edit. Absent fields keep current values; explicit `null`
/// clears nullable fields. `*_with_length` verification receives the upload
/// file's current metadata length (0 for a missing file), matching C#.
#[derive(Clone, Default, Deserialize)]
pub struct UploadPatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub visibility: Option<crate::domain::enums::Visibility>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub publish_at: Option<Option<NaiveDateTime>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub video_language: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub description_language: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub category_id: Option<Option<i32>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub playlist_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub thumbnail_file_path: Option<Option<String>>,
    /// `Some(None)` removes the template; `Some(Some(guid))` applies that
    /// template (same domain composition as `apply_template_to_upload`).
    #[serde(default, deserialize_with = "deserialize_some")]
    pub template_id: Option<Option<uuid::Uuid>>,
    /// C# `Upload.YoutubeAccount` change; clears playlist + template.
    #[serde(default)]
    pub youtube_account_id: Option<uuid::Uuid>,
}

/// Partial template edit. Absent fields keep current values; explicit `null`
/// clears nullable fields. Image and YouTube-account changes use dedicated
/// commands (`set_template_image`, `set_template_account`).
#[derive(Clone, Default, Deserialize)]
pub struct TemplatePatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub title: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub visibility: Option<crate::domain::enums::Visibility>,
    #[serde(default)]
    pub template_mode: Option<crate::domain::enums::TemplateMode>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub root_folder_path: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub part_of_file_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub thumbnail_folder_path: Option<Option<String>>,
    #[serde(default)]
    pub is_default: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub placeholder_folder_path: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub playlist_id: Option<Option<String>>,
    #[serde(default)]
    pub use_publish_at_schedule: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub publish_at_schedule: Option<Option<crate::domain::schedule::Schedule>>,
    #[serde(default)]
    pub set_playlist_after_publication: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub video_language: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub description_language: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub category_id: Option<Option<i32>>,
    #[serde(default)]
    pub enable_automation: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub automation_settings: Option<Option<crate::dto::AutomationSettingsView>>,
}

/// Input for `create_template`, mirroring C# `NewTemplateViewModel`'s
/// name/image/mode/folder/filename/account fields; all template editable
/// fields can be adjusted afterwards with `update_template`. Defaults match
/// the C# template constructor: FolderBased, no image, no folders, Private
/// visibility, no schedule, no playlist, empty tags, disabled automation.
#[derive(Clone, Deserialize)]
pub struct CreateTemplateInput {
    pub name: String,
    #[serde(default)]
    pub image_file_path: Option<String>,
    #[serde(default = "default_template_mode")]
    pub template_mode: crate::domain::enums::TemplateMode,
    #[serde(default)]
    pub root_folder_path: Option<String>,
    #[serde(default)]
    pub part_of_file_name: Option<String>,
    pub youtube_account_id: uuid::Uuid,
}

fn default_template_mode() -> crate::domain::enums::TemplateMode {
    crate::domain::enums::TemplateMode::FolderBased
}

/// C# `UploadTemplateAttribute` member names, used by
/// `reset_upload_to_template`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum UploadTemplateAttribute {
    All,
    Title,
    Description,
    Tags,
    Visibility,
    VideoLanguage,
    DescriptionLanguage,
    PublishAt,
    Playlist,
    Category,
}

/// Template selector shared by bulk commands: C# dummy `All`, dummy `None`,
/// or a concrete template GUID. `account_filter` applies to dummy selections
/// exactly as in C#; concrete template selection ignores it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum BulkTemplateSelector {
    All,
    None,
    Guid(uuid::Uuid),
}

/// Status filter shared by bulk commands: `All` or one `UplStatus`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(untagged)]
pub enum BulkStatusFilter {
    All,
    UplStatus(crate::domain::enums::UplStatus),
}

/// `bulk_delete_uploads` input, transcribing `deleteUploadsCore` /
/// `DeleteUploads(quick=false)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub struct BulkDeleteSpec {
    pub template: BulkTemplateSelector,
    pub status: BulkStatusFilter,
    pub keep_last: bool,
    pub account_filter: Option<uuid::Uuid>,
}

/// `bulk_reset_status` input, transcribing C# `resetUploadStatus`. The
/// `status` filter selects currently matching uploads; `reset_to_status`
/// is C# `resetToSelectedUploadStatus`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub struct BulkResetStatusSpec {
    pub template: BulkTemplateSelector,
    pub status: BulkStatusFilter,
    pub account_filter: Option<uuid::Uuid>,
    pub reset_to_status: crate::domain::enums::UplStatus,
}

/// `bulk_reset_attributes` input, transcribing C# `resetAttributes`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub struct BulkResetAttributesSpec {
    pub template: BulkTemplateSelector,
    pub attribute: UploadTemplateAttribute,
    pub account_filter: Option<uuid::Uuid>,
}

/// Which template image `set_template_image` replaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum TemplateImageKind {
    Banner,
    FallbackThumbnail,
}

fn now_wall_clock() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

fn file_length(path: &std::path::Path) -> u64 {
    std::fs::metadata(path)
        .map(|metadata| metadata.len())
        .unwrap_or(0)
}

fn upload_file_length(upload: &crate::domain::upload::Upload) -> u64 {
    file_length(std::path::Path::new(&upload.file_path))
}

fn persistence_error(error: crate::persistence::PersistenceError) -> String {
    error.to_string()
}

fn serialize_all_uploads(state: &AppState) -> Result<(), String> {
    state
        .store
        .serialize_all_uploads()
        .map_err(persistence_error)
}

fn serialize_upload_list(state: &AppState) -> Result<(), String> {
    state
        .store
        .serialize_upload_list()
        .map_err(persistence_error)
}

fn serialize_template_list(state: &AppState) -> Result<(), String> {
    state
        .store
        .serialize_template_list()
        .map_err(persistence_error)
}

fn serialize_playlist_list(state: &AppState) -> Result<(), String> {
    state
        .store
        .serialize_playlist_list()
        .map_err(persistence_error)
}

fn serialize_youtube_account_list(state: &AppState) -> Result<(), String> {
    state
        .store
        .serialize_youtube_account_list()
        .map_err(persistence_error)
}

fn schedule_all_uploads(state: &AppState) {
    state.store.schedule_all_uploads();
}

fn schedule_template_list(state: &AppState) {
    state.store.schedule_template_list();
}

fn with_graph_transaction<R>(
    state: &AppState,
    edit: impl FnOnce(&mut crate::persistence::save::ContentGraph) -> Result<R, String>,
) -> Result<R, String> {
    state.store.with_graph_mut(|graph| {
        let original = graph.clone();
        match edit(graph) {
            Ok(value) => Ok(value),
            Err(error) => {
                *graph = original;
                Err(error)
            }
        }
    })
}

fn upload_index(
    graph: &crate::persistence::save::ContentGraph,
    guid: uuid::Uuid,
) -> Result<usize, String> {
    graph
        .uploads_all
        .iter()
        .position(|upload| upload.guid == guid)
        .ok_or_else(|| format!("upload {guid} not found"))
}

fn template_index(
    graph: &crate::persistence::save::ContentGraph,
    guid: uuid::Uuid,
) -> Result<usize, String> {
    graph
        .templates
        .iter()
        .position(|template| template.guid == guid)
        .ok_or_else(|| format!("template {guid} not found"))
}

fn remove_template_ref(
    graph: &mut crate::persistence::save::ContentGraph,
    upload_guid: uuid::Uuid,
) {
    for template in graph.templates.iter_mut() {
        template.upload_ids.retain(|id| *id != upload_guid);
    }
}

fn validate_playlist_for_upload(
    graph: &crate::persistence::save::ContentGraph,
    upload: &crate::domain::upload::Upload,
    playlist_id: Option<&str>,
) -> Result<(), String> {
    let Some(playlist_id) = playlist_id.filter(|id| !id.trim().is_empty()) else {
        return Ok(());
    };
    let playlist = graph
        .playlist_by_id(playlist_id)
        .ok_or_else(|| format!("playlist {playlist_id} not found"))?;
    if playlist.youtube_account_id != upload.youtube_account_id {
        return Err(
            "Playlist's YouTube account must be the same as the upload's account.".to_string(),
        );
    }
    Ok(())
}

pub fn update_upload_impl(
    state: &AppState,
    guid: uuid::Uuid,
    patch: UploadPatch,
) -> Result<UploadView, String> {
    let now = now_wall_clock();
    let (view, template_changed, replaced_thumbnails) = with_graph_transaction(state, |graph| {
        let mut template_changed = false;
        let mut replaced_thumbnails: Vec<String> = Vec::new();

        // C# `Upload.YoutubeAccount`: changing account clears playlist +
        // template references. Template `upload_ids` back-references are
        // removed from the old template.
        if let Some(new_account_id) = patch.youtube_account_id {
            if graph.account_by_id(&new_account_id).is_none() {
                return Err(format!("YouTube account {new_account_id} not found"));
            }
            let index = upload_index(graph, guid)?;
            let account_changed = graph.uploads_all[index].youtube_account_id != new_account_id;
            if account_changed {
                remove_template_ref(graph, guid);
                let mut upload = graph.uploads_all[upload_index(graph, guid)?].clone();
                upload.template_id = None;
                upload.playlist_id = None;
                upload.youtube_account_id = new_account_id;
                upload.last_modified = now;
                let index = upload_index(graph, guid)?;
                graph.uploads_all[index] = upload;
                template_changed = true;
            }
        }

        // C# `Upload.Template`: setting/removing template changes
        // back-references; setting a template applies template values,
        // thumbnail auto-detection, and publish-at.
        if let Some(template_patch) = patch.template_id {
            match template_patch {
                None => {
                    let index = upload_index(graph, guid)?;
                    if graph.uploads_all[index].template_id.is_some() {
                        remove_template_ref(graph, guid);
                        let mut upload = graph.uploads_all[upload_index(graph, guid)?].clone();
                        upload.template_id = None;
                        upload.last_modified = now;
                        let index = upload_index(graph, guid)?;
                        graph.uploads_all[index] = upload;
                        template_changed = true;
                    }
                }
                Some(template_guid) => {
                    let index = upload_index(graph, guid)?;
                    let upload = graph.uploads_all[index].clone();
                    let template = graph
                        .template_by_id(&template_guid)
                        .cloned()
                        .ok_or_else(|| format!("template {template_guid} not found"))?;
                    let placeholder_content = read_template_placeholder(&upload, &template);
                    let (_, replaced) = apply_template_inner(
                        graph,
                        guid,
                        template_guid,
                        &placeholder_content,
                        now,
                    )?;
                    if let Some(replaced) = replaced {
                        replaced_thumbnails.push(replaced);
                    }
                    template_changed = true;
                }
            }
        }

        let index = upload_index(graph, guid)?;
        let mut upload = graph.uploads_all[index].clone();
        let length = upload_file_length(&upload);

        if let Some(title) = patch.title {
            upload.set_title_with_length(&title, now, length);
        }
        if let Some(description) = patch.description {
            upload.set_description_with_length(description, now, length);
        }
        if let Some(tags) = patch.tags {
            upload.set_tags_with_length(tags, now, length);
        }
        if let Some(visibility) = patch.visibility {
            upload.set_visibility(visibility);
        }
        if let Some(publish_at) = patch.publish_at {
            upload.set_publish_at(publish_at);
        }
        if let Some(video_language) = patch.video_language {
            upload.video_language = video_language;
        }
        if let Some(description_language) = patch.description_language {
            upload.description_language = description_language;
        }
        if let Some(category_id) = patch.category_id {
            upload.category_id = category_id;
        }
        if let Some(playlist_id) = patch.playlist_id {
            if let Some(playlist_id_value) = playlist_id.as_deref() {
                if playlist_id_value.trim().is_empty() {
                    return Err("Playlist must not be blank; use null to clear.".to_string());
                }
                validate_playlist_for_upload(graph, &upload, Some(playlist_id_value))?;
            }
            upload.playlist_id = playlist_id;
        }
        if let Some(thumbnail_file_path) = patch.thumbnail_file_path {
            if let Some(previous) = upload.thumbnail_file_path.clone() {
                replaced_thumbnails.push(previous);
            }
            upload.thumbnail_file_path = thumbnail_file_path;
        }
        upload.last_modified = now;

        let index = upload_index(graph, guid)?;
        graph.uploads_all[index] = upload.clone();
        Ok((UploadView::from_upload(&upload), template_changed, replaced_thumbnails))
    })?;

    schedule_all_uploads(state);
    if template_changed {
        schedule_template_list(state);
    }
    // C# `Upload.ThumbnailFilePath` setter raises `ThumbnailChanged` on
    // every change (explicit patch and template auto-set replacement
    // alike); `UploadList` then calls
    // `DeleteThumbnailFallbackIfPossible(old)`. Best-effort after commit:
    // failures are traced, never propagated, and the refcount guard
    // keeps still-referenced files.
    for replaced in &replaced_thumbnails {
        delete_image_best_effort(
            state,
            Some(replaced.as_str()),
            TemplateImageKind::FallbackThumbnail,
        );
    }
    Ok(view)
}

#[tauri::command]
pub fn update_upload(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    patch: UploadPatch,
) -> Result<UploadView, String> {
    update_upload_impl(state.inner(), guid, patch)
}

fn read_placeholder_file(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn find_sibling_placeholder_txt(video_path: &std::path::Path) -> Option<std::path::PathBuf> {
    let parent = video_path.parent()?;
    let stem = video_path.file_stem()?.to_string_lossy().to_lowercase();
    let entries = std::fs::read_dir(parent).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(candidate_stem) = path.file_stem() else {
            continue;
        };
        let candidate_stem = candidate_stem.to_string_lossy().to_lowercase();
        if candidate_stem != stem {
            continue;
        }
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().into_owned())
            .unwrap_or_default();
        if extension == "txt" {
            return Some(path);
        }
    }
    None
}

fn read_sibling_placeholder_txt(video_path: &std::path::Path) -> String {
    find_sibling_placeholder_txt(video_path)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default()
}

fn read_template_placeholder(
    upload: &crate::domain::upload::Upload,
    template: &crate::domain::template::Template,
) -> String {
    // C# `getPlaceholderContents`: template placeholder folder when set,
    // otherwise sibling directory; matching stem is case-insensitive, the
    // `.txt` extension check itself is case-sensitive.
    let video_path = std::path::Path::new(&upload.file_path);
    let stem = match video_path.file_stem() {
        Some(stem) => stem.to_string_lossy().to_lowercase(),
        None => return String::new(),
    };
    let placeholder_folder = template
        .placeholder_folder_path
        .as_deref()
        .filter(|folder| !folder.trim().is_empty());
    let folder = match placeholder_folder {
        Some(folder) => std::path::PathBuf::from(folder),
        None => match video_path.parent().map(|parent| parent.to_path_buf()) {
            Some(parent) => parent,
            None => return String::new(),
        },
    };
    if !folder.is_dir() {
        // C# returns just the file name (no placeholder body); either way no
        // `#n#` matches are contributed.
        return String::new();
    }
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let candidate_stem = match path.file_stem() {
                Some(candidate_stem) => candidate_stem.to_string_lossy().to_lowercase(),
                None => continue,
            };
            if candidate_stem != stem {
                continue;
            }
            let extension = path
                .extension()
                .map(|extension| extension.to_string_lossy().into_owned())
                .unwrap_or_default();
            if extension == "txt" {
                if let Ok(contents) = std::fs::read_to_string(path) {
                    return contents;
                }
            }
        }
    }
    // C# only returns file name when no `.txt` match; it adds no placeholder
    // body. The domain substitution source supplies the file name itself.
    String::new()
}

fn existing_publish_ats(
    graph: &crate::persistence::save::ContentGraph,
    template_id: uuid::Uuid,
    exclude_upload: uuid::Uuid,
    template: &crate::domain::template::Template,
) -> Vec<NaiveDateTime> {
    let Some(template) = graph.template_by_id(&template_id).or(Some(template)) else {
        return Vec::new();
    };
    let ignore_uploads_before = template
        .publish_at_schedule
        .as_ref()
        .and_then(|schedule| schedule.ignore_uploads_before);
    let mut result = Vec::new();
    for upload_guid in &template.upload_ids {
        if *upload_guid == exclude_upload {
            continue;
        }
        let Some(upload) = graph.upload_by_id(upload_guid) else {
            continue;
        };
        if let Some(ignore_uploads_before) = ignore_uploads_before {
            let relevant = match upload.upload_start {
                None => true,
                Some(upload_start) => upload_start > ignore_uploads_before,
            };
            if !relevant {
                continue;
            }
        }
        if let Some(publish_at) = upload.publish_at {
            result.push(publish_at);
        }
    }
    result
}

fn apply_template_inner(
    graph: &mut crate::persistence::save::ContentGraph,
    upload_guid: uuid::Uuid,
    template_guid: uuid::Uuid,
    placeholder_content: &str,
    now: NaiveDateTime,
) -> Result<(crate::domain::upload::Upload, Option<String>), String> {
    let upload_pos = upload_index(graph, upload_guid)?;
    let template_pos = template_index(graph, template_guid)?;
    let mut upload = graph.uploads_all[upload_pos].clone();
    // Thumbnail replaced by `auto_set_thumbnail` below; the caller cleans
    // the old stored path up after commit (C# `ThumbnailChanged` -> old).
    let replaced_thumbnail = upload.thumbnail_file_path.clone();
    let template = graph.templates[template_pos].clone();

    if template.youtube_account_id != upload.youtube_account_id {
        return Err(crate::domain::upload::DomainError::AccountMismatch.to_string());
    }
    let length = upload_file_length(&upload);

    // C# `Upload.Template` removes from the old template and adds to the
    // new one, then runs template copy + thumbnail + publish-at.
    remove_template_ref(graph, upload_guid);
    let template_pos = template_index(graph, template_guid)?;
    if !graph.templates[template_pos]
        .upload_ids
        .contains(&upload_guid)
    {
        graph.templates[template_pos].upload_ids.push(upload_guid);
    }

    template
        .apply_to_upload(&mut upload, now, placeholder_content)
        .map_err(|error| error.to_string())?;
    template.auto_set_thumbnail(&mut upload, now, |path| path.is_file());
    let existing = existing_publish_ats(graph, template_guid, upload_guid, &template);
    template
        .apply_publish_at(&mut upload, &existing, now)
        .map_err(|error| error.to_string())?;
    upload.verify_and_set_upload_status_with_length(length);
    upload.last_modified = now;

    let upload_pos = upload_index(graph, upload_guid)?;
    graph.uploads_all[upload_pos] = upload.clone();
    Ok((upload, replaced_thumbnail))
}

pub fn apply_template_to_upload_impl(
    state: &AppState,
    upload_guid: uuid::Uuid,
    template_guid: uuid::Uuid,
    placeholder_txt_path: Option<String>,
) -> Result<UploadView, String> {
    let now = now_wall_clock();
    let (view, replaced_thumbnail) = with_graph_transaction(state, |graph| {
        let upload_pos = upload_index(graph, upload_guid)?;
        let template_pos = template_index(graph, template_guid)?;
        let upload = graph.uploads_all[upload_pos].clone();
        let template = graph.templates[template_pos].clone();
        let placeholder_content = match placeholder_txt_path {
            Some(path) => read_placeholder_file(&path),
            None => read_template_placeholder(&upload, &template),
        };
        let (upload, replaced) =
            apply_template_inner(graph, upload_guid, template_guid, &placeholder_content, now)?;
        Ok((UploadView::from_upload(&upload), replaced))
    })?;

    schedule_all_uploads(state);
    schedule_template_list(state);
    // Best-effort: the refcount guard keeps the old file when the new
    // thumbnail (or a template/another upload) still references it.
    delete_image_best_effort(
        state,
        replaced_thumbnail.as_deref(),
        TemplateImageKind::FallbackThumbnail,
    );
    Ok(view)
}

#[tauri::command]
pub fn apply_template_to_upload(
    state: tauri::State<AppState>,
    upload_guid: uuid::Uuid,
    template_guid: uuid::Uuid,
    placeholder_txt_path: Option<String>,
) -> Result<UploadView, String> {
    apply_template_to_upload_impl(
        state.inner(),
        upload_guid,
        template_guid,
        placeholder_txt_path,
    )
}

fn apply_single_template_attribute(
    graph: &mut crate::persistence::save::ContentGraph,
    upload_guid: uuid::Uuid,
    attribute: UploadTemplateAttribute,
    now: NaiveDateTime,
) -> Result<crate::domain::upload::Upload, String> {
    let upload_pos = upload_index(graph, upload_guid)?;
    let original = graph.uploads_all[upload_pos].clone();
    let template_id = original
        .template_id
        .ok_or_else(|| format!("upload {upload_guid} has no template"))?;
    let template = graph
        .template_by_id(&template_id)
        .cloned()
        .ok_or_else(|| format!("template {template_id} not found"))?;
    if template.youtube_account_id != original.youtube_account_id {
        return Err(crate::domain::upload::DomainError::AccountMismatch.to_string());
    }

    let placeholder_content = read_template_placeholder(&original, &template);
    let mut full = original.clone();
    template
        .apply_to_upload(&mut full, now, &placeholder_content)
        .map_err(|error| error.to_string())?;

    let mut updated = original.clone();
    match attribute {
        UploadTemplateAttribute::All => {
            updated = full;
            let existing = existing_publish_ats(graph, template_id, upload_guid, &template);
            template
                .apply_publish_at(&mut updated, &existing, now)
                .map_err(|error| error.to_string())?;
        }
        UploadTemplateAttribute::Title => updated.title = full.title,
        UploadTemplateAttribute::Description => {
            if template
                .description
                .as_deref()
                .map(|description| !description.trim().is_empty())
                .unwrap_or(false)
            {
                updated.description = full.description;
            }
        }
        UploadTemplateAttribute::Tags => {
            if !template.tags.is_empty() {
                updated.tags = full.tags;
            }
        }
        UploadTemplateAttribute::Visibility => updated.visibility = template.visibility,
        UploadTemplateAttribute::VideoLanguage => {
            updated.video_language = template.video_language.clone()
        }
        UploadTemplateAttribute::DescriptionLanguage => {
            updated.description_language = template.description_language.clone();
        }
        UploadTemplateAttribute::PublishAt => {
            updated.publish_at = None;
            let existing = existing_publish_ats(graph, template_id, upload_guid, &template);
            template
                .apply_publish_at(&mut updated, &existing, now)
                .map_err(|error| error.to_string())?;
        }
        UploadTemplateAttribute::Playlist => {
            updated.playlist_id = if template.set_playlist_after_publication {
                None
            } else {
                template.playlist_id.clone()
            };
        }
        UploadTemplateAttribute::Category => updated.category_id = template.category_id,
    }
    updated.last_modified = now;
    graph.uploads_all[upload_pos] = updated.clone();
    Ok(updated)
}

pub fn reset_upload_to_template_impl(
    state: &AppState,
    guid: uuid::Uuid,
    attribute: UploadTemplateAttribute,
) -> Result<UploadView, String> {
    let now = now_wall_clock();
    let view = with_graph_transaction(state, |graph| {
        let upload = apply_single_template_attribute(graph, guid, attribute, now)?;
        Ok(UploadView::from_upload(&upload))
    })?;
    schedule_all_uploads(state);
    Ok(view)
}

#[tauri::command]
pub fn reset_upload_to_template(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    attribute: UploadTemplateAttribute,
) -> Result<UploadView, String> {
    reset_upload_to_template_impl(state.inner(), guid, attribute)
}

/// C# `resetUploadStatus` target selection (UploadViewModel:1014-1045):
/// verify first; `Stopped` only when bytes were sent and current status is
/// neither `Stopped` nor `Finished`; otherwise `ReadyForUpload`.
fn reset_upload_status_target(
    upload: &crate::domain::upload::Upload,
    file_length: u64,
) -> Option<crate::domain::enums::UplStatus> {
    use crate::domain::enums::UplStatus;
    if upload.verify_for_upload(file_length).is_err() {
        return None;
    }
    if upload.bytes_sent > 0
        && upload.status != UplStatus::Stopped
        && upload.status != UplStatus::Finished
    {
        Some(UplStatus::Stopped)
    } else {
        Some(UplStatus::ReadyForUpload)
    }
}

/// C# `resetUploadStatus` command body (UploadViewModel:1014-1045), retained
/// separately from direct `set_upload_status`, which corresponds to
/// `setPausedUploadStatus` / the `UploadStatus` setter for an explicit target.
pub fn reset_upload_status_impl(state: &AppState, guid: uuid::Uuid) -> Result<UploadView, String> {
    let now = now_wall_clock();
    let view = with_graph_transaction(state, |graph| {
        let index = upload_index(graph, guid)?;
        let mut upload = graph.uploads_all[index].clone();
        let length = upload_file_length(&upload);
        let target = reset_upload_status_target(&upload, length).ok_or_else(|| {
            "Upload can only be in paused state due to Youtube limitations.".to_string()
        })?;
        // No session check here (final-review #11): C# single reset
        // (`UploadViewModel.cs:1021-1025`) sets `Stopped` unconditionally
        // once the target is chosen; the session guard belongs only to
        // the bulk ribbon reset.
        upload
            .set_status_with_length(target, now, length)
            .map_err(|error| error.to_string())?;
        graph.uploads_all[index] = upload.clone();
        Ok(UploadView::from_upload(&upload))
    })?;
    schedule_all_uploads(state);
    Ok(view)
}

pub fn set_upload_status_impl(
    state: &AppState,
    guid: uuid::Uuid,
    status: crate::domain::enums::UplStatus,
) -> Result<UploadView, String> {
    let now = now_wall_clock();
    let view = with_graph_transaction(state, |graph| {
        let index = upload_index(graph, guid)?;
        let mut upload = graph.uploads_all[index].clone();
        let length = upload_file_length(&upload);
        upload
            .set_status_with_length(status, now, length)
            .map_err(|error| error.to_string())?;
        graph.uploads_all[index] = upload.clone();
        Ok(UploadView::from_upload(&upload))
    })?;
    schedule_all_uploads(state);
    Ok(view)
}

#[tauri::command]
pub fn set_upload_status(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    status: crate::domain::enums::UplStatus,
) -> Result<UploadView, String> {
    set_upload_status_impl(state.inner(), guid, status)
}

/// C# `resetstatus`: verify, choose `Stopped` when bytes were sent and
/// current status is not `Stopped`/`Finished`, else `ReadyForUpload`.
///
/// Verify-failure contract: return `Err` (rather than C#'s silent `false`),
/// leave graph unchanged, and schedule no save. `Stopped`, when selected,
/// is set with no resumable-session check (C# `UploadViewModel:1021-1025`
/// sets `Stopped` directly; the bulk ribbon reset keeps its own session
/// guard); `resumable_session_uri` is never exposed.
#[tauri::command]
pub fn reset_upload_status(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
) -> Result<UploadView, String> {
    reset_upload_status_impl(state.inner(), guid)
}

pub fn delete_upload_impl(state: &AppState, guid: uuid::Uuid) -> Result<(), String> {
    let (removed_guids, had_template, removed_thumbnails) =
        with_graph_transaction(state, |graph| {
            let (had_template, removed_thumbnail) = {
                let target = graph.upload_by_id(&guid);
                (
                    target.map(|upload| upload.template_id.is_some()).unwrap_or(false),
                    target.and_then(|upload| upload.thumbnail_file_path.clone()),
                )
            };
            let removed = graph.delete_uploads(|upload| upload.guid == guid, false);
            if removed.is_empty() {
                return Err(format!("upload {guid} not found"));
            }
            // C# `DeleteUploads` deletes the removed upload's stored
            // fallback thumbnail (UploadList.cs:292-295); captured here
            // inside the transaction, deleted best-effort after commit.
            Ok((removed, had_template, removed_thumbnail.into_iter().collect::<Vec<_>>()))
        })?;
    let _ = removed_guids;

    serialize_all_uploads(state)?;
    serialize_upload_list(state)?;
    if had_template {
        serialize_template_list(state)?;
    }
    for path in &removed_thumbnails {
        delete_image_best_effort(
            state,
            Some(path.as_str()),
            TemplateImageKind::FallbackThumbnail,
        );
    }
    Ok(())
}

#[tauri::command]
pub fn delete_upload(state: tauri::State<AppState>, guid: uuid::Uuid) -> Result<(), String> {
    delete_upload_impl(state.inner(), guid)
}

pub fn reorder_uploads_impl(
    state: &AppState,
    ordered_guids: Vec<uuid::Uuid>,
) -> Result<(), String> {
    with_graph_transaction(state, |graph| {
        let current: std::collections::HashSet<uuid::Uuid> =
            graph.upload_list_order.iter().copied().collect();
        let requested: std::collections::HashSet<uuid::Uuid> =
            ordered_guids.iter().copied().collect();
        if ordered_guids.len() != graph.upload_list_order.len()
            || requested.len() != ordered_guids.len()
            || current != requested
        {
            return Err(
                "ordered_guids must contain every current upload GUID exactly once".to_string(),
            );
        }
        graph.upload_list_order = ordered_guids;
        Ok(())
    })?;
    serialize_upload_list(state)
}

#[tauri::command]
pub fn reorder_uploads(
    state: tauri::State<AppState>,
    ordered_guids: Vec<uuid::Uuid>,
) -> Result<(), String> {
    reorder_uploads_impl(state.inner(), ordered_guids)
}

fn absolute_path_string(path: &std::path::Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

pub fn add_files_impl(
    state: &AppState,
    paths: Vec<String>,
    fallback_account_id: uuid::Uuid,
    consider_automation_dir: Option<bool>,
) -> Result<AddFilesOutput, String> {
    let consider_automation_dir = consider_automation_dir.unwrap_or(false);
    let now = now_wall_clock();

    let mut full_paths: Vec<std::path::PathBuf> =
        paths.into_iter().map(std::path::PathBuf::from).collect();
    full_paths.sort_by(|left, right| {
        absolute_path_string(left)
            .as_bytes()
            .cmp(absolute_path_string(right).as_bytes())
    });

    let (added, result, replaced_thumbnails) = with_graph_transaction(state, |graph| {
        let mut replaced_thumbnails: Vec<String> = Vec::new();
        let before_order: std::collections::HashSet<uuid::Uuid> =
            graph.upload_list_order.iter().copied().collect();
        let list_len_before = graph.upload_list_order.len();
        let add_result = graph.add_files(
            &full_paths,
            fallback_account_id,
            &|path| std::fs::metadata(path).ok().map(|metadata| metadata.len()),
            consider_automation_dir,
            now,
        );
        let _ = list_len_before;

        let new_guids: Vec<uuid::Uuid> = graph
            .upload_list_order
            .iter()
            .filter(|guid| !before_order.contains(guid))
            .copied()
            .collect();

        for upload_guid in &new_guids {
            let upload_pos = upload_index(graph, *upload_guid)?;
            let upload = graph.uploads_all[upload_pos].clone();
            let Some(template_id) = upload.template_id else {
                continue;
            };
            let Some(template) = graph.template_by_id(&template_id).cloned() else {
                continue;
            };
            let placeholder_content =
                read_sibling_placeholder_txt(std::path::Path::new(&upload.file_path));
            let mut updated = upload.clone();
            template
                .apply_to_upload(&mut updated, now, &placeholder_content)
                .map_err(|error| error.to_string())?;
            // Capture the pre-auto-set thumbnail for post-commit cleanup
            // (C# `ThumbnailChanged` old-value semantics). New uploads
            // start with `None` by construction, so this is normally
            // empty; kept for parity if an initial thumbnail exists.
            if let Some(previous) = updated.thumbnail_file_path.clone() {
                replaced_thumbnails.push(previous);
            }
            template.auto_set_thumbnail(&mut updated, now, |path| path.is_file());
            let existing = existing_publish_ats(graph, template_id, *upload_guid, &template);
            template
                .apply_publish_at(&mut updated, &existing, now)
                .map_err(|error| error.to_string())?;
            updated.verify_and_set_upload_status_with_length(upload_file_length(&upload));
            updated.last_modified = now;
            let upload_pos = upload_index(graph, *upload_guid)?;
            graph.uploads_all[upload_pos] = updated;
        }

        let added = new_guids
            .iter()
            .filter_map(|guid| graph.upload_by_id(guid))
            .map(UploadView::from_upload)
            .collect();
        Ok((added, add_result, replaced_thumbnails))
    })?;

    serialize_all_uploads(state)?;
    serialize_upload_list(state)?;
    if result.template_auto_added {
        serialize_template_list(state)?;
    }
    for path in &replaced_thumbnails {
        delete_image_best_effort(
            state,
            Some(path.as_str()),
            TemplateImageKind::FallbackThumbnail,
        );
    }

    Ok(AddFilesOutput {
        added,
        result: AddFilesResultView::from(result),
    })
}

#[tauri::command]
pub fn add_files(
    state: tauri::State<AppState>,
    paths: Vec<String>,
    fallback_account_id: uuid::Uuid,
    consider_automation_dir: Option<bool>,
) -> Result<AddFilesOutput, String> {
    add_files_impl(
        state.inner(),
        paths,
        fallback_account_id,
        consider_automation_dir,
    )
}

fn bulk_account_match(
    upload: &crate::domain::upload::Upload,
    account_filter: Option<uuid::Uuid>,
) -> bool {
    match account_filter {
        None => true,
        Some(account_id) => upload.youtube_account_id == account_id,
    }
}

fn bulk_template_match(
    upload: &crate::domain::upload::Upload,
    template: BulkTemplateSelector,
    account_filter: Option<uuid::Uuid>,
) -> bool {
    match template {
        BulkTemplateSelector::All => bulk_account_match(upload, account_filter),
        BulkTemplateSelector::None => {
            upload.template_id.is_none() && bulk_account_match(upload, account_filter)
        }
        BulkTemplateSelector::Guid(template_id) => upload.template_id == Some(template_id),
    }
}

fn bulk_status_match(upload: &crate::domain::upload::Upload, status: BulkStatusFilter) -> bool {
    match status {
        BulkStatusFilter::All => true,
        BulkStatusFilter::UplStatus(status) => upload.status == status,
    }
}

fn bulk_filter(
    upload: &crate::domain::upload::Upload,
    template: BulkTemplateSelector,
    status: BulkStatusFilter,
    account_filter: Option<uuid::Uuid>,
) -> bool {
    bulk_status_match(upload, status) && bulk_template_match(upload, template, account_filter)
}

pub fn bulk_delete_uploads_impl(
    state: &AppState,
    spec: BulkDeleteSpec,
) -> Result<Vec<uuid::Uuid>, String> {
    let (removed, removed_thumbnails) = with_graph_transaction(state, |graph| {
        // C# parity (UploadList.cs:292-295): removed uploads' stored
        // fallback thumbnails are deleted only when keep-last is off.
        let removed_thumbnails: Vec<String> = if spec.keep_last {
            Vec::new()
        } else {
            graph
                .upload_list_uploads()
                .iter()
                .filter(|upload| {
                    bulk_filter(upload, spec.template, spec.status, spec.account_filter)
                })
                .filter_map(|upload| upload.thumbnail_file_path.clone())
                .collect()
        };
        let removed = graph.delete_uploads(
            |upload| bulk_filter(upload, spec.template, spec.status, spec.account_filter),
            spec.keep_last,
        );
        Ok((removed, removed_thumbnails))
    })?;

    serialize_all_uploads(state)?;
    serialize_upload_list(state)?;
    serialize_template_list(state)?;
    for path in &removed_thumbnails {
        delete_image_best_effort(
            state,
            Some(path.as_str()),
            TemplateImageKind::FallbackThumbnail,
        );
    }
    Ok(removed)
}

#[tauri::command]
pub fn bulk_delete_uploads(
    state: tauri::State<AppState>,
    spec: BulkDeleteSpec,
) -> Result<Vec<uuid::Uuid>, String> {
    bulk_delete_uploads_impl(state.inner(), spec)
}

pub fn bulk_reset_status_impl(
    state: &AppState,
    spec: BulkResetStatusSpec,
) -> Result<Vec<uuid::Uuid>, String> {
    let reset = with_graph_transaction(state, |graph| {
        let mut matching: Vec<uuid::Uuid> = graph
            .upload_list_uploads()
            .iter()
            .filter(|upload| bulk_filter(upload, spec.template, spec.status, spec.account_filter))
            .map(|upload| upload.guid)
            .collect();
        matching.shrink_to_fit();
        let reset_to_status = spec.reset_to_status;
        let mut changed = Vec::new();
        for upload_guid in matching {
            let Some(index) = graph
                .uploads_all
                .iter()
                .position(|upload| upload.guid == upload_guid)
            else {
                continue;
            };
            let mut upload = graph.uploads_all[index].clone();
            let length = upload_file_length(&upload);
            if upload.verify_for_upload(length).is_err() {
                continue;
            }
            if reset_to_status == crate::domain::enums::UplStatus::Stopped
                && !upload
                    .resumable_session_uri
                    .as_deref()
                    .map(|uri| !uri.trim().is_empty())
                    .unwrap_or(false)
            {
                continue; // upload cannot be stopped if it hasn't been started
            }
            let now = now_wall_clock();
            upload
                .set_status_with_length(reset_to_status, now, length)
                .map_err(|error| error.to_string())?;
            graph.uploads_all[index] = upload;
            changed.push(upload_guid);
        }
        Ok(changed)
    })?;

    serialize_all_uploads(state)?;
    Ok(reset)
}

#[tauri::command]
pub fn bulk_reset_status(
    state: tauri::State<AppState>,
    spec: BulkResetStatusSpec,
) -> Result<Vec<uuid::Uuid>, String> {
    bulk_reset_status_impl(state.inner(), spec)
}

fn upload_has_no_resumable_session(upload: &crate::domain::upload::Upload) -> bool {
    upload
        .resumable_session_uri
        .as_deref()
        .map(|uri| uri.trim().is_empty())
        .unwrap_or(true)
}

pub fn bulk_reset_attributes_impl(
    state: &AppState,
    spec: BulkResetAttributesSpec,
) -> Result<Vec<uuid::Uuid>, String> {
    let reset = with_graph_transaction(state, |graph| {
        let matching: Vec<uuid::Uuid> = graph
            .upload_list_uploads()
            .iter()
            .filter(|upload| upload_has_no_resumable_session(upload))
            .filter(|upload| bulk_template_match(upload, spec.template, spec.account_filter))
            .map(|upload| upload.guid)
            .collect();
        let mut changed = Vec::new();

        // C# resetAttributes clears PublishAt for All/PublishAt first, so
        // earlier rescheduling does not block potential slots.
        if spec.attribute == UploadTemplateAttribute::All
            || spec.attribute == UploadTemplateAttribute::PublishAt
        {
            for upload_guid in &matching {
                if let Some(upload) = graph
                    .uploads_all
                    .iter_mut()
                    .find(|upload| upload.guid == *upload_guid)
                {
                    upload.publish_at = None;
                }
            }
        }

        let now = now_wall_clock();
        for upload_guid in matching {
            let Some(upload) = graph
                .uploads_all
                .iter()
                .find(|upload| upload.guid == upload_guid)
            else {
                continue;
            };
            // C# `Copy*FromTemplate` / `AutoSetPublishAtDateTime` no-op
            // when `upload.Template == null`. The matching + PublishAt
            // pre-clear stages still include template-less uploads for the
            // All/None selectors; no error is propagated and no id is
            // reported as reset.
            if upload.template_id.is_none() {
                continue;
            }
            apply_single_template_attribute(graph, upload_guid, spec.attribute, now)?;
            changed.push(upload_guid);
        }
        Ok(changed)
    })?;

    serialize_all_uploads(state)?;
    Ok(reset)
}

#[tauri::command]
pub fn bulk_reset_attributes(
    state: tauri::State<AppState>,
    spec: BulkResetAttributesSpec,
) -> Result<Vec<uuid::Uuid>, String> {
    bulk_reset_attributes_impl(state.inner(), spec)
}

fn template_account_filter_match(
    template: &crate::domain::template::Template,
    account_filter: Option<uuid::Uuid>,
) -> bool {
    match account_filter {
        None => true,
        Some(account_id) => template.youtube_account_id == account_id,
    }
}

fn set_start_date_on_schedule(
    schedule: &mut crate::domain::schedule::Schedule,
    start_date: NaiveDateTime,
    now: NaiveDateTime,
) {
    schedule.ignore_uploads_before = Some(now);
    schedule.start_date = start_date;
}

pub fn recalculate_publish_at_impl(
    state: &AppState,
    template_selector: BulkTemplateSelector,
    start_date: Option<NaiveDateTime>,
    account_filter: Option<uuid::Uuid>,
) -> Result<Vec<uuid::Uuid>, String> {
    let now = now_wall_clock();
    let changed = with_graph_transaction(state, |graph| match template_selector {
        BulkTemplateSelector::All => {
            if let Some(start_date) = start_date {
                for template in graph.templates.iter_mut() {
                    if !template_account_filter_match(template, account_filter) {
                        continue;
                    }
                    if let Some(schedule) = template.publish_at_schedule.as_mut() {
                        set_start_date_on_schedule(schedule, start_date, now);
                    }
                }
            }

            let matching_templates: Vec<uuid::Uuid> = graph
                .templates
                .iter()
                .map(|template| template.guid)
                .collect();
            let mut matching_uploads = Vec::new();
            for upload in graph.upload_list_uploads() {
                let Some(template_id) = upload.template_id else {
                    continue;
                };
                if !matching_templates.contains(&template_id) {
                    continue;
                }
                let Some(template) = graph.template_by_id(&template_id) else {
                    continue;
                };
                if !template.use_publish_at_schedule
                    || upload.status != crate::domain::enums::UplStatus::ReadyForUpload
                {
                    continue;
                }
                if !template_account_filter_match(template, account_filter) {
                    continue;
                }
                matching_uploads.push(upload.guid);
            }

            for upload_guid in &matching_uploads {
                if let Some(upload) = graph
                    .uploads_all
                    .iter_mut()
                    .find(|upload| upload.guid == *upload_guid)
                {
                    upload.publish_at = None;
                }
            }
            for upload_guid in matching_uploads.iter().copied() {
                apply_single_template_attribute(
                    graph,
                    upload_guid,
                    UploadTemplateAttribute::PublishAt,
                    now,
                )?;
            }
            Ok(matching_uploads)
        }
        BulkTemplateSelector::Guid(template_id) => {
            let template_pos = template_index(graph, template_id)?;
            if let Some(start_date) = start_date {
                if let Some(schedule) = graph.templates[template_pos].publish_at_schedule.as_mut() {
                    set_start_date_on_schedule(schedule, start_date, now);
                }
            }
            let matching_uploads: Vec<uuid::Uuid> =
                if graph.templates[template_pos].use_publish_at_schedule {
                    graph
                        .upload_list_uploads()
                        .iter()
                        .filter(|upload| upload.template_id == Some(template_id))
                        .filter(|upload| {
                            upload.status == crate::domain::enums::UplStatus::ReadyForUpload
                        })
                        .map(|upload| upload.guid)
                        .collect()
                } else {
                    Vec::new()
                };
            for upload_guid in &matching_uploads {
                if let Some(upload) = graph
                    .uploads_all
                    .iter_mut()
                    .find(|upload| upload.guid == *upload_guid)
                {
                    upload.publish_at = None;
                }
            }
            for upload_guid in matching_uploads.iter().copied() {
                apply_single_template_attribute(
                    graph,
                    upload_guid,
                    UploadTemplateAttribute::PublishAt,
                    now,
                )?;
            }
            Ok(matching_uploads)
        }
        BulkTemplateSelector::None => Ok(Vec::new()),
    })?;

    serialize_all_uploads(state)?;
    serialize_template_list(state)?;
    Ok(changed)
}

/// Tauri `recalculate_publish_at`. `account_filter` mirrors C#
/// `youtubeAccountForFiltering`; `None` = dummy `All`. (The printed Task
/// 3 signature names `template_selector` + `start_date`; this command
/// preserves those two required parameters and exposes C#'s account filter
/// as an optional third parameter.)
#[tauri::command]
pub fn recalculate_publish_at(
    state: tauri::State<AppState>,
    template_selector: BulkTemplateSelector,
    start_date: Option<NaiveDateTime>,
    account_filter: Option<uuid::Uuid>,
) -> Result<Vec<uuid::Uuid>, String> {
    recalculate_publish_at_impl(state.inner(), template_selector, start_date, account_filter)
}

fn copy_image_to_storage_folder(
    image_file_path: Option<&str>,
    storage_folder: &std::path::Path,
) -> Result<Option<String>, String> {
    let Some(image_file_path) = image_file_path.filter(|path| !path.trim().is_empty()) else {
        return Ok(None);
    };
    let source_path = std::path::PathBuf::from(image_file_path);
    let source_folder = source_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""));
    let source_folder_full =
        std::path::absolute(source_folder).unwrap_or_else(|_| source_folder.to_path_buf());
    let storage_full =
        std::path::absolute(storage_folder).unwrap_or_else(|_| storage_folder.to_path_buf());
    if full_path_lower(&source_folder_full) == full_path_lower(&storage_full) {
        return Ok(Some(image_file_path.to_string()));
    }

    let file_name = source_path
        .file_name()
        .ok_or_else(|| format!("image path {image_file_path:?} has no file name"))?
        .to_os_string();
    let source_extension = source_path
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default();
    let source_stem = source_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    std::fs::create_dir_all(storage_folder).map_err(|error| error.to_string())?;
    let target_file_path = storage_folder.join(&file_name);
    let target_file_path = if target_file_path.exists() {
        find_file_name_appendix(storage_folder, &source_stem, &source_extension, 2)
    } else {
        target_file_path
    };
    std::fs::copy(&source_path, &target_file_path).map_err(|error| error.to_string())?;
    Ok(Some(target_file_path.to_string_lossy().into_owned()))
}

fn find_file_name_appendix(
    storage_folder: &std::path::Path,
    file_stem: &str,
    extension: &str,
    appendix: u32,
) -> std::path::PathBuf {
    let extension_with_dot = if extension.is_empty() {
        String::new()
    } else {
        format!(".{extension}")
    };
    let candidate = storage_folder.join(format!("{file_stem}{appendix}{extension_with_dot}"));
    if candidate.exists() {
        find_file_name_appendix(storage_folder, file_stem, extension, appendix + 1)
    } else {
        candidate
    }
}

fn full_path_lower(path: &std::path::Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut text = absolute.to_string_lossy().to_lowercase();
    while text.ends_with('\\') || text.ends_with('/') {
        text.pop();
    }
    text
}

fn same_file_path(left: &std::path::Path, right: &std::path::Path) -> bool {
    full_path_lower(left) == full_path_lower(right)
}

fn template_image_storage_dir(state: &AppState, kind: TemplateImageKind) -> std::path::PathBuf {
    let folder = match kind {
        TemplateImageKind::Banner => "TemplateImages",
        TemplateImageKind::FallbackThumbnail => "FallbackThumbnailImages",
    };
    state.store.paths().dir.join(folder)
}

fn image_kind_field(
    template: &crate::domain::template::Template,
    kind: TemplateImageKind,
) -> Option<&String> {
    match kind {
        TemplateImageKind::Banner => template.image_file_path.as_ref(),
        TemplateImageKind::FallbackThumbnail => template.thumbnail_fallback_file_path.as_ref(),
    }
}

fn image_kind_field_mut(
    template: &mut crate::domain::template::Template,
    kind: TemplateImageKind,
) -> &mut Option<String> {
    match kind {
        TemplateImageKind::Banner => &mut template.image_file_path,
        TemplateImageKind::FallbackThumbnail => &mut template.thumbnail_fallback_file_path,
    }
}

/// Best-effort post-commit image deletion (final-review #9/#40):
/// failures are traced and swallowed — a committed mutation must
/// never report `Err` because thumbnail cleanup hit a locked or
/// missing file. The refcount guard in `delete_image_if_possible`
/// keeps files still referenced by any template/upload.
fn delete_image_best_effort(
    state: &AppState,
    image_file_path: Option<&str>,
    kind: TemplateImageKind,
) {
    if let Err(error) = delete_image_if_possible(state, image_file_path, kind) {
        state.tracer.trace(&format!(
            "best-effort delete of stored image {image_file_path:?} failed: {error}"
        ));
    }
}

/// Deletes a just-copied storage image orphaned by a rolled-back
/// transaction, best-effort (final-review #9 copy-orphan half).
/// No-op when the copy reused the source path in place (source
/// already in the storage folder): that file is pre-existing, not
/// an orphan created by this command.
fn delete_copied_orphan_best_effort(
    state: &AppState,
    source: Option<&str>,
    copied: Option<&str>,
) {
    let Some(copied) = copied.filter(|path| !path.trim().is_empty()) else {
        return;
    };
    if let Some(source) = source.filter(|path| !path.trim().is_empty()) {
        if same_file_path(std::path::Path::new(source), std::path::Path::new(copied)) {
            return;
        }
    }
    if let Err(error) = std::fs::remove_file(copied) {
        if error.kind() != std::io::ErrorKind::NotFound {
            state.tracer.trace(&format!(
                "best-effort delete of orphaned copied image {copied:?} failed: {error}"
            ));
        }
    }
}

fn delete_image_if_possible(
    state: &AppState,
    image_file_path: Option<&str>,
    kind: TemplateImageKind,
) -> Result<(), String> {
    let Some(image_file_path) = image_file_path.filter(|path| !path.trim().is_empty()) else {
        return Ok(());
    };
    let image_path = std::path::PathBuf::from(image_file_path);
    let Some(image_folder) = image_path.parent() else {
        return Ok(());
    };
    let storage_folder = template_image_storage_dir(state, kind);
    if full_path_lower(image_folder) != full_path_lower(&storage_folder) {
        return Ok(());
    }

    let graph = state.store.graph_snapshot();
    let template_references = graph.templates.iter().any(|template| {
        image_kind_field(template, kind)
            .map(|candidate| same_file_path(std::path::Path::new(candidate), &image_path))
            .unwrap_or(false)
    });
    let upload_references = graph.uploads_all.iter().any(|upload| {
        upload
            .thumbnail_file_path
            .as_deref()
            .map(|candidate| same_file_path(std::path::Path::new(candidate), &image_path))
            .unwrap_or(false)
    });
    if !template_references && !upload_references && image_path.is_file() {
        std::fs::remove_file(&image_path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn set_template_image_impl(
    state: &AppState,
    guid: uuid::Uuid,
    path: Option<String>,
    kind: TemplateImageKind,
) -> Result<TemplateView, String> {
    let now = now_wall_clock();
    let storage_folder = template_image_storage_dir(state, kind);
    let old_path = {
        let graph = state.store.graph_snapshot();
        let template_pos = template_index(&graph, guid)?;
        image_kind_field(&graph.templates[template_pos], kind).cloned()
    };

    let source_path = path.clone();
    let new_path = match path.as_deref().filter(|path| !path.trim().is_empty()) {
        Some(path) => copy_image_to_storage_folder(Some(path), &storage_folder)?,
        None => None,
    };

    let view = match with_graph_transaction(state, |graph| {
        let template_pos = template_index(graph, guid)?;
        *image_kind_field_mut(&mut graph.templates[template_pos], kind) = new_path.clone();
        graph.templates[template_pos].last_modified = now;
        Ok(TemplateView::from_template(&graph.templates[template_pos]))
    }) {
        Ok(view) => view,
        Err(error) => {
            // Rolled back: a freshly copied image is now an orphan.
            delete_copied_orphan_best_effort(
                state,
                source_path.as_deref(),
                new_path.as_deref(),
            );
            return Err(error);
        }
    };

    schedule_template_list(state);
    delete_image_best_effort(state, old_path.as_deref(), kind);
    Ok(view)
}

#[tauri::command]
pub fn set_template_image(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    path: Option<String>,
    kind: TemplateImageKind,
) -> Result<TemplateView, String> {
    set_template_image_impl(state.inner(), guid, path, kind)
}

fn automation_settings_from_view(
    view: &crate::dto::AutomationSettingsView,
) -> crate::domain::automation_settings::AutomationSettings {
    crate::domain::automation_settings::AutomationSettings {
        add_new_files_automatically: view.add_new_files_automatically,
        file_filter: view.file_filter.clone(),
        deviating_folder_path: view.deviating_folder_path.clone(),
        add_with_status: view.add_with_status,
        start_uploading_after_add: view.start_uploading_after_add,
        execute_after_each_path: view.execute_after_each_path.clone(),
        execute_after_template_path: view.execute_after_template_path.clone(),
        execute_after_all_path: view.execute_after_all_path.clone(),
    }
}

pub fn create_template_impl(
    state: &AppState,
    input: CreateTemplateInput,
) -> Result<TemplateView, String> {
    if input.name.trim().is_empty() {
        return Err("Template name must not be null or empty.".to_string());
    }
    let graph = state.store.graph_snapshot();
    if graph.account_by_id(&input.youtube_account_id).is_none() {
        return Err(format!(
            "YouTube account {} not found",
            input.youtube_account_id
        ));
    }

    let now = now_wall_clock();
    let template_image_dir = state.store.paths().dir.join("TemplateImages");
    let source_image_path = input.image_file_path.clone();
    let image_file_path =
        copy_image_to_storage_folder(input.image_file_path.as_deref(), &template_image_dir)?;
    let copied_image_path = image_file_path.clone();

    let template = crate::domain::template::Template {
        guid: uuid::Uuid::new_v4(),
        created: now,
        last_modified: now,
        name: input.name,
        title: None,
        description: None,
        tags: Vec::new(),
        visibility: crate::domain::enums::Visibility::Private,
        upload_ids: Vec::new(),
        image_file_path,
        template_mode: input.template_mode,
        root_folder_path: input.root_folder_path,
        part_of_file_name: input.part_of_file_name,
        thumbnail_folder_path: None,
        thumbnail_fallback_file_path: None,
        is_default: false,
        placeholder_folder_path: None,
        playlist_id: None,
        use_publish_at_schedule: false,
        publish_at_schedule: None,
        set_playlist_after_publication: false,
        video_language: None,
        description_language: None,
        category_id: None,
        youtube_account_id: input.youtube_account_id,
        enable_automation: false,
        automation_settings: None,
    };
    let view = TemplateView::from_template(&template);
    let result_view = match with_graph_transaction(state, |graph| {
        graph.templates.push(template);
        Ok(view.clone())
    }) {
        Ok(view) => view,
        Err(error) => {
            // Rolled back: a freshly copied image is now an orphan.
            delete_copied_orphan_best_effort(
                state,
                source_image_path.as_deref(),
                copied_image_path.as_deref(),
            );
            return Err(error);
        }
    };
    serialize_template_list(state)?;
    resync_watcher_from_graph(state);
    Ok(result_view)
}

#[tauri::command]
pub fn create_template(
    state: tauri::State<AppState>,
    input: CreateTemplateInput,
) -> Result<TemplateView, String> {
    create_template_impl(state.inner(), input)
}

pub fn update_template_impl(
    state: &AppState,
    guid: uuid::Uuid,
    patch: TemplatePatch,
) -> Result<TemplateView, String> {
    let now = now_wall_clock();
    let view = with_graph_transaction(state, |graph| {
        let template_pos = template_index(graph, guid)?;
        // Phase 5b §4.3: a schedule replacement (Some(Some(..))) is
        // structurally validated before any graph mutation (including
        // last-modified stamps); absent/null patches skip validation
        // (null clear remains allowed). On error the transaction leaves
        // the graph untouched and the save queue is not scheduled.
        if let Some(Some(schedule)) = &patch.publish_at_schedule {
            schedule
                .validate_structure()
                .map_err(|error| error.to_string())?;
        }
        let mut template = graph.templates[template_pos].clone();

        if let Some(name) = patch.name {
            if name.trim().is_empty() {
                return Err("Template name must not be null or empty.".to_string());
            }
            template.name = name;
        }
        if let Some(title) = patch.title {
            template.title = title;
        }
        if let Some(description) = patch.description {
            template.description = description;
        }
        if let Some(tags) = patch.tags {
            template.tags = tags;
        }
        if let Some(template_mode) = patch.template_mode {
            template.template_mode = template_mode;
        }
        if let Some(root_folder_path) = patch.root_folder_path {
            template.root_folder_path = root_folder_path;
        }
        if let Some(part_of_file_name) = patch.part_of_file_name {
            template.part_of_file_name = part_of_file_name;
        }
        if let Some(thumbnail_folder_path) = patch.thumbnail_folder_path {
            template.thumbnail_folder_path = thumbnail_folder_path;
        }
        if let Some(placeholder_folder_path) = patch.placeholder_folder_path {
            template.placeholder_folder_path = placeholder_folder_path;
        }
        if let Some(playlist_id) = patch.playlist_id {
            template.playlist_id = playlist_id;
        }
        if let Some(set_playlist_after_publication) = patch.set_playlist_after_publication {
            template.set_playlist_after_publication = set_playlist_after_publication;
        }
        if let Some(video_language) = patch.video_language {
            template.video_language = video_language;
        }
        if let Some(description_language) = patch.description_language {
            template.description_language = description_language;
        }
        if let Some(category_id) = patch.category_id {
            template.category_id = category_id;
        }
        if let Some(schedule) = patch.publish_at_schedule {
            template.publish_at_schedule = schedule;
        }
        if let Some(enable_automation) = patch.enable_automation {
            template.enable_automation = enable_automation;
        }
        if let Some(automation_settings) = patch.automation_settings {
            template.automation_settings = automation_settings
                .as_ref()
                .map(automation_settings_from_view);
        }
        if template.enable_automation && template.automation_settings.is_none() {
            template.automation_settings =
                Some(crate::domain::automation_settings::AutomationSettings::default());
        }

        // C# `SelectedVisibility`: leaving Private with a schedule active
        // disables `UsePublishAtSchedule`; the schedule value itself is kept.
        if let Some(visibility) = patch.visibility {
            if visibility != crate::domain::enums::Visibility::Private
                && template.visibility == crate::domain::enums::Visibility::Private
                && template.use_publish_at_schedule
            {
                template.use_publish_at_schedule = false;
            }
            template.visibility = visibility;
        }
        // C# `UsePublishAtSchedule`: enabling forces Private, creates a
        // schedule when absent; `PublishAtSchedule` presence is the interlock.
        if let Some(use_publish_at_schedule) = patch.use_publish_at_schedule {
            if use_publish_at_schedule && !template.use_publish_at_schedule {
                if template.visibility != crate::domain::enums::Visibility::Private {
                    template.visibility = crate::domain::enums::Visibility::Private;
                }
                if template.publish_at_schedule.is_none() {
                    template.publish_at_schedule =
                        Some(crate::domain::schedule::Schedule::new(now));
                }
            }
            template.use_publish_at_schedule = use_publish_at_schedule;
        }
        if template.use_publish_at_schedule && template.publish_at_schedule.is_none() {
            template.publish_at_schedule = Some(crate::domain::schedule::Schedule::new(now));
        }

        if patch.is_default == Some(true) {
            for other in graph.templates.iter_mut() {
                if other.guid != guid {
                    other.is_default = false;
                }
            }
        }
        // We cloned `template`; apply scalar `is_default`, then write back.
        let template_pos = template_index(graph, guid)?;
        let mut write_back = template;
        if let Some(is_default) = patch.is_default {
            write_back.is_default = is_default;
        }
        write_back.last_modified = now;
        graph.templates[template_pos] = write_back.clone();
        Ok(TemplateView::from_template(&write_back))
    })?;

    schedule_template_list(state);
    resync_watcher_from_graph(state);
    Ok(view)
}

#[tauri::command]
pub fn update_template(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    patch: TemplatePatch,
) -> Result<TemplateView, String> {
    update_template_impl(state.inner(), guid, patch)
}

pub fn copy_template_impl(
    state: &AppState,
    guid: uuid::Uuid,
    name: Option<String>,
) -> Result<TemplateView, String> {
    let now = now_wall_clock();
    let original = {
        let graph = state.store.graph_snapshot();
        let template_pos = template_index(&graph, guid)?;
        graph.templates[template_pos].clone()
    };
    // C# `CopyTemplateViewModel`: the dialog name wins; the default
    // `Copy of …` naming stays for callers that omit it. Same rule as
    // `create_template` (trimmed emptiness is rejected, the value is
    // stored as given).
    let name = match name {
        Some(name) => {
            if name.trim().is_empty() {
                return Err("Template name must not be null or empty.".to_string());
            }
            name
        }
        None => format!("Copy of {}", original.name),
    };
    let template_image_dir = state.store.paths().dir.join("TemplateImages");
    let source_image_path = original.image_file_path.clone();
    let image_file_path =
        copy_image_to_storage_folder(original.image_file_path.as_deref(), &template_image_dir)?;
    let copied_image_path = image_file_path.clone();

    let copied = crate::domain::template::Template {
        guid: uuid::Uuid::new_v4(),
        created: now,
        last_modified: now,
        name,
        title: original.title.clone(),
        description: original.description.clone(),
        tags: original.tags.clone(),
        visibility: original.visibility,
        upload_ids: Vec::new(),
        image_file_path,
        template_mode: original.template_mode,
        root_folder_path: original.root_folder_path.clone(),
        part_of_file_name: original.part_of_file_name.clone(),
        thumbnail_folder_path: original.thumbnail_folder_path.clone(),
        thumbnail_fallback_file_path: original.thumbnail_fallback_file_path.clone(),
        is_default: false,
        placeholder_folder_path: original.placeholder_folder_path.clone(),
        playlist_id: original.playlist_id.clone(),
        use_publish_at_schedule: original.use_publish_at_schedule,
        publish_at_schedule: original.publish_at_schedule.clone(),
        set_playlist_after_publication: original.set_playlist_after_publication,
        video_language: original.video_language.clone(),
        description_language: original.description_language.clone(),
        category_id: original.category_id,
        youtube_account_id: original.youtube_account_id,
        enable_automation: original.enable_automation,
        automation_settings: original.automation_settings.clone(),
    };
    let view = TemplateView::from_template(&copied);
    let result = match with_graph_transaction(state, |graph| {
        graph.templates.push(copied);
        Ok(view.clone())
    }) {
        Ok(view) => view,
        Err(error) => {
            // Rolled back: a freshly copied banner is now an orphan
            // (an in-storage source path is reused in place and kept).
            delete_copied_orphan_best_effort(
                state,
                source_image_path.as_deref(),
                copied_image_path.as_deref(),
            );
            return Err(error);
        }
    };
    serialize_template_list(state)?;
    resync_watcher_from_graph(state);
    Ok(result)
}

#[tauri::command]
pub fn copy_template(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    name: Option<String>,
) -> Result<TemplateView, String> {
    copy_template_impl(state.inner(), guid, name)
}

pub fn delete_template_impl(state: &AppState, guid: uuid::Uuid) -> Result<(), String> {
    let (old_banner, old_fallback) = with_graph_transaction(state, |graph| {
        let template_pos = template_index(graph, guid)?;
        let old_banner = graph.templates[template_pos].image_file_path.clone();
        let old_fallback = graph.templates[template_pos]
            .thumbnail_fallback_file_path
            .clone();
        graph.templates.remove(template_pos);
        for upload in graph.uploads_all.iter_mut() {
            if upload.template_id == Some(guid) {
                upload.template_id = None;
                upload.last_modified = now_wall_clock();
            }
        }

        // Rebuild pool invariants as `ContentStore::resync_upload_pool`
        // would: keep upload-list entries + uploads referenced by any
        // remaining template; drop template-only unreferenced uploads.
        let list_guids: std::collections::HashSet<uuid::Uuid> =
            graph.upload_list_order.iter().copied().collect();
        let referenced: std::collections::HashSet<uuid::Uuid> = graph
            .templates
            .iter()
            .flat_map(|template| template.upload_ids.iter().copied())
            .collect();
        graph.uploads_all.retain(|upload| {
            list_guids.contains(&upload.guid) || referenced.contains(&upload.guid)
        });

        Ok((old_banner, old_fallback))
    })?;

    serialize_all_uploads(state)?;
    serialize_template_list(state)?;
    delete_image_best_effort(state, old_banner.as_deref(), TemplateImageKind::Banner);
    delete_image_best_effort(
        state,
        old_fallback.as_deref(),
        TemplateImageKind::FallbackThumbnail,
    );
    resync_watcher_from_graph(state);
    Ok(())
}

#[tauri::command]
pub fn delete_template(state: tauri::State<AppState>, guid: uuid::Uuid) -> Result<(), String> {
    delete_template_impl(state.inner(), guid)
}

pub fn set_template_account_impl(
    state: &AppState,
    guid: uuid::Uuid,
    account_id: uuid::Uuid,
) -> Result<TemplateView, String> {
    let now = now_wall_clock();
    let view = with_graph_transaction(state, |graph| {
        if graph.account_by_id(&account_id).is_none() {
            return Err(format!("YouTube account {account_id} not found"));
        }
        let template_pos = template_index(graph, guid)?;
        let account_changed = graph.templates[template_pos].youtube_account_id != account_id;
        if account_changed {
            let referenced: Vec<uuid::Uuid> = graph.templates[template_pos].upload_ids.clone();
            for upload in graph.uploads_all.iter_mut() {
                if upload.template_id == Some(guid) || referenced.contains(&upload.guid) {
                    upload.template_id = None;
                    upload.last_modified = now;
                }
            }
            graph.templates[template_pos].upload_ids.clear();
        }
        graph.templates[template_pos].youtube_account_id = account_id;
        graph.templates[template_pos].last_modified = now;
        Ok(TemplateView::from_template(&graph.templates[template_pos]))
    })?;

    serialize_template_list(state)?;
    serialize_all_uploads(state)?;
    Ok(view)
}

#[tauri::command]
pub fn set_template_account(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    account_id: uuid::Uuid,
) -> Result<TemplateView, String> {
    set_template_account_impl(state.inner(), guid, account_id)
}

pub fn get_template_finished_uploads_impl(
    state: &AppState,
    guid: uuid::Uuid,
) -> Result<Vec<TemplateFinishedUploadView>, String> {
    let graph = state.store.graph_snapshot();
    let template_pos = template_index(&graph, guid)?;
    let template = &graph.templates[template_pos];
    Ok(template
        .upload_ids
        .iter()
        .filter_map(|upload_id| graph.upload_by_id(upload_id))
        .filter(|upload| upload.status == crate::domain::enums::UplStatus::Finished)
        .map(|upload| TemplateFinishedUploadView {
            video_id: upload.video_id.clone(),
            title: upload.title.clone(),
            exists_on_youtube: !upload.not_exists_on_youtube,
        })
        .collect())
}

#[tauri::command]
pub fn get_template_finished_uploads(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
) -> Result<Vec<TemplateFinishedUploadView>, String> {
    get_template_finished_uploads_impl(state.inner(), guid)
}

// ---------------------------------------------------------------------------
// Schedule overview (Phase 5a Task 2)
// ---------------------------------------------------------------------------

/// The fixed 22-color palette of C# `DisplayScheduleControlViewModel`
/// (`VidUp.UI/ViewModels/DisplayScheduleControlViewModel.cs:20-43`),
/// transcribed verbatim as `(R, G, B)` triples in the same order.
const SCHEDULE_OVERVIEW_PALETTE: [(u8, u8, u8); 22] = [
    (230, 25, 75),
    (60, 180, 75),
    (255, 225, 25),
    (0, 130, 200),
    (245, 130, 48),
    (145, 30, 180),
    (70, 240, 240),
    (240, 50, 230),
    (210, 245, 60),
    (250, 190, 212),
    (0, 128, 128),
    (220, 190, 255),
    (170, 110, 40),
    (255, 250, 200),
    (128, 0, 0),
    (170, 255, 195),
    (128, 128, 0),
    (255, 215, 180),
    (0, 0, 128),
    (128, 128, 128),
    (255, 255, 255),
    (0, 0, 0),
];

fn schedule_overview_color_hex((red, green, blue): (u8, u8, u8)) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// Deterministic overflow color for templates beyond the 22-color
/// palette. Deliberate deviation from C#: `DisplayScheduleControlViewModel`
/// uses a fresh random RGB per template (`:83`), so a template's color
/// changes every time the dialog opens; here the color is a pure
/// function of the template GUID instead (design §4.3).
///
/// Algorithm: FNV-1a 32-bit hash over the 16 bytes of `guid.as_bytes()`
/// (offset basis `0x811C9DC5`, prime `0x01000193`, wrapping multiply);
/// R, G, B are hash bytes 0, 1, 2 (low-to-high). The same GUID always
/// yields the same color.
fn schedule_overview_overflow_color(guid: &Uuid) -> String {
    let mut hash: u32 = 0x811C_9DC5;
    for byte in guid.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!(
        "#{:02X}{:02X}{:02X}",
        hash & 0xFF,
        (hash >> 8) & 0xFF,
        (hash >> 16) & 0xFF
    )
}

/// This month's publish-schedule projection, mirroring C#
/// `DisplayScheduleControlViewModel`'s constructor
/// (`VidUp.UI/ViewModels/DisplayScheduleControlViewModel.cs:64-230`):
///
/// - target month is the month of `now` (no navigation, as in C#);
/// - templates are visited in graph order, filtered to
///   `use_publish_at_schedule && publish_at_schedule.is_some()` and, when
///   `account_filter` is `Some`, to that account (C# ribbon:
///   `TemplateRibbonViewModel.cs:264-265`, "All" = no filter);
/// - per template, `get_next_date_time(prev, true, now)` is iterated
///   from month-start − 1 minute while the result stays in-month
///   (`SpecificDate` stops after its single in-month entry, as in C#
///   `:117-120`; the Rust engine returns the same date on repeated
///   calls, so the explicit stop is what prevents duplicates);
/// - palette colors are assigned in iteration order to templates with
///   at least one in-month event only (C# `colorIndex` increments solely
///   on `dateadded`, `:128-144`); beyond 22, the deterministic
///   GUID-derived overflow color is used instead of C#'s random RGB;
/// - weeks are Monday-first with `day: None` filler cells.
///
/// Read-only: takes a graph snapshot, mutates and writes nothing. A
/// schedule whose engine computation errors (the Rust port raises where
/// C# throws, e.g. a missing advanced day-times entry) propagates as
/// `Err`; no partial month is returned.
pub fn get_schedule_overview_impl(
    state: &AppState,
    account_filter: Option<Uuid>,
    now: NaiveDateTime,
) -> Result<ScheduleOverviewView, String> {
    let graph = state.store.graph_snapshot();
    let (year, month) = (now.year(), now.month());
    let month_first = NaiveDate::from_ymd_opt(year, month, 1)
        .expect("first of the current month is a valid date");
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next_month_first = NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .expect("first of next month is a valid date");
    let days_in_month = (next_month_first - month_first).num_days();

    let mut entries_by_day: Vec<Vec<ScheduleEntryView>> =
        vec![Vec::new(); usize::try_from(days_in_month).expect("days in month fits")];
    let mut legend: Vec<ScheduleLegendView> = Vec::new();

    for template in &graph.templates {
        if !template.use_publish_at_schedule {
            continue;
        }
        let Some(schedule) = &template.publish_at_schedule else {
            continue;
        };
        if let Some(account_id) = account_filter
            && template.youtube_account_id != account_id
        {
            continue;
        }

        // Collect this template's in-month slots first: the palette slot
        // (and legend row) is consumed only when the template actually
        // contributes an event (C# `dateadded`/`colorIndex`, :128-144).
        let mut slots: Vec<NaiveDateTime> = Vec::new();
        let mut after = month_first
            .and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time")
            - chrono::Duration::minutes(1);
        // The generous bound only guards against a non-advancing engine
        // result; a real schedule yields at most 93 slots in a month
        // (daily frequency 1 with 3 advanced times per day).
        for _ in 0..1024 {
            let next = schedule
                .get_next_date_time(after, true, now)
                .map_err(|error| error.to_string())?;
            if next.year() != year || next.month() != month {
                break;
            }
            if next <= after {
                break;
            }
            slots.push(next);
            if schedule.schedule_frequency == ScheduleFrequency::SpecificDate {
                break;
            }
            after = next;
        }
        if slots.is_empty() {
            continue;
        }

        let color = match SCHEDULE_OVERVIEW_PALETTE.get(legend.len()) {
            Some(rgb) => schedule_overview_color_hex(*rgb),
            None => schedule_overview_overflow_color(&template.guid),
        };
        legend.push(ScheduleLegendView {
            template_name: template.name.clone(),
            color: color.clone(),
        });
        for slot in slots {
            let day_index = (slot.day() - 1) as usize;
            entries_by_day[day_index].push(ScheduleEntryView {
                time: slot.format("%H:%M").to_string(),
                template_name: template.name.clone(),
                color: color.clone(),
            });
        }
    }

    for day_entries in &mut entries_by_day {
        // C# sorts by time of day (:191-205); template name is the stable
        // secondary key for equal times (documented choice).
        day_entries.sort_by(|first, second| {
            first
                .time
                .cmp(&second.time)
                .then_with(|| first.template_name.cmp(&second.template_name))
        });
    }

    let leading_dummies = month_first.weekday().num_days_from_monday() as usize;
    let mut cells: Vec<ScheduleDayView> = Vec::new();
    for _ in 0..leading_dummies {
        cells.push(ScheduleDayView {
            day: None,
            entries: Vec::new(),
        });
    }
    for (index, entries) in entries_by_day.into_iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let day = (index + 1) as i32;
        cells.push(ScheduleDayView {
            day: Some(day),
            entries,
        });
    }
    while !cells.len().is_multiple_of(7) {
        cells.push(ScheduleDayView {
            day: None,
            entries: Vec::new(),
        });
    }
    let weeks: Vec<ScheduleWeekView> = cells
        .chunks(7)
        .map(|chunk| ScheduleWeekView {
            days: chunk.to_vec(),
        })
        .collect();

    Ok(ScheduleOverviewView {
        month_label: now.format("%B %Y").to_string(),
        weeks,
        legend,
    })
}

/// `get_schedule_overview` command: this month's schedule projection
/// for the account-filtered templates (`None` = all accounts).
#[tauri::command]
pub fn get_schedule_overview(
    state: tauri::State<AppState>,
    account_filter: Option<Uuid>,
) -> Result<ScheduleOverviewView, String> {
    get_schedule_overview_impl(state.inner(), account_filter, now_wall_clock())
}

pub fn update_playlist_title_impl(
    state: &AppState,
    id: String,
    title: String,
) -> Result<PlaylistView, String> {
    let now = now_wall_clock();
    let view = with_graph_transaction(state, |graph| {
        let playlist = graph
            .playlists
            .iter_mut()
            .find(|playlist| playlist.playlist_id == id)
            .ok_or_else(|| format!("playlist {id} not found"))?;
        playlist.title = title;
        playlist.last_modified = now;
        Ok(PlaylistView::from_playlist(playlist))
    })?;
    serialize_playlist_list(state)?;
    Ok(view)
}

#[tauri::command]
pub fn update_playlist_title(
    state: tauri::State<AppState>,
    id: String,
    title: String,
) -> Result<PlaylistView, String> {
    update_playlist_title_impl(state.inner(), id, title)
}

pub fn delete_playlist_impl(state: &AppState, id: String) -> Result<(), String> {
    let now = now_wall_clock();
    let removed = with_graph_transaction(state, |graph| {
        let before = graph.playlists.len();
        graph
            .playlists
            .retain(|playlist| playlist.playlist_id != id);
        if graph.playlists.len() == before {
            return Err(format!("playlist {id} not found"));
        }
        for upload in graph.uploads_all.iter_mut() {
            if upload.playlist_id.as_deref() == Some(id.as_str()) {
                upload.playlist_id = None;
                upload.last_modified = now;
            }
        }
        for template in graph.templates.iter_mut() {
            if template.playlist_id.as_deref() == Some(id.as_str()) {
                template.playlist_id = None;
                template.last_modified = now;
            }
        }
        Ok(())
    })?;
    let _ = removed;
    serialize_all_uploads(state)?;
    serialize_template_list(state)?;
    serialize_playlist_list(state)?;
    Ok(())
}

#[tauri::command]
pub fn delete_playlist(state: tauri::State<AppState>, id: String) -> Result<(), String> {
    delete_playlist_impl(state.inner(), id)
}

pub async fn fetch_youtube_playlists_impl(
    state: &AppState,
    account_id: uuid::Uuid,
) -> Result<FetchYoutubePlaylistsView, String> {
    let (refresh_token, credentials, use_custom_youtube_api_credentials) = {
        let graph = state.store.graph_snapshot();
        let account = graph
            .account_by_id(&account_id)
            .ok_or_else(|| format!("YouTube account {account_id} not found"))?
            .clone();
        let settings = state.store.settings_snapshot();
        let snapshot = crate::youtube::credentials::CredentialSnapshot::from_settings(&settings);
        let credentials = crate::youtube::credentials::resolve_credentials(&snapshot);
        let refresh_token = account
            .active_refresh_token(use_custom_youtube_api_credentials(
                settings.use_custom_youtube_api_credentials,
            ))
            .map(str::to_string);
        (
            refresh_token,
            credentials,
            settings.use_custom_youtube_api_credentials,
        )
    };
    let _ = use_custom_youtube_api_credentials;

    let outcome = crate::youtube::playlists::get_playlists(
        state.token_service.as_ref(),
        account_id,
        refresh_token.as_deref(),
        (credentials.0.as_str(), credentials.1.as_str()),
        tokio_util::sync::CancellationToken::new(),
    )
    .await
    .map_err(|error| error.to_string())?;

    Ok(FetchYoutubePlaylistsView {
        playlists: outcome
            .playlists
            .into_iter()
            .map(|playlist| PlaylistView {
                id: playlist.id,
                title: playlist.title,
                account_id,
            })
            .collect(),
        status_information: outcome
            .status_information
            .as_ref()
            .map(crate::dto::StatusInformationView::from_status_information),
    })
}

fn use_custom_youtube_api_credentials(value: bool) -> bool {
    value
}

#[tauri::command]
pub async fn fetch_youtube_playlists(
    state: tauri::State<'_, AppState>,
    account_id: uuid::Uuid,
) -> Result<FetchYoutubePlaylistsView, String> {
    fetch_youtube_playlists_impl(state.inner(), account_id).await
}

fn add_playlists_from_fetched_impl(
    state: &AppState,
    account_id: uuid::Uuid,
    ids: Vec<String>,
    fetched: Vec<PlaylistView>,
    now: NaiveDateTime,
) -> Result<Vec<PlaylistView>, String> {
    // Confirm account exists (fetch normally already did).
    {
        let graph = state.store.graph_snapshot();
        if graph.account_by_id(&account_id).is_none() {
            return Err(format!("YouTube account {account_id} not found"));
        }
    }

    let mut added = Vec::new();
    with_graph_transaction(state, |graph| {
        let mut requested_seen = std::collections::HashSet::new();
        for id in ids {
            if !requested_seen.insert(id.clone()) {
                continue;
            }
            if graph.playlists.iter().any(|playlist| {
                playlist.playlist_id == id && playlist.youtube_account_id == account_id
            }) {
                continue;
            }
            let fetched_playlist = fetched
                .iter()
                .find(|playlist| playlist.id == id)
                .ok_or_else(|| format!("playlist id {id} was not returned by YouTube"))?;
            let playlist = crate::domain::playlist::Playlist {
                playlist_id: id,
                title: fetched_playlist.title.clone(),
                created: now,
                last_modified: now,
                not_exists_on_youtube: false,
                youtube_account_id: account_id,
            };
            added.push(PlaylistView::from_playlist(&playlist));
            graph.playlists.push(playlist);
        }
        Ok(())
    })?;

    serialize_playlist_list(state)?;
    Ok(added)
}

pub async fn add_playlists_impl(
    state: &AppState,
    account_id: uuid::Uuid,
    ids: Vec<String>,
) -> Result<Vec<PlaylistView>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let fetched = fetch_youtube_playlists_impl(state, account_id)
        .await?
        .playlists;
    let now = now_wall_clock();
    add_playlists_from_fetched_impl(state, account_id, ids, fetched, now)
}

#[tauri::command]
pub async fn add_playlists(
    state: tauri::State<'_, AppState>,
    account_id: uuid::Uuid,
    ids: Vec<String>,
) -> Result<Vec<PlaylistView>, String> {
    add_playlists_impl(state.inner(), account_id, ids).await
}

/// `create_youtube_playlist` core on the production endpoint
/// (Phase 7a §4.1, new feature — no C# precedent).
pub async fn create_youtube_playlist_impl(
    state: &AppState,
    account_id: uuid::Uuid,
    title: String,
    description: Option<String>,
    privacy: crate::youtube::dto::PlaylistPrivacy,
) -> Result<CreateYoutubePlaylistView, String> {
    create_youtube_playlist_with_endpoint(
        state,
        account_id,
        title,
        description,
        privacy,
        crate::youtube::PLAYLISTS_ENDPOINT,
    )
    .await
}

/// `create_youtube_playlist` core with an injectable playlists
/// endpoint (the wiremock seam; the production command delegates
/// with [`crate::youtube::PLAYLISTS_ENDPOINT`]).
///
/// Semantics (§4.1): a trim-blank title is `Err` BEFORE any graph
/// change or HTTP (mirroring `create_template`), as is a missing
/// account. Credentials resolve exactly like
/// `fetch_youtube_playlists_impl` (`CredentialSnapshot` +
/// `resolve_credentials` + `active_refresh_token`). On success the
/// created playlist is registered through the
/// `add_playlists_from_fetched_impl` path (dedupe by id+account,
/// immediate `serialize_playlist_list`) under the REQUEST title —
/// the response snippet never overwrites it — and returned as
/// `playlist: Some(..)` with no status. Auth/quota failures return
/// `playlist: None` with the ERR0015/ERR0016 status and register
/// nothing; transport/parse/non-quota failures are `Err(String)`
/// (the typed error's `Display` carries no response body, so no
/// secret material crosses the boundary).
#[allow(clippy::too_many_arguments)]
pub async fn create_youtube_playlist_with_endpoint(
    state: &AppState,
    account_id: uuid::Uuid,
    title: String,
    description: Option<String>,
    privacy: crate::youtube::dto::PlaylistPrivacy,
    endpoint: &str,
) -> Result<CreateYoutubePlaylistView, String> {
    if title.trim().is_empty() {
        return Err("Playlist title must not be null or empty.".to_string());
    }

    let (refresh_token, credentials) = {
        let graph = state.store.graph_snapshot();
        let account = graph
            .account_by_id(&account_id)
            .ok_or_else(|| format!("YouTube account {account_id} not found"))?
            .clone();
        let settings = state.store.settings_snapshot();
        let snapshot = crate::youtube::credentials::CredentialSnapshot::from_settings(&settings);
        let credentials = crate::youtube::credentials::resolve_credentials(&snapshot);
        let refresh_token = account
            .active_refresh_token(settings.use_custom_youtube_api_credentials)
            .map(str::to_string);
        (refresh_token, credentials)
    };

    let outcome = crate::youtube::playlists::create_playlist_with_endpoint(
        state.token_service.as_ref(),
        account_id,
        refresh_token.as_deref(),
        (credentials.0.as_str(), credentials.1.as_str()),
        &title,
        description.as_deref(),
        privacy,
        endpoint,
        tokio_util::sync::CancellationToken::new(),
    )
    .await
    .map_err(|error| error.to_string())?;

    if let Some(status) = outcome.status_information {
        return Ok(CreateYoutubePlaylistView {
            playlist: None,
            status_information: Some(StatusInformationView::from_status_information(&status)),
        });
    }

    // The service's success title (response snippet) is intentionally
    // unused: §4.1 registers the request title.
    let created = outcome
        .playlist
        .ok_or_else(|| "YouTube create playlist returned no playlist.".to_string())?;
    let view = PlaylistView {
        id: created.id.clone(),
        title: title.clone(),
        account_id,
    };
    add_playlists_from_fetched_impl(
        state,
        account_id,
        vec![created.id],
        vec![view.clone()],
        now_wall_clock(),
    )?;
    Ok(CreateYoutubePlaylistView {
        playlist: Some(view),
        status_information: None,
    })
}

/// `create_youtube_playlist` command: creates a playlist on the
/// account's YouTube channel and registers it locally (Phase 7a §4.1).
#[tauri::command]
pub async fn create_youtube_playlist(
    state: tauri::State<'_, AppState>,
    account_id: uuid::Uuid,
    title: String,
    description: Option<String>,
    privacy: crate::youtube::dto::PlaylistPrivacy,
) -> Result<CreateYoutubePlaylistView, String> {
    create_youtube_playlist_impl(state.inner(), account_id, title, description, privacy).await
}

// ---------------------------------------------------------------------------
// Accounts + auto-set playlists (Task 8)
// ---------------------------------------------------------------------------

/// `create_account` core, mirroring C# `SettingsRibbonViewModel`
/// `openNewYoutubeAccountDialogCore` (98-116) with
/// `NewYoutubeAccountViewModel` name validity (12-35): a non-blank
/// name creates a fresh account (new GUID, no refresh tokens) and
/// the account list is serialized immediately.
pub fn create_account_impl(state: &AppState, name: String) -> Result<AccountView, String> {
    if name.trim().is_empty() {
        return Err("Account name must not be null or empty.".to_string());
    }
    let use_custom = state.store.settings_snapshot().use_custom_youtube_api_credentials;
    let account = crate::domain::account::YoutubeAccount {
        guid: uuid::Uuid::new_v4(),
        name,
        refresh_token: None,
        refresh_token_custom_api_credentials: None,
    };
    let view = AccountView::from_account(&account, use_custom);
    with_graph_transaction(state, |graph| {
        graph.accounts.push(account);
        Ok(view.clone())
    })?;
    serialize_youtube_account_list(state)?;
    Ok(view)
}

/// `create_account` command: adds a YouTube account by display name.
#[tauri::command]
pub fn create_account(
    state: tauri::State<AppState>,
    name: String,
) -> Result<AccountView, String> {
    create_account_impl(state.inner(), name)
}

/// `update_account_name` core, mirroring C# `YoutubeAccount.Name`
/// setter (`VidUp.Business/YoutubeAccount.cs:67-74`, a plain assign
/// with no validation) as driven by `SettingsViewModel.
/// YoutubeAccountName` (53-64): assign + immediate account-list
/// serialize. Returns the secret-free `AccountView`.
pub fn update_account_name_impl(
    state: &AppState,
    guid: uuid::Uuid,
    name: String,
) -> Result<AccountView, String> {
    let use_custom = state.store.settings_snapshot().use_custom_youtube_api_credentials;
    let view = with_graph_transaction(state, |graph| {
        let account = graph
            .accounts
            .iter_mut()
            .find(|account| account.guid == guid)
            .ok_or_else(|| format!("YouTube account {guid} not found"))?;
        account.name = name;
        Ok(AccountView::from_account(account, use_custom))
    })?;
    serialize_youtube_account_list(state)?;
    Ok(view)
}

/// `update_account_name` command: renames an account (immediate save).
#[tauri::command]
pub fn update_account_name(
    state: tauri::State<AppState>,
    guid: uuid::Uuid,
    name: String,
) -> Result<AccountView, String> {
    update_account_name_impl(state.inner(), guid, name)
}

/// `delete_account` core, transcribing the C# cascade:
/// `SettingsRibbonViewModel.deleteYoutubeAccountCore` (133-168:
/// last-account refusal, warning confirm is frontend-side, then
/// publishes `BeforeYoutubeAccountDeleteMessage`), whose handlers run
/// `UploadRibbonViewModel.beforeYoutubeAccountDelete` (471-474:
/// delete the account's uploads from the upload list),
/// `TemplateRibbonViewModel.beforeYoutubeAccountDelete` (141-155:
/// delete the account's templates), `PlaylistRibbonViewModel.
/// beforeYoutubeAccountDelete` (219-223: delete the account's
/// playlists) and `MainWindowViewModel.beforeYoutubeAccountDelete`
/// (743-749: selection reset, frontend-side). The account row itself
/// is removed last (`youtubeAccountList.Delete`, 161). Saves are
/// synchronous for every affected list (all uploads, upload list,
/// template list, playlist list, account list — controller ruling).
/// The cached access token is dropped (`token_service.remove`).
/// External Google token revocation stays out (documented residual).
pub fn delete_account_impl(
    state: &AppState,
    account_guid: uuid::Uuid,
) -> Result<DeleteAccountResultView, String> {
    use std::collections::HashSet;
    let now = now_wall_clock();
    let (result, removed_images, removed_upload_thumbnails) = with_graph_transaction(state, |graph| {
        if graph.account_by_id(&account_guid).is_none() {
            return Err(format!("YouTube account {account_guid} not found"));
        }
        if graph.accounts.len() <= 1 {
            return Err(
                "You cannot delete the last YouTube account; at least one account must remain."
                    .to_string(),
            );
        }
        let removed_playlist_ids: HashSet<String> = graph
            .playlists
            .iter()
            .filter(|playlist| playlist.youtube_account_id == account_guid)
            .map(|playlist| playlist.playlist_id.clone())
            .collect();
        let removed_template_guids: HashSet<uuid::Uuid> = graph
            .templates
            .iter()
            .filter(|template| template.youtube_account_id == account_guid)
            .map(|template| template.guid)
            .collect();
        let removed_images: Vec<(Option<String>, TemplateImageKind)> = graph
            .templates
            .iter()
            .filter(|template| template.youtube_account_id == account_guid)
            .flat_map(|template| {
                [
                    (template.image_file_path.clone(), TemplateImageKind::Banner),
                    (
                        template.thumbnail_fallback_file_path.clone(),
                        TemplateImageKind::FallbackThumbnail,
                    ),
                ]
            })
            .collect();
        // The deleted uploads' stored fallback thumbnails (final-review
        // #9/#40): captured inside the transaction; the refcount guard
        // keeps any file a surviving upload/template still references.
        let removed_upload_thumbnails: Vec<String> = graph
            .uploads_all
            .iter()
            .filter(|upload| upload.youtube_account_id == account_guid)
            .filter_map(|upload| upload.thumbnail_file_path.clone())
            .collect();

        // Uploads first, via the domain list deletion (pool resync
        // included), matching UploadRibbonViewModel:473.
        let removed_uploads =
            graph.delete_uploads(|upload| upload.youtube_account_id == account_guid, false);
        // Templates (TemplateRibbonViewModel:141-155), then playlists
        // (PlaylistRibbonViewModel:219-223), then the account row.
        graph
            .templates
            .retain(|template| template.youtube_account_id != account_guid);
        graph
            .playlists
            .retain(|playlist| playlist.youtube_account_id != account_guid);
        graph.accounts.retain(|account| account.guid != account_guid);

        // Pool invariant rebuild (as in `delete_template_impl` and
        // `ContentStore::resync_upload_pool`): keep upload-list
        // entries plus uploads referenced by surviving templates, and
        // clear dangling template/playlist references on survivors.
        let list_guids: HashSet<uuid::Uuid> =
            graph.upload_list_order.iter().copied().collect();
        let referenced: HashSet<uuid::Uuid> = graph
            .templates
            .iter()
            .flat_map(|template| template.upload_ids.iter().copied())
            .collect();
        graph.uploads_all.retain(|upload| {
            list_guids.contains(&upload.guid) || referenced.contains(&upload.guid)
        });
        for upload in graph.uploads_all.iter_mut() {
            let mut touched = false;
            if upload
                .template_id
                .map(|template_id| removed_template_guids.contains(&template_id))
                .unwrap_or(false)
            {
                upload.template_id = None;
                touched = true;
            }
            if upload
                .playlist_id
                .as_deref()
                .map(|playlist_id| removed_playlist_ids.contains(playlist_id))
                .unwrap_or(false)
            {
                upload.playlist_id = None;
                touched = true;
            }
            if touched {
                upload.last_modified = now;
            }
        }

        Ok((
            DeleteAccountResultView {
                removed_uploads: removed_uploads.len(),
                removed_templates: removed_template_guids.len(),
                removed_playlists: removed_playlist_ids.len(),
            },
            removed_images,
            removed_upload_thumbnails,
        ))
    })?;

    cancel_sign_in_impl(state, account_guid);
    state.token_service.remove(account_guid);

    serialize_all_uploads(state)?;
    serialize_upload_list(state)?;
    serialize_template_list(state)?;
    serialize_playlist_list(state)?;
    serialize_youtube_account_list(state)?;

    // Unreferenced template images of the deleted templates (C#
    // `TemplateList.Delete` image cleanup, Task 3 parity) plus the
    // deleted uploads' fallback thumbnails. Best-effort: the cascade
    // has committed and serialized, so cleanup failures are traced,
    // never propagated (final-review #40).
    for (path, kind) in &removed_images {
        delete_image_best_effort(state, path.as_deref(), *kind);
    }
    for path in &removed_upload_thumbnails {
        delete_image_best_effort(
            state,
            Some(path.as_str()),
            TemplateImageKind::FallbackThumbnail,
        );
    }
    // The cascade removed the account's templates: resync the folder
    // watcher so their folders are unwatched (trace-only, like the
    // template-mutation hooks).
    resync_watcher_from_graph(state);
    Ok(result)
}

/// `delete_account` command: cascades over the account's uploads,
/// templates and playlists; refuses the last remaining account.
#[tauri::command]
pub fn delete_account(
    state: tauri::State<AppState>,
    account_guid: uuid::Uuid,
) -> Result<DeleteAccountResultView, String> {
    delete_account_impl(state.inner(), account_guid)
}

/// `auto-setting-playlists-changed` event name (C#
/// `AutoSettingPlaylistsStateChangedMessage`).
pub const AUTO_SETTING_PLAYLISTS_CHANGED_EVENT: &str = "auto-setting-playlists-changed";

/// Fixed auto-set interval: 12h (C# `intervalInSeconds = 12 * 60 * 60`,
/// PlaylistRibbonViewModel.cs:35).
const AUTO_SET_INTERVAL_SECONDS: i64 = 12 * 60 * 60;

fn auto_set_interval() -> chrono::Duration {
    chrono::Duration::seconds(AUTO_SET_INTERVAL_SECONDS)
}

/// C# running publish text (PlaylistRibbonViewModel.cs:323).
const AUTO_SET_RUNNING_MESSAGE: &str = "Auto setting playlists is running...";

/// C# INF0019 disabled text (PlaylistRibbonViewModel.cs:555),
/// transcribed exactly.
const AUTO_SET_DISABLED_MESSAGE: &str = "Autosetting playlists is disabled.";

/// C# `TinyHelpers.QuotaExceededString` (TinyHelpers.cs:7),
/// transcribed verbatim — including the "limitted" typo and the
/// embedded newline + space.
const AUTO_SET_QUOTA_PREAMBLE: &str = "VidUp's YouTube access is limited to a few requests per minute, try again in one minute.\n Also total requests per day are limitted, if the problem persists, API access may also be completely closed for today (API quota exceeded). Try again after midnight pacific time (UTC-8).";

/// C# `TinyHelpers.AuthenticationErrorString` (TinyHelpers.cs:8),
/// transcribed verbatim.
const AUTO_SET_AUTH_PREAMBLE: &str = "Authentication denied. If the error is permanent, maybe try re-sign in under Settings->YouTube Account->Kebab Menu.";

/// Wall-clock format for timer texts. Format choice: fixed
/// `%Y-%m-%d %H:%M:%S` (C# interpolates `DateTime` with the current
/// culture/DateTime.ToString(); the port fixes one culture-independent
/// format, documented here per design §4.3).
fn format_auto_set_time(at: NaiveDateTime) -> String {
    at.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// C# INF0018 next-run text (PlaylistRibbonViewModel.cs:549) with the
/// real scheduled time.
fn next_auto_set_message(next: NaiveDateTime) -> String {
    format!("Next auto set playlists: {}.", format_auto_set_time(next))
}

/// Next scheduled auto-playlist run (pure): `None` when disabled;
/// otherwise `last_stamp + 12h`. A past result means "due now" (the
/// caller fires immediately). Overflow of the addition (far-future
/// stamp) falls back to `now` (immediate); the .NET `DateTime.MinValue`
/// stamp (0001-01-01) cannot overflow the addition.
pub fn next_auto_set_run_at(
    last_stamp: NaiveDateTime,
    now: NaiveDateTime,
    enabled: bool,
) -> Option<NaiveDateTime> {
    if !enabled {
        return None;
    }
    Some(last_stamp.checked_add_signed(auto_set_interval()).unwrap_or(now))
}

/// Pure seed derivation for `InitialState.auto_set_timer` (design
/// §4.3): from the settings snapshot, the running flag, and `now`
/// only — no scheduler state — so the frontend's initial indicator
/// matches what the scheduler would announce.
pub fn derive_auto_set_timer(
    settings: &crate::domain::user_settings::UserSettings,
    running: bool,
    now: NaiveDateTime,
) -> AutoSetTimerView {
    let enabled = settings.auto_set_playlists;
    let next = next_auto_set_run_at(settings.last_auto_add_to_playlist, now, enabled);
    let message = if running {
        AUTO_SET_RUNNING_MESSAGE.to_string()
    } else if let Some(next_at) = next {
        next_auto_set_message(next_at)
    } else {
        AUTO_SET_DISABLED_MESSAGE.to_string()
    };
    AutoSetTimerView {
        enabled,
        running,
        next_run_at: next.map(format_auto_set_time),
        message,
    }
}

/// Completion-event text: C# `StatusInformationToStringConverter.
/// GetStatusInformationString(messages, true, false)` — the
/// quota/auth preamble lines first (converter :22-30: quota line
/// when any message `IsQuotaError`, then the auth line when any
/// message `IsAuthenticationApiResponseError`; both lines when both
/// apply, quota first), then one `{DateTime} {Message}` line per
/// message (error lines also carry ` ({code})`), trailing line
/// break trimmed.
fn join_auto_set_messages(
    messages: &[crate::domain::status_information::StatusInformation],
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if messages.iter().any(|message| message.is_quota_error()) {
        lines.push(AUTO_SET_QUOTA_PREAMBLE.to_string());
    }
    if messages
        .iter()
        .any(|message| message.is_authentication_api_response_error())
    {
        lines.push(AUTO_SET_AUTH_PREAMBLE.to_string());
    }
    lines.extend(messages.iter().map(|message| {
        if message.code.starts_with('E') {
            format!(
                "{} {} ({})",
                format_auto_set_time(message.date_time),
                message.message,
                message.code
            )
        } else {
            format!(
                "{} {}",
                format_auto_set_time(message.date_time),
                message.message
            )
        }
    }));
    lines.join("\n")
}

/// RAII claim for one `run_auto_set_playlists` execution (C#
/// `autoSettingPlaylists` guard): construction fails when a run is
/// already in progress; drop releases the claim exactly once and then
/// signals `auto_set_notify` — the scheduler's "a run completed, claim
/// is free, recompute from the new stamp" wakeup (design §4.3). The
/// signal fires after the flag release, so a woken scheduler can
/// claim immediately; it also fires on panic unwind.
struct AutoSetRunGuard {
    flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    notify: std::sync::Arc<tokio::sync::Notify>,
}

impl AutoSetRunGuard {
    fn claim(
        flag: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        notify: &std::sync::Arc<tokio::sync::Notify>,
    ) -> Result<Self, String> {
        use std::sync::atomic::Ordering;
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| AutoSetRunGuard {
                flag: flag.clone(),
                notify: notify.clone(),
            })
            .map_err(|_| {
                format!("{ALREADY_RUNNING_ERROR_PREFIX}: auto setting playlists is already running")
            })
    }
}

impl Drop for AutoSetRunGuard {
    fn drop(&mut self) {
        self.flag
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.notify.notify_waiters();
    }
}

fn auto_set_message(
    now: NaiveDateTime,
    code: &str,
    message: impl Into<String>,
) -> crate::domain::status_information::StatusInformation {
    auto_set_message_typed(
        now,
        code,
        message,
        crate::domain::enums::StatusInformationType::Other,
    )
}

/// Typed variant of [`auto_set_message`]: sites whose text derives from
/// a typed `StatusInformation` detail (quota/auth service errors) pass
/// that detail's type through, so the completion join's quota/auth
/// preamble predicates can fire end-to-end (final fix wave F2). The
/// code and message text are unaffected — only the flags travel.
fn auto_set_message_typed(
    now: NaiveDateTime,
    code: &str,
    message: impl Into<String>,
    status_information_type: crate::domain::enums::StatusInformationType,
) -> crate::domain::status_information::StatusInformation {
    crate::domain::status_information::StatusInformation {
        date_time: now,
        code: code.to_string(),
        message: message.into(),
        status_information_type,
    }
}

/// `run_auto_set_playlists` core: manual transcription of C#
/// `PlaylistRibbonViewModel.autoSetPlaylistsAsync` (304-581) and its
/// helpers `getUploadsByPlaylistByAccount` (609-643),
/// `getPlaylistsAndRemoveNotExistingPlaylistsAsync` (647-678),
/// `removeUploadsAlreadyInPlaylist` (682-721),
/// `getPublicVideosAndRemoveNotExistingUploadsAsync` (723-800) and
/// `addUploadsToPlaylistIfPublicAsync` (802-851), composing the Task 3
/// `youtube::playlists` / `youtube::videos` services. Credentials come
/// from `CredentialSnapshot`/`resolve_credentials` plus each account's
/// `active_refresh_token` (as in `fetch_youtube_playlists_impl`).
/// `settings.last_auto_add_to_playlist` is stamped and serialized
/// immediately when the run executes (C# 541-542), trigger or timer.
/// The 12h timer re-arming lives in `run_auto_set_playlist_scheduler`
/// (Phase 6a); the INF0018 text names the real next scheduled time
/// (finished + 12h). `emit` publishes the C# state events from inside
/// the shared runner — running right after the claim succeeds (never
/// on claim failure), completion with the joined messages at the end
/// — so manual and timer runs announce identically (design §4.3).
/// One documented deviation: on a quota
/// abort the upload whose add just failed has its tentative playlist
/// assignment rolled back (C# keeps it set when returning early);
/// successful adds before the abort stay assigned, as in C#.
pub async fn run_auto_set_playlists_with_endpoints(
    state: &AppState,
    playlist_items_endpoint: &str,
    videos_endpoint: &str,
    add_endpoint: &str,
    emit: &(dyn Fn(AutoSettingPlaylistsChangedView) + Send + Sync),
) -> Result<AutoSetPlaylistsResultView, String> {
    use std::collections::{HashMap, HashSet};

    let _guard = AutoSetRunGuard::claim(&state.auto_set_running, &state.auto_set_notify)?;
    emit(AutoSettingPlaylistsChangedView {
        success: true,
        running: true,
        message: AUTO_SET_RUNNING_MESSAGE.to_string(),
    });
    // Every post-claim `Err` return (all serialize failures below)
    // must end in a terminal failure completion so neither the manual
    // nor the scheduler path leaves the indicator stuck at "running";
    // claim failure above stays silent (no event). The closure emits
    // exactly once per failing call and returns the error unchanged.
    let fail_completion = |error: String| -> String {
        emit(AutoSettingPlaylistsChangedView {
            success: false,
            running: false,
            message: error.clone(),
        });
        error
    };
    let cancel = tokio_util::sync::CancellationToken::new();
    let now = now_wall_clock();

    // --- grouping (C# getUploadsByPlaylistByAccount) from a snapshot ---
    let graph = state.store.graph_snapshot();
    let settings_snapshot = state.store.settings_snapshot();
    let credential_snapshot =
        crate::youtube::credentials::CredentialSnapshot::from_settings(&settings_snapshot);
    let credentials = crate::youtube::credentials::resolve_credentials(&credential_snapshot);

    // (account, playlist) -> upload guids, first-seen order preserved.
    let mut account_order: Vec<uuid::Uuid> = Vec::new();
    let mut playlist_order: HashMap<uuid::Uuid, Vec<String>> = HashMap::new();
    let mut grouped: HashMap<(uuid::Uuid, String), Vec<uuid::Uuid>> = HashMap::new();
    let mut grouped_seen: HashSet<(String, uuid::Uuid)> = HashSet::new();
    let mut upload_info: HashMap<uuid::Uuid, (String, String)> = HashMap::new(); // guid -> (video_id, title)
    for template in &graph.templates {
        if !template.set_playlist_after_publication {
            continue;
        }
        let Some(playlist_id) = template.playlist_id.as_deref() else {
            continue;
        };
        let Some(playlist) = graph.playlist_by_id(playlist_id) else {
            continue;
        };
        if playlist.not_exists_on_youtube {
            continue;
        }
        for upload_id in &template.upload_ids {
            let Some(upload) = graph.upload_by_id(upload_id) else {
                continue;
            };
            if upload.status != crate::domain::enums::UplStatus::Finished
                || upload
                    .video_id
                    .as_deref()
                    .map(|video_id| video_id.trim().is_empty())
                    .unwrap_or(true)
                || upload.playlist_id.is_some()
                || upload.not_exists_on_youtube
            {
                continue;
            }
            if !grouped_seen.insert((playlist_id.to_string(), *upload_id)) {
                continue;
            }
            let key = (template.youtube_account_id, playlist_id.to_string());
            if !grouped.contains_key(&key) {
                if !account_order.contains(&template.youtube_account_id) {
                    account_order.push(template.youtube_account_id);
                }
                playlist_order
                    .entry(template.youtube_account_id)
                    .or_default()
                    .push(playlist_id.to_string());
                grouped.insert(key.clone(), Vec::new());
            }
            grouped.get_mut(&key).unwrap().push(*upload_id);
            upload_info.insert(
                *upload_id,
                (
                    upload.video_id.clone().unwrap_or_default(),
                    upload.title.clone(),
                ),
            );
        }
    }

    let mut messages: Vec<crate::domain::status_information::StatusInformation> = Vec::new();
    let mut success = true;
    let mut added_count = 0usize;
    let mut already_in_playlist_count = 0usize;
    let mut not_public_count = 0usize;
    let mut removed_playlist_count = 0usize;
    let mut not_existing_upload_count = 0usize;
    let mut failed_add_count = 0usize;

    let push = |messages: &mut Vec<crate::domain::status_information::StatusInformation>,
                    code: &str,
                    text: String| {
        messages.push(auto_set_message(now, code, text));
    };
    // Typed push for sites flattening a typed detail to text
    // (ERR0002/3/4/5): the detail's flags must survive into the
    // joined messages vec (F2) — texts and codes stay identical.
    let push_typed =
        |messages: &mut Vec<crate::domain::status_information::StatusInformation>,
         code: &str,
         text: String,
         status_information_type: crate::domain::enums::StatusInformationType| {
            messages.push(auto_set_message_typed(
                now,
                code,
                text,
                status_information_type,
            ));
        };
    push(&mut messages, "INF0002", "Starting autosetting playlists.".to_string());

    if grouped.is_empty() {
        push(&mut messages, "INF0016", "No videos to add to playlists.".to_string());
    } else {
        push(
            &mut messages,
            "INF0003",
            "Try adding videos to playlists, potential uploads without playlist found.".to_string(),
        );

        for account_id in &account_order {
            let account_name = graph
                .account_by_id(account_id)
                .map(|account| account.name.clone())
                .unwrap_or_else(|| account_id.to_string());
            push(
                &mut messages,
                "INF0004",
                format!("Processing account {account_name}."),
            );
            // Working map for this account: playlist id -> upload guids,
            // in first-seen template order (C# dictionary insertion).
            let mut working: Vec<(String, Vec<uuid::Uuid>)> = Vec::new();
            if let Some(order) = playlist_order.get(account_id) {
                for playlist_id in order {
                    working.push((
                        playlist_id.clone(),
                        grouped[&(*account_id, playlist_id.clone())].clone(),
                    ));
                }
            }

            let refresh_token = graph
                .account_by_id(account_id)
                .and_then(|account| {
                    account.active_refresh_token(settings_snapshot.use_custom_youtube_api_credentials)
                })
                .map(str::to_string);

            // --- playlist existence + items (C# 647-678) ---
            push(
                &mut messages,
                "INF0005",
                "Receiving current playlist content.".to_string(),
            );
            let inputs: Vec<crate::youtube::PlaylistItemsInput> = working
                .iter()
                .map(|(playlist_id, _)| crate::youtube::PlaylistItemsInput {
                    playlist_id: playlist_id.clone(),
                    account_id: *account_id,
                    refresh_token: refresh_token.clone(),
                    credentials: credentials.clone(),
                    already_not_found: false,
                })
                .collect();
            let items_outcome = crate::youtube::playlists::get_playlist_items_with_endpoint(
                state.token_service.as_ref(),
                &inputs,
                playlist_items_endpoint,
                cancel.clone(),
            )
            .await;
            let items = match items_outcome {
                Err(error) => {
                    success = false;
                    let detail =
                        error.to_status_information("ERR0002", "Could not receive playlist content.");
                    push_typed(
                        &mut messages,
                        "ERR0002",
                        format!("Could not receive playlist content:\n{}", detail.message),
                        detail.status_information_type,
                    );
                    continue;
                }
                Ok(outcome) if outcome.status_information.is_some() => {
                    success = false;
                    let detail = outcome.status_information.unwrap();
                    push_typed(
                        &mut messages,
                        "ERR0002",
                        format!("Could not receive playlist content:\n{}", detail.message),
                        detail.status_information_type,
                    );
                    continue;
                }
                Ok(outcome) => outcome,
            };

            let playlist_title = |playlist_id: &str| {
                graph
                    .playlist_by_id(playlist_id)
                    .map(|playlist| playlist.title.clone())
                    .unwrap_or_default()
            };
            let original_playlist_count = working.len();
            let mut removed_playlists: Vec<String> = Vec::new();
            working.retain(|(playlist_id, _)| {
                let exists = items.items_by_playlist.contains_key(playlist_id);
                if !exists {
                    removed_playlists.push(playlist_id.clone());
                }
                exists
            });
            if !removed_playlists.is_empty() {
                for playlist_id in &removed_playlists {
                    let marked_id = playlist_id.clone();
                    state.store.with_graph_mut(|live| {
                        if let Some(playlist) = live
                            .playlists
                            .iter_mut()
                            .find(|playlist| playlist.playlist_id == marked_id)
                        {
                            playlist.not_exists_on_youtube = true;
                            playlist.last_modified = now;
                        }
                    });
                }
                serialize_playlist_list(state).map_err(|error| fail_completion(error))?;
                removed_playlist_count += removed_playlists.len();
            }
            if original_playlist_count != working.len() {
                success = false;
                let lines: Vec<String> = removed_playlists
                    .iter()
                    .map(|playlist_id| format!("{} ({playlist_id})", playlist_title(playlist_id)))
                    .collect();
                push(
                    &mut messages,
                    "INF0006",
                    format!("These playlists were removed on Youtube:\n{}", lines.join("\n")),
                );
            }
            if working.is_empty() {
                success = false;
                push(
                    &mut messages,
                    "INF0015",
                    "All playlists with videos to add were removed on Youtube.".to_string(),
                );
                serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
                continue;
            }

            // --- already-in-playlist removal (C# 682-721) ---
            push(
                &mut messages,
                "INF0007",
                "Checking if videos are already in playlists.".to_string(),
            );
            let mut already_blocks: Vec<String> = Vec::new();
            for (playlist_id, upload_guids) in working.iter_mut() {
                let Some(existing) = items.items_by_playlist.get(playlist_id) else {
                    continue;
                };
                let existing_set: HashSet<&str> = existing.iter().map(String::as_str).collect();
                let mut remaining: Vec<uuid::Uuid> = Vec::new();
                let mut block_lines: Vec<String> = Vec::new();
                for guid in upload_guids.drain(..) {
                    let (video_id, title) = upload_info.get(&guid).cloned().unwrap_or_default();
                    if existing_set.contains(video_id.as_str()) {
                        let marked_guid = guid;
                        let marked_playlist = playlist_id.clone();
                        state.store.with_graph_mut(|live| {
                            if let Some(upload) =
                                live.uploads_all.iter_mut().find(|u| u.guid == marked_guid)
                            {
                                upload.playlist_id = Some(marked_playlist);
                                upload.last_modified = now;
                            }
                        });
                        block_lines.push(format!("   {title} ({video_id})"));
                        already_in_playlist_count += 1;
                    } else {
                        remaining.push(guid);
                    }
                }
                if !block_lines.is_empty() {
                    already_blocks.push(format!(
                        "{} ({playlist_id})\n{}",
                        playlist_title(playlist_id),
                        block_lines.join("\n")
                    ));
                }
                *upload_guids = remaining;
            }
            if !already_blocks.is_empty() {
                success = false;
                push(
                    &mut messages,
                    "INF0008",
                    format!(
                        "These videos were already in playlist on Youtube:\n{}",
                        already_blocks.join("\n")
                    ),
                );
            }
            working.retain(|(_, guids)| !guids.is_empty());
            if working.is_empty() {
                success = false;
                push(
                    &mut messages,
                    "INF0014",
                    "All videos to add to playlists were already in playlist.".to_string(),
                );
                serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
                continue;
            }

            // --- public / existence check (C# 723-800) ---
            push(
                &mut messages,
                "INF0009",
                "Checking if videos are public.".to_string(),
            );
            let video_ids: Vec<String> = working
                .iter()
                .flat_map(|(_, guids)| guids.iter())
                .filter_map(|guid| upload_info.get(guid).map(|(video_id, _)| video_id.clone()))
                .collect();
            let public_outcome = crate::youtube::videos::is_public_with_endpoint(
                state.token_service.as_ref(),
                *account_id,
                refresh_token.as_deref(),
                (&credentials.0, &credentials.1),
                &video_ids,
                videos_endpoint,
                cancel.clone(),
            )
            .await;
            let public_map = match public_outcome {
                Err(error) => {
                    success = false;
                    let detail =
                        error.to_status_information("ERR0003", "Could not check if videos are public.");
                    push_typed(
                        &mut messages,
                        "ERR0003",
                        format!("Could not check if videos are public:\n{}", detail.message),
                        detail.status_information_type,
                    );
                    serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
                    continue;
                }
                Ok(outcome) if outcome.status_information.is_some() => {
                    success = false;
                    let detail = outcome.status_information.unwrap();
                    push_typed(
                        &mut messages,
                        "ERR0003",
                        format!("Could not check if videos are public:\n{}", detail.message),
                        detail.status_information_type,
                    );
                    serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
                    continue;
                }
                Ok(outcome) => outcome.is_public_by_video_id,
            };

            let mut not_existing_lines: Vec<String> = Vec::new();
            for (playlist_id, upload_guids) in working.iter_mut() {
                let mut remaining: Vec<uuid::Uuid> = Vec::new();
                for guid in upload_guids.drain(..) {
                    let (video_id, title) = upload_info.get(&guid).cloned().unwrap_or_default();
                    if public_map.contains_key(&video_id) {
                        remaining.push(guid);
                    } else {
                        let marked_guid = guid;
                        state.store.with_graph_mut(|live| {
                            if let Some(upload) =
                                live.uploads_all.iter_mut().find(|u| u.guid == marked_guid)
                            {
                                upload.not_exists_on_youtube = true;
                                upload.last_modified = now;
                            }
                        });
                        not_existing_lines.push(format!(
                            "{} ({playlist_id})\n   {title} ({video_id})",
                            playlist_title(playlist_id)
                        ));
                        not_existing_upload_count += 1;
                    }
                }
                *upload_guids = remaining;
            }
            if !not_existing_lines.is_empty() {
                success = false;
                push(
                    &mut messages,
                    "INF0010",
                    format!(
                        "These videos were removed on Youtube:\n{}",
                        not_existing_lines.join("\n")
                    ),
                );
            }
            working.retain(|(_, guids)| !guids.is_empty());
            if working.is_empty() {
                success = false;
                push(
                    &mut messages,
                    "INF0013",
                    "All videos to add to playlists were removed on Youtube.".to_string(),
                );
                serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
                continue;
            }

            let mut account_not_public = 0usize;
            for (_, guids) in &working {
                for guid in guids {
                    let (video_id, _) = upload_info.get(guid).cloned().unwrap_or_default();
                    if public_map.get(&video_id) == Some(&false) {
                        account_not_public += 1;
                    }
                }
            }
            not_public_count += account_not_public;

            if !public_map.is_empty() && public_map.values().all(|public| !public) {
                push(
                    &mut messages,
                    "INF0011",
                    "All videos without playlist are still private.".to_string(),
                );
                serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
                continue;
            }

            // --- adds (C# 802-851) ---
            push(
                &mut messages,
                "INF0001",
                "Adding videos to playlists.".to_string(),
            );
            let mut added_lines: Vec<String> = Vec::new();
            let mut failed_lines: Vec<String> = Vec::new();
            // Flags union of this account's failed-add records (and
            // outcome statuses): ERR0005's text derives from those
            // typed records, so its joined message carries their
            // union type (F2). Individual records keep their own
            // types on the uploads themselves.
            let mut failed_add_type = crate::domain::enums::StatusInformationType::empty();
            'add_loop: for (playlist_id, upload_guids) in &working {
                for guid in upload_guids {
                    let (video_id, title) = upload_info.get(guid).cloned().unwrap_or_default();
                    if public_map.get(&video_id) != Some(&true) {
                        continue;
                    }
                    let outcome = crate::youtube::playlists::add_to_playlist_with_endpoint(
                        state.token_service.as_ref(),
                        *account_id,
                        refresh_token.as_deref(),
                        (&credentials.0, &credentials.1),
                        Some(&video_id),
                        Some(playlist_id),
                        add_endpoint,
                        cancel.clone(),
                    )
                    .await;
                    if !outcome.upload_records.is_empty() {
                        let records = outcome.upload_records.clone();
                        let marked_guid = *guid;
                        let push_now = now;
                        state.store.with_graph_mut(|live| {
                            if let Some(upload) =
                                live.uploads_all.iter_mut().find(|u| u.guid == marked_guid)
                            {
                                for record in &records {
                                    let mut record = record.clone();
                                    record.date_time = push_now;
                                    upload.status_information.push(record);
                                }
                                upload.last_modified = push_now;
                            }
                        });
                    }
                    if outcome.success {
                        let marked_guid = *guid;
                        let marked_playlist = playlist_id.clone();
                        state.store.with_graph_mut(|live| {
                            if let Some(upload) =
                                live.uploads_all.iter_mut().find(|u| u.guid == marked_guid)
                            {
                                upload.playlist_id = Some(marked_playlist);
                                upload.last_modified = now;
                            }
                        });
                        added_lines.push(format!(
                            "{} ({playlist_id})\n   {title} ({video_id})",
                            playlist_title(playlist_id)
                        ));
                        added_count += 1;
                    } else {
                        failed_add_count += 1;
                        let record_text = outcome
                            .upload_records
                            .iter()
                            .map(|record| record.message.clone())
                            .collect::<Vec<String>>()
                            .join("; ");
                        failed_lines.push(format!(
                            "{} ({playlist_id})\n   {title} ({video_id}): {record_text}",
                            playlist_title(playlist_id)
                        ));
                        for record in &outcome.upload_records {
                            failed_add_type |= record.status_information_type;
                        }
                        if let Some(status) = &outcome.status_information {
                            failed_add_type |= status.status_information_type;
                        }
                    }
                    if let Some(status) = &outcome.status_information {
                        if status.is_quota_error() {
                            success = false;
                            push_typed(
                                &mut messages,
                                "ERR0004",
                                format!(
                                    "Could not add public videos to playlists:\n{}",
                                    status.message
                                ),
                                status.status_information_type,
                            );
                            break 'add_loop;
                        }
                    }
                }
            }
            if !failed_lines.is_empty() {
                success = false;
                push_typed(
                    &mut messages,
                    "ERR0005",
                    format!(
                        "These videos could not be added to playlist:\n{}",
                        failed_lines.join("\n")
                    ),
                    if failed_add_type.is_empty() {
                        crate::domain::enums::StatusInformationType::Other
                    } else {
                        failed_add_type
                    },
                );
            }
            if !added_lines.is_empty() {
                push(
                    &mut messages,
                    "INF0012",
                    format!(
                        "Added these videos to playlists:\n{}",
                        added_lines.join("\n")
                    ),
                );
            }
            serialize_all_uploads(state).map_err(|error| fail_completion(error))?;
        }
    }

    // --- finish (C# 541-556): stamp + immediate settings serialize ---
    let finished_at = now_wall_clock();
    {
        let mut settings = state.store.settings_snapshot();
        settings.last_auto_add_to_playlist = finished_at;
        state.store.set_settings(settings);
    }
    state
        .store
        .serialize_settings()
        .map_err(|error| fail_completion(error.to_string()))?;
    if settings_snapshot.auto_set_playlists {
        let next = next_auto_set_run_at(finished_at, finished_at, true)
            .unwrap_or(finished_at);
        push(
            &mut messages,
            "INF0018",
            next_auto_set_message(next),
        );
    } else {
        push(
            &mut messages,
            "INF0019",
            AUTO_SET_DISABLED_MESSAGE.to_string(),
        );
    }
    emit(AutoSettingPlaylistsChangedView {
        success,
        running: false,
        message: join_auto_set_messages(&messages),
    });
    Ok(AutoSetPlaylistsResultView {
        success,
        added_count,
        already_in_playlist_count,
        not_public_count,
        removed_playlist_count,
        not_existing_upload_count,
        failed_add_count,
        messages: messages
            .iter()
            .map(StatusInformationView::from_status_information)
            .collect(),
        last_auto_add_to_playlist: finished_at,
    })
}

/// AppHandle-backed state-event emitter for auto-set runs (manual
/// command and scheduler share it; C# publishes from the shared run
/// function for both triggers).
fn app_auto_set_emitter(
    app: &tauri::AppHandle,
) -> impl Fn(AutoSettingPlaylistsChangedView) {
    let app = app.clone();
    move |view| safe_emit(&app, AUTO_SETTING_PLAYLISTS_CHANGED_EVENT, view)
}

/// `run_auto_set_playlists` core on the production endpoints.
pub async fn run_auto_set_playlists_impl(
    state: &AppState,
    app: &tauri::AppHandle,
) -> Result<AutoSetPlaylistsResultView, String> {
    let emit = app_auto_set_emitter(app);
    run_auto_set_playlists_with_endpoints(
        state,
        crate::youtube::PLAYLIST_ITEMS_ENDPOINT,
        crate::youtube::VIDEOS_ENDPOINT,
        crate::youtube::PLAYLIST_ITEMS_ENDPOINT,
        &emit,
    )
    .await
}

/// `run_auto_set_playlists` command: manual auto-set pass over all
/// accounts; stamps `settings.last_auto_add_to_playlist`, publishes
/// the running/completion state events like a timer run, signals the
/// scheduler via the guard-drop notify on completion, and returns a
/// secret-free outcome summary. The Ok/Err(already-running) contract
/// for the frontend is unchanged.
#[tauri::command]
pub async fn run_auto_set_playlists(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AutoSetPlaylistsResultView, String> {
    run_auto_set_playlists_impl(state.inner(), &app).await
}

fn duration_until_auto_set(next: NaiveDateTime, now: NaiveDateTime) -> std::time::Duration {
    let delta = next.signed_duration_since(now);
    if delta <= chrono::Duration::seconds(0) {
        std::time::Duration::ZERO
    } else {
        delta.to_std().unwrap_or(std::time::Duration::MAX)
    }
}

/// 12-hour auto-playlist scheduler (Phase 6a, design §4.3), spawned
/// once from setup. Loop: read settings → disabled: announce the
/// disabled state once per entry, wait for a wakeup; enabled: compute
/// the next run via `next_auto_set_run_at` (a pre-stamp failure arms
/// attempt-end + 12h instead, without stamping), announce it only
/// when the armed time changes, then sleep interruptibly. After the
/// scheduler's OWN run (Ok or pre-stamp Err) the recomputed next time
/// is recorded silently: the run's completion event — which already
/// carries INF0018 on the Ok path, or the failure text on the Err
/// path — stays the last word (C# publishes the completion last,
/// PlaylistRibbonViewModel.cs:558; the standalone next publish is
/// arming-only: startup with a future next, toggle-on). A due run
/// that loses the claim to a manual run waits for that run's
/// completion signal (guard drop in `AutoSetRunGuard`) and recomputes
/// from the new stamp — never a tight refire loop. `auto_set_cancel`
/// ends every wait (wired to window close in Task 4).
pub async fn run_auto_set_playlist_scheduler(
    app: tauri::AppHandle,
    state: std::sync::Arc<AppState>,
) {
    let emit = app_auto_set_emitter(&app);
    run_auto_set_playlist_scheduler_with_endpoints(
        state,
        crate::youtube::PLAYLIST_ITEMS_ENDPOINT,
        crate::youtube::VIDEOS_ENDPOINT,
        crate::youtube::PLAYLIST_ITEMS_ENDPOINT,
        &emit,
        None,
    )
    .await
}

/// Scheduler loop core (production wrapper above; endpoints + emitter
/// injectable for tests). `on_claim_failed` is a test seam: invoked
/// synchronously inside the already-running arm, after the runner
/// returns Err and before the scheduler waits — it lets a test
/// complete the claim holder (advance stamp, release flag, notify)
/// inside that exact window, pinning the lost-wakeup race. Production
/// passes `None`.
async fn run_auto_set_playlist_scheduler_with_endpoints(
    state: std::sync::Arc<AppState>,
    playlist_items_endpoint: &str,
    videos_endpoint: &str,
    add_endpoint: &str,
    emit: &(dyn Fn(AutoSettingPlaylistsChangedView) + Send + Sync),
    on_claim_failed: Option<&(dyn Fn() + Send + Sync)>,
) {
    let notify = state.auto_set_notify.clone();
    let cancel = state.auto_set_cancel.clone();
    let mut disabled_announced = false;
    let mut last_emitted_next: Option<NaiveDateTime> = None;
    // Set after the scheduler's own run (Ok or pre-stamp Err): the
    // next loop iteration records the recomputed next time in
    // `last_emitted_next` WITHOUT emitting, so the run's completion
    // remains the last event (final fix wave). Cleared on the
    // disabled arm, on the unreachable no-next arm, and at every due
    // fire, so it can never suppress a later legitimate arm announce.
    let mut suppress_next_announce = false;
    let mut retry_at: Option<NaiveDateTime> = None;

    while !cancel.is_cancelled() {
        // Register the wakeup waiter BEFORE reading settings so a
        // toggle racing this iteration cannot lose its signal
        // (`notify_waiters` has no permit memory).
        let notified = notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        let settings = state.store.settings_snapshot();
        let now = now_wall_clock();

        if !settings.auto_set_playlists {
            retry_at = None;
            last_emitted_next = None;
            suppress_next_announce = false;
            if !disabled_announced {
                disabled_announced = true;
                emit(AutoSettingPlaylistsChangedView {
                    success: true,
                    running: false,
                    message: AUTO_SET_DISABLED_MESSAGE.to_string(),
                });
            }
            tokio::select! {
                _ = &mut notified => {}
                _ = cancel.cancelled() => break,
            }
            continue;
        }
        disabled_announced = false;

        let stamp_next = next_auto_set_run_at(
            settings.last_auto_add_to_playlist,
            now,
            true,
        );
        let next = match (stamp_next, retry_at) {
            (Some(stamp), Some(retry)) => Some(stamp.max(retry)),
            (Some(stamp), None) => Some(stamp),
            (None, Some(retry)) => Some(retry),
            (None, None) => None,
        };
        let Some(next) = next else {
            suppress_next_announce = false;
            // Unreachable while enabled (stamp_next is always Some);
            // wait rather than spin if that ever changes.
            tokio::select! {
                _ = &mut notified => {}
                _ = cancel.cancelled() => break,
            }
            continue;
        };

        if next > now {
            if suppress_next_announce {
                // The scheduler's own run just completed and its
                // completion already announced this next time (or the
                // failure): record it silently so the completion
                // stays the last word.
                suppress_next_announce = false;
                last_emitted_next = Some(next);
            } else if last_emitted_next != Some(next) {
                last_emitted_next = Some(next);
                emit(AutoSettingPlaylistsChangedView {
                    success: true,
                    running: false,
                    message: next_auto_set_message(next),
                });
            }
            let wait = duration_until_auto_set(next, now);
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = &mut notified => {}
                _ = cancel.cancelled() => break,
            }
            continue;
        }

        // Due (next <= now): fire on the production endpoints.
        retry_at = None;
        last_emitted_next = None;
        suppress_next_announce = false;
        let outcome = run_auto_set_playlists_with_endpoints(
            &state,
            playlist_items_endpoint,
            videos_endpoint,
            add_endpoint,
            emit,
        )
        .await;
        match outcome {
            Ok(_) => {
                // Stamp advanced; the loop recomputes the next time
                // and records it silently — the completion event just
                // emitted already carries INF0018 naming that time,
                // and must remain the last word.
                suppress_next_announce = true;
            }
            Err(error) if error.starts_with(ALREADY_RUNNING_ERROR_PREFIX) => {
                // A manual run holds the claim: wait for its
                // completion signal, then recompute from the new
                // stamp (no immediate refire, no tight loop). The
                // wait uses the loop-top waiter — enabled BEFORE the
                // runner attempt — so a holder completion landing
                // between the failed claim and this select is caught,
                // not lost (fix round 1; a waiter registered here,
                // after the Err, would miss exactly that signal).
                if let Some(hook) = on_claim_failed {
                    hook();
                }
                tokio::select! {
                    _ = &mut notified => {}
                    _ = cancel.cancelled() => break,
                }
            }
            Err(_) => {
                // Pre-stamp failure (e.g. settings serialize): re-arm
                // at attempt-end + 12h WITHOUT stamping (documented
                // deviation from C# no-rearm-on-throw, design §4.3).
                // Still interruptible via notify/cancel above. The
                // runner's failure completion stays the last word:
                // record the retry next time silently on the next
                // iteration instead of announcing over it.
                let attempt_end = now_wall_clock();
                retry_at = Some(
                    attempt_end
                        .checked_add_signed(auto_set_interval())
                        .unwrap_or(attempt_end),
                );
                suppress_next_announce = true;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Auth + upload runner (Task 5)
// ---------------------------------------------------------------------------

pub type CommandError = String;

pub const UPLOAD_STARTING_EVENT: &str = "upload:starting";
pub const UPLOAD_FINISHED_EVENT: &str = "upload:finished";
pub const UPLOAD_BYTES_SENT_EVENT: &str = "upload:bytes-sent";
pub const UPLOAD_STATS_UPDATED_EVENT: &str = "upload:stats-updated";
pub const UPLOAD_RESUMABLE_SESSION_URI_SET_EVENT: &str = "upload:resumable-session-uri-set";
pub const UPLOAD_SESSION_STARTED_EVENT: &str = "upload:session-started";
pub const UPLOAD_SESSION_FINISHED_EVENT: &str = "upload:session-finished";
pub const UPLOAD_ADDED_EVENT: &str = "upload:added";
pub const ALREADY_RUNNING_ERROR_PREFIX: &str = "already-running";
pub const BROWSER_OPEN_ERROR: &str = "Unable to open the authorization page.";

const ACCOUNTS_GOOGLE_COM_HOST: &str = "accounts.google.com";

/// Validates that `url` parses and targets Google's accounts host.
/// The returned error is deliberately generic and never echoes the URL.
pub fn validate_accounts_google_auth_url(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| BROWSER_OPEN_ERROR.to_string())?;
    if parsed.host_str() != Some(ACCOUNTS_GOOGLE_COM_HOST) {
        return Err(BROWSER_OPEN_ERROR.to_string());
    }
    Ok(())
}

/// Opens Google's authorization URL in the system browser. Only the
/// OAuth authorization endpoint on `accounts.google.com` is accepted.
pub struct TauriBrowserOpener(pub tauri::AppHandle);

impl crate::youtube::BrowserOpener for TauriBrowserOpener {
    fn open(&self, url: &str) -> Result<(), crate::youtube::YoutubeError> {
        use tauri_plugin_opener::OpenerExt;

        validate_accounts_google_auth_url(url)
            .map_err(|_| crate::youtube::YoutubeError::auth(BROWSER_OPEN_ERROR))?;
        self.0
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|_| crate::youtube::YoutubeError::auth(BROWSER_OPEN_ERROR))?;
        Ok(())
    }
}

/// Maps the 0..1 stats progress fraction
/// (`UploadStatsSnapshot::total_progress_percentage`) to the 0..=100
/// integer percentage `ProgressBarState.progress` takes. The stats
/// side already guards its zero denominator; this clamps again
/// because the fraction is arithmetic-derived and can exceed 1.
/// `f32::clamp` propagates NaN, so NaN is mapped explicitly.
pub fn taskbar_progress_percent(pct: f32) -> u32 {
    if pct.is_nan() {
        return 0;
    }
    (pct.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// Best-effort taskbar progress on the `main` window. A missing
/// window, a dispatch failure, or a panic in the window layer is
/// ignored: same philosophy as [`safe_emit`], the taskbar display can
/// never abort or panic an upload session.
fn set_taskbar_progress<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    status: tauri::window::ProgressBarStatus,
    progress: Option<u64>,
) {
    use tauri::Manager;

    let app = app.clone();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_progress_bar(tauri::window::ProgressBarState {
                status: Some(status),
                progress,
            });
        }
    }));
}

/// Emits runner events as secret-free DTOs and mirrors upload stats
/// into the Windows taskbar progress bar. Emission failures and
/// panics from the Tauri event layer are ignored; an event can never
/// abort or panic an upload session.
pub struct TauriUploadEventSink(pub tauri::AppHandle);

impl crate::youtube::UploadEventSink for TauriUploadEventSink {
    fn emit(&self, event: crate::youtube::UploadEvent) {
        if let crate::youtube::UploadEvent::UploadStatsUpdated { stats } = &event {
            set_taskbar_progress(
                &self.0,
                tauri::window::ProgressBarStatus::Normal,
                Some(u64::from(taskbar_progress_percent(
                    stats.total_progress_percentage,
                ))),
            );
        }
        let (name, payload) = upload_event_to_emission(&event);
        safe_emit(&self.0, name, payload);
    }
}

/// One finished upload captured at the `UploadFinished` intercept
/// (design §4.2): every value the automation hooks need is frozen
/// here, so later edits cannot change a payload already decided and
/// an upload deleted after finishing still contributes its captured
/// entry. Paths are empty strings when the template (or its
/// automation settings) is absent; `status_name` is the PascalCase
/// `UplStatus` member name `UploadView` serializes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedRecord {
    pub guid: Uuid,
    pub file_path: String,
    pub status_name: String,
    pub template_guid: Option<Uuid>,
    pub template_name: Option<String>,
    pub enable_automation: bool,
    pub execute_after_each_path: String,
    pub execute_after_template_path: String,
    pub execute_after_all_path: String,
}

/// Session-scoped finished-upload records shared between the upload
/// decorator sink, the session sink (clears on session-started) and
/// the session-end callback. Callers wrap it in `Arc`.
pub struct AutomationSessionState {
    finished: std::sync::Mutex<Vec<FinishedRecord>>,
}

impl Default for AutomationSessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomationSessionState {
    pub fn new() -> Self {
        Self {
            finished: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub fn clear(&self) {
        lock_unpoisoned(&self.finished).clear();
    }

    pub fn records_snapshot(&self) -> Vec<FinishedRecord> {
        lock_unpoisoned(&self.finished).clone()
    }

    fn append_record(&self, record: FinishedRecord) {
        lock_unpoisoned(&self.finished).push(record);
    }

    fn records_for_template(&self, template_guid: Uuid) -> Vec<FinishedRecord> {
        lock_unpoisoned(&self.finished)
            .iter()
            .filter(|record| record.template_guid == Some(template_guid))
            .cloned()
            .collect()
    }
}

/// Decorator over the production upload sink: intercepts
/// `UploadFinished` to capture a [`FinishedRecord`], fire the
/// per-upload (`each`) and per-template (`template`) automation
/// hooks, then forwards every event to the inner sink unchanged
/// (including the taskbar stats handling inside
/// `TauriUploadEventSink`). Firing goes through `fire_and_forget`
/// threads, so a spacing wait never blocks the runner's emit;
/// intercept failures are traced best-effort and never panic or
/// swallow the event.
pub struct AutomationHookSink {
    inner: std::sync::Arc<dyn crate::youtube::UploadEventSink>,
    store: std::sync::Arc<crate::persistence::save::ContentStore>,
    tracer: std::sync::Arc<crate::tracer::Tracer>,
    executor: std::sync::Arc<crate::automation::AutomationExecutor>,
    session_state: std::sync::Arc<AutomationSessionState>,
}

impl AutomationHookSink {
    pub fn new(
        inner: std::sync::Arc<dyn crate::youtube::UploadEventSink>,
        store: std::sync::Arc<crate::persistence::save::ContentStore>,
        tracer: std::sync::Arc<crate::tracer::Tracer>,
        executor: std::sync::Arc<crate::automation::AutomationExecutor>,
        session_state: std::sync::Arc<AutomationSessionState>,
    ) -> Self {
        Self {
            inner,
            store,
            tracer,
            executor,
            session_state,
        }
    }

    fn intercept_finished(&self, upload_guid: Uuid) {
        let graph = self.store.graph_snapshot();
        let Some(upload) = graph.uploads_all.iter().find(|u| u.guid == upload_guid) else {
            // Documented deviation: an upload absent from the snapshot
            // (deleted mid-session) cannot be captured, so it stays
            // out of every hook payload. Traced, never fatal.
            self.tracer.trace(&format!(
                "AutomationHookSink: upload {upload_guid} not found in graph snapshot at UploadFinished intercept; skipping automation record"
            ));
            return;
        };
        let template = upload
            .template_id
            .and_then(|template_id| graph.template_by_id(&template_id));
        let settings = template.and_then(|t| t.automation_settings.as_ref());
        let record = FinishedRecord {
            guid: upload.guid,
            // C# payload keys use `FileInfo(upload.FilePath).FullName`:
            // absolutize at capture so relative stored paths key the
            // same under the exe-parent cwd the executor spawns in.
            file_path: absolute_path_string(std::path::Path::new(&upload.file_path)),
            status_name: upload.status.name().to_string(),
            template_guid: upload.template_id,
            template_name: template.map(|t| t.name.clone()),
            enable_automation: template.is_some_and(|t| t.enable_automation),
            execute_after_each_path: settings
                .and_then(|s| s.execute_after_each_path.clone())
                .unwrap_or_default(),
            execute_after_template_path: settings
                .and_then(|s| s.execute_after_template_path.clone())
                .unwrap_or_default(),
            execute_after_all_path: settings
                .and_then(|s| s.execute_after_all_path.clone())
                .unwrap_or_default(),
        };
        self.session_state.append_record(record.clone());

        if record.enable_automation && !record.execute_after_each_path.trim().is_empty() {
            self.executor.fire_and_forget(
                self.store.clone(),
                self.tracer.clone(),
                record.execute_after_each_path.clone(),
                "each".to_string(),
                None,
                vec![(record.file_path.clone(), record.status_name.clone())],
            );
        }

        if record.enable_automation && !record.execute_after_template_path.trim().is_empty() {
            if let Some(template_guid) = record.template_guid {
                // C# `uploadFinished` predicate: every upload of this
                // template is no longer ReadyForUpload (Paused and
                // Failed count as done).
                let all_done = graph
                    .uploads_all
                    .iter()
                    .filter(|u| u.template_id == Some(template_guid))
                    .all(|u| u.status != crate::domain::enums::UplStatus::ReadyForUpload);
                if all_done {
                    let uploaded_files = self
                        .session_state
                        .records_for_template(template_guid)
                        .iter()
                        .map(|r| (r.file_path.clone(), r.status_name.clone()))
                        .collect();
                    self.executor.fire_and_forget(
                        self.store.clone(),
                        self.tracer.clone(),
                        record.execute_after_template_path.clone(),
                        "template".to_string(),
                        record.template_name.clone(),
                        uploaded_files,
                    );
                }
            }
        }
    }
}

impl crate::youtube::UploadEventSink for AutomationHookSink {
    fn emit(&self, event: crate::youtube::UploadEvent) {
        if let crate::youtube::UploadEvent::UploadFinished { upload_guid } = event {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.intercept_finished(upload_guid);
            }));
            if outcome.is_err() {
                self.tracer.trace(&format!(
                    "AutomationHookSink: intercept of UploadFinished for {upload_guid} failed; forwarding event anyway"
                ));
            }
        }
        self.inner.emit(event);
    }
}

fn safe_emit<R, S>(app: &tauri::AppHandle<R>, event: &str, payload: S)
where
    R: tauri::Runtime,
    S: serde::Serialize + Clone,
{
    let app = app.clone();
    let event = event.to_string();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _ = app.emit(event.as_str(), payload);
    }));
}

fn serialized_payload<S: serde::Serialize>(payload: S) -> serde_json::Value {
    serde_json::to_value(payload).unwrap_or(serde_json::Value::Null)
}

/// Pure runner-event conversion. Names + payloads mirror `dto.rs`;
/// no session URI, credential, token, or other secret is read.
pub fn upload_event_to_emission(
    event: &crate::youtube::UploadEvent,
) -> (&'static str, serde_json::Value) {
    use crate::youtube::UploadEvent;

    match event {
        UploadEvent::UploadStarting { upload_guid } => (
            UPLOAD_STARTING_EVENT,
            serialized_payload(UploadStartingDto {
                upload_guid: *upload_guid,
            }),
        ),
        UploadEvent::UploadFinished { upload_guid } => (
            UPLOAD_FINISHED_EVENT,
            serialized_payload(UploadFinishedDto {
                upload_guid: *upload_guid,
            }),
        ),
        UploadEvent::UploadBytesSent {
            upload_guid,
            bytes_sent,
        } => (
            UPLOAD_BYTES_SENT_EVENT,
            serialized_payload(UploadBytesSentDto {
                upload_guid: *upload_guid,
                bytes_sent: *bytes_sent,
            }),
        ),
        UploadEvent::UploadStatsUpdated { stats } => (
            UPLOAD_STATS_UPDATED_EVENT,
            serialized_payload(UploadStatsDto::from_snapshot(stats)),
        ),
        UploadEvent::ResumableSessionUriSet { upload_guid } => (
            UPLOAD_RESUMABLE_SESSION_URI_SET_EVENT,
            serialized_payload(ResumableSessionUriSetDto {
                upload_guid: *upload_guid,
            }),
        ),
    }
}

/// Command-layer session events, synthesized exactly once per accepted
/// `start_uploads`. Separate from per-upload runner events.
pub trait SessionEventSink: Send + Sync {
    fn session_started(&self);
    fn session_finished(&self, payload: UploaderResultDto);
}

struct TauriSessionEventSink<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    automation_state: std::sync::Arc<AutomationSessionState>,
}

impl<R: tauri::Runtime> SessionEventSink for TauriSessionEventSink<R> {
    fn session_started(&self) {
        // New session, clean slate: finished records never leak
        // across sessions (C# clears `finishedUploads` at start).
        self.automation_state.clear();
        set_taskbar_progress(&self.app, tauri::window::ProgressBarStatus::Normal, Some(0));
        safe_emit(
            &self.app,
            UPLOAD_SESSION_STARTED_EVENT,
            SessionStartedDto::default(),
        );
    }

    fn session_finished(&self, payload: UploaderResultDto) {
        // Deliberately does NOT reset the taskbar: `TaskbarResetGuard`
        // owns reset exclusively (RAII, panic-unwind safe).
        safe_emit(&self.app, UPLOAD_SESSION_FINISHED_EVENT, payload);
    }
}

/// RAII taskbar reset scoped to one upload session. Created in the
/// `start_uploads` spawn before [`run_upload_session_with`]; `Drop`
/// hides the progress bar (`None`) on every exit path, including
/// panic unwind. Reset failures are ignored: `Drop` must never panic.
struct TaskbarResetGuard<R: tauri::Runtime>(tauri::AppHandle<R>);

impl<R: tauri::Runtime> Drop for TaskbarResetGuard<R> {
    fn drop(&mut self) {
        set_taskbar_progress(&self.0, tauri::window::ProgressBarStatus::None, None);
    }
}

/// Single command-layer claim. Created only after checking `claim`;
/// `Drop` releases it on success, `Err`, panic, or early return.
pub struct SessionClaimGuard {
    claim: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl SessionClaimGuard {
    pub fn try_acquire(claim: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Option<Self> {
        claim
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .ok()
            .map(|_| Self { claim })
    }
}

impl Drop for SessionClaimGuard {
    fn drop(&mut self) {
        self.claim.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

fn already_running_error() -> String {
    format!("{ALREADY_RUNNING_ERROR_PREFIX}: an upload session is already active")
}

/// Test-only spawner for `test_state` executors: launches nothing,
/// so no test can ever spawn a real process through
/// `AppState.automation_executor` (production uses `CommandSpawner`).
#[cfg(test)]
struct NoopProcessSpawner;

#[cfg(test)]
impl crate::automation::ProcessSpawner for NoopProcessSpawner {
    fn spawn(
        &self,
        _exe: &std::path::Path,
        _arg: &std::path::Path,
        _cwd: &std::path::Path,
    ) -> Result<(), String> {
        Ok(())
    }
}

/// Test-only automation executor (never `CommandSpawner`).
#[cfg(test)]
fn noop_automation_executor() -> std::sync::Arc<crate::automation::AutomationExecutor> {
    std::sync::Arc::new(crate::automation::AutomationExecutor::new(
        std::sync::Arc::new(NoopProcessSpawner),
    ))
}

/// Pure gate + spawn seam. `start` (which production uses to spawn)
/// runs only when the command-layer claim was acquired. On rejection
/// it is never called, so no session events can be emitted.
pub fn start_uploads_with<F>(
    session_claim: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    start: F,
) -> Result<StartUploadsAck, String>
where
    F: FnOnce(SessionClaimGuard),
{
    let claim_guard = SessionClaimGuard::try_acquire(std::sync::Arc::clone(session_claim))
        .ok_or_else(already_running_error)?;
    start(claim_guard);
    Ok(StartUploadsAck { accepted: true })
}

/// Converts a successful runner result; `data_sent` is exactly C#
/// `UploaderResult.DataSent`, `upload_stopped` comes from the runner.
pub fn session_finished_for_runner_result(
    result: crate::youtube::UploaderResult,
    upload_stopped: bool,
) -> UploaderResultDto {
    let result_kind = match result {
        crate::youtube::UploaderResult::NothingDone => UploaderResultKind::NothingDone,
        crate::youtube::UploaderResult::NoDataSent => UploaderResultKind::NoDataSent,
        crate::youtube::UploaderResult::DataSent => UploaderResultKind::DataSent,
    };
    UploaderResultDto {
        result: result_kind,
        data_sent: result == crate::youtube::UploaderResult::DataSent,
        upload_stopped,
    }
}

/// Converts runner `Err` without losing session-finished. `PersistFailed`
/// and `ScheduleFailed` are reachable only in the runner's `data_sent`
/// branch; `result=DataSent` reflects bytes sent, not session success
/// (session failure itself has no separate `UploaderResult` variant).
/// `AlreadyRunning` maps to `NoDataSent`, `data_sent=false`.
pub fn session_finished_for_runner_error(
    error: &crate::youtube::UploadRunnerError,
    upload_stopped: bool,
) -> UploaderResultDto {
    match error {
        crate::youtube::UploadRunnerError::AlreadyRunning => UploaderResultDto {
            result: UploaderResultKind::NoDataSent,
            data_sent: false,
            upload_stopped,
        },
        crate::youtube::UploadRunnerError::PersistFailed(_)
        | crate::youtube::UploadRunnerError::ScheduleFailed(_) => UploaderResultDto {
            result: UploaderResultKind::DataSent,
            data_sent: true,
            upload_stopped,
        },
    }
}

/// Context handed to the session-end hook after `session_finished`
/// has been emitted, while the command-layer claim is still held.
/// On the runner-error path `result` is derived from the error kind
/// directly (`PersistFailed`/`ScheduleFailed` -> `DataSent`, mirroring
/// the emitted payload; `AlreadyRunning` -> `NothingDone`, so the
/// finals gate suppresses hooks by construction rather than relying
/// on the empty-record invariant. The emitted payload itself is
/// unchanged: `AlreadyRunning` still serializes as `NoDataSent`).
pub struct SessionEndContext {
    pub result: crate::youtube::UploaderResult,
    pub upload_stopped: bool,
}

fn uploader_result_of(payload: &UploaderResultDto) -> crate::youtube::UploaderResult {
    match payload.result {
        UploaderResultKind::NothingDone => crate::youtube::UploaderResult::NothingDone,
        UploaderResultKind::NoDataSent => crate::youtube::UploaderResult::NoDataSent,
        UploaderResultKind::DataSent => crate::youtube::UploaderResult::DataSent,
    }
}

/// Final automation hooks (C# `executelFinalAutomationExecutions`):
/// gated on `result != NothingDone && !upload_stopped`. First the
/// abort-template hook per distinct template that still has a
/// `ReadyForUpload` upload in a fresh snapshot (payload from the
/// captured records of that template, `templateName` set); then the
/// `all` hook once per distinct executable path across all records
/// (payload = every record, no template name). Gate fields come
/// from the captured records. Decision-making runs synchronously
/// here (the caller holds the session claim); the firing itself is
/// fire-and-forget so spacing waits never block the session.
pub fn fire_final_automation_hooks(
    store: &std::sync::Arc<crate::persistence::save::ContentStore>,
    tracer: &std::sync::Arc<crate::tracer::Tracer>,
    executor: &std::sync::Arc<crate::automation::AutomationExecutor>,
    session_state: &AutomationSessionState,
    context: &SessionEndContext,
) {
    if context.result == crate::youtube::UploaderResult::NothingDone || context.upload_stopped {
        return;
    }
    let records = session_state.records_snapshot();
    if records.is_empty() {
        return;
    }
    let graph = store.graph_snapshot();

    // Distinct templates with finished records, first-seen order.
    let mut template_guids: Vec<Uuid> = Vec::new();
    for record in &records {
        if let Some(template_guid) = record.template_guid {
            if !template_guids.contains(&template_guid) {
                template_guids.push(template_guid);
            }
        }
    }

    for template_guid in &template_guids {
        let template_records: Vec<&FinishedRecord> = records
            .iter()
            .filter(|record| record.template_guid == Some(*template_guid))
            .collect();
        let Some(first) = template_records.first() else {
            continue;
        };
        if !first.enable_automation || first.execute_after_template_path.trim().is_empty() {
            continue;
        }
        let ready_remaining = graph.uploads_all.iter().any(|upload| {
            upload.template_id == Some(*template_guid)
                && upload.status == crate::domain::enums::UplStatus::ReadyForUpload
        });
        if !ready_remaining {
            continue;
        }
        let uploaded_files = template_records
            .iter()
            .map(|record| (record.file_path.clone(), record.status_name.clone()))
            .collect();
        executor.fire_and_forget(
            store.clone(),
            tracer.clone(),
            first.execute_after_template_path.clone(),
            "template".to_string(),
            first.template_name.clone(),
            uploaded_files,
        );
    }

    // `all`: one firing per distinct executable path across all
    // records (the same exe configured on several templates fires
    // once, with every record in the payload). Dedupe keys on the
    // absolutized path (C# `FileInfo.FullName`, ordinal case-sensitive
    // compare — no lowercasing), matching the executor's spawn-time
    // absolutization so relative/absolute spellings of one exe dedupe.
    let mut all_exe_keys: Vec<String> = Vec::new();
    let mut all_exes: Vec<String> = Vec::new();
    for record in &records {
        if record.enable_automation && !record.execute_after_all_path.trim().is_empty() {
            let key = absolute_path_string(std::path::Path::new(&record.execute_after_all_path));
            if !all_exe_keys.contains(&key) {
                all_exe_keys.push(key);
                all_exes.push(record.execute_after_all_path.clone());
            }
        }
    }
    if !all_exes.is_empty() {
        let uploaded_files: Vec<(String, String)> = records
            .iter()
            .map(|record| (record.file_path.clone(), record.status_name.clone()))
            .collect();
        for exe_path in all_exes {
            executor.fire_and_forget(
                store.clone(),
                tracer.clone(),
                exe_path,
                "all".to_string(),
                None,
                uploaded_files.clone(),
            );
        }
    }
}

/// Session ordering + exactly-once + claim-release core. The `run`
/// output remains the raw runner `Result`; both `Ok` and `Err` are
/// converted to one session-finished payload. After that emission —
/// and before `_claim_guard` drops — `on_session_end` (when given)
/// runs inside the claim, so final-hook traversal cannot race a new
/// session. `_claim_guard` releases on every normal and panic-unwind
/// exit; a panicking hook is caught and swallowed.
pub async fn run_upload_session_with<E, F, Fut, U>(
    events: &E,
    claim_guard: SessionClaimGuard,
    run: F,
    upload_stopped: U,
    on_session_end: Option<&(dyn Fn(&SessionEndContext) + Sync)>,
) -> UploaderResultDto
where
    E: SessionEventSink + ?Sized,
    F: FnOnce() -> Fut,
    Fut: std::future::Future<
            Output = Result<crate::youtube::UploaderResult, crate::youtube::UploadRunnerError>,
        >,
    U: FnOnce() -> bool,
{
    let _claim_guard = claim_guard;
    events.session_started();
    let runner_result = run().await;
    let stopped = upload_stopped();
    let (payload, result) = match runner_result {
        Ok(result) => (session_finished_for_runner_result(result, stopped), result),
        Err(error) => {
            let payload = session_finished_for_runner_error(&error, stopped);
            // Context result derives from the error kind directly:
            // AlreadyRunning -> NothingDone (payload stays NoDataSent).
            let result = match &error {
                crate::youtube::UploadRunnerError::AlreadyRunning => {
                    crate::youtube::UploaderResult::NothingDone
                }
                _ => uploader_result_of(&payload),
            };
            (payload, result)
        }
    };
    events.session_finished(payload);
    if let Some(hook) = on_session_end {
        let context = SessionEndContext {
            result,
            upload_stopped: stopped,
        };
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook(&context)));
    }
    payload
}

// ---------------------------------------------------------------------------
// Phase 6c Task 3: post-upload action execution
// ---------------------------------------------------------------------------

/// Production postpone poll interval (C# `Task.Delay(300000)` in
/// `doPostUploadTasks`).
const POST_UPLOAD_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(300);

/// Production common tail after dispatch (C# `Task.Delay(10000)`
/// before the taskbar reset; skipped for `Close` and for a wait
/// cancelled during postponing).
const POST_UPLOAD_TAIL_DURATION: std::time::Duration = std::time::Duration::from_secs(10);

/// Live reads of the post-upload session state needed by the
/// detached execution task.
///
/// The production implementation ([`ManagedPostUploadStateAccess`])
/// looks the managed `AppState` up through the `AppHandle` on EVERY
/// access, because the non-`Arc` post-upload fields
/// (`post_upload_action`, `postpone_post_upload_action`,
/// `pending_post_upload`, `session_generation`) exist only on the
/// managed instance — a cloned/shadow `AppState` would read stale
/// copies. Tests use the direct `AppState` implementation.
trait PostUploadStateAccess: Send + Sync {
    fn post_upload_action(&self) -> PostUploadAction;
    fn postpone_post_upload_action_enabled(&self) -> bool;
    /// The persisted process-name setting, read from the store
    /// snapshot. The execution task reads it ONCE before the
    /// postpone loop (C# parity) and never re-reads it inside.
    fn postpone_process_name_setting(&self) -> Option<String>;
    fn session_claim_held(&self) -> bool;
    fn session_generation(&self) -> u64;
    /// Clears the pending slot only when the generation still
    /// matches the one captured at registration (see
    /// [`clear_pending_post_upload_if_generation`]).
    fn clear_pending_post_upload_if_generation(&self, registered_generation: u64);
    fn trace_post_upload(&self, message: &str);
}

/// Clears the pending slot only if the session generation is still
/// the one captured at registration. `CancellationToken` has no
/// reliable identity comparison, so the generation serves as the
/// ownership proof: a task superseded by a new session (which bumps
/// the generation and clears the slot itself) must never clear a
/// newer task's registration, while a task that finishes within its
/// own generation always owns the slot it registered.
fn clear_pending_post_upload_if_generation(state: &AppState, registered_generation: u64) {
    let mut slot = lock_unpoisoned(&state.pending_post_upload);
    if state
        .session_generation
        .load(std::sync::atomic::Ordering::SeqCst)
        == registered_generation
    {
        *slot = None;
    }
}

impl PostUploadStateAccess for AppState {
    fn post_upload_action(&self) -> PostUploadAction {
        *lock_unpoisoned(&self.post_upload_action)
    }

    fn postpone_post_upload_action_enabled(&self) -> bool {
        self.postpone_post_upload_action
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    fn postpone_process_name_setting(&self) -> Option<String> {
        self.store
            .settings_snapshot()
            .postpone_post_upload_action_process_name
    }

    fn session_claim_held(&self) -> bool {
        self.session_claim.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn session_generation(&self) -> u64 {
        self.session_generation
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    fn clear_pending_post_upload_if_generation(&self, registered_generation: u64) {
        clear_pending_post_upload_if_generation(self, registered_generation);
    }

    fn trace_post_upload(&self, message: &str) {
        self.tracer.trace(message);
    }
}

/// Production state access for the detached post-upload task: every
/// method re-looks-up the managed `AppState` via the `AppHandle`
/// (`try_state`), so reads always see the live values the commands
/// (and a new session start) mutate. A missing managed state cannot
/// happen in production; the fallbacks fail safe (no dispatch:
/// action `None`, claim held).
struct ManagedPostUploadStateAccess<R: tauri::Runtime>(tauri::AppHandle<R>);

impl<R: tauri::Runtime> PostUploadStateAccess for ManagedPostUploadStateAccess<R> {
    fn post_upload_action(&self) -> PostUploadAction {
        self.0
            .try_state::<AppState>()
            .map_or(PostUploadAction::None, |state| {
                *lock_unpoisoned(&state.inner().post_upload_action)
            })
    }

    fn postpone_post_upload_action_enabled(&self) -> bool {
        self.0
            .try_state::<AppState>()
            .is_some_and(|state| state.inner().postpone_post_upload_action_enabled())
    }

    fn postpone_process_name_setting(&self) -> Option<String> {
        self.0
            .try_state::<AppState>()
            .and_then(|state| state.inner().postpone_process_name_setting())
    }

    fn session_claim_held(&self) -> bool {
        self.0
            .try_state::<AppState>()
            .map_or(true, |state| state.inner().session_claim_held())
    }

    fn session_generation(&self) -> u64 {
        self.0
            .try_state::<AppState>()
            .map_or(u64::MAX, |state| state.inner().session_generation())
    }

    fn clear_pending_post_upload_if_generation(&self, registered_generation: u64) {
        if let Some(state) = self.0.try_state::<AppState>() {
            clear_pending_post_upload_if_generation(state.inner(), registered_generation);
        }
    }

    fn trace_post_upload(&self, message: &str) {
        if let Some(state) = self.0.try_state::<AppState>() {
            state.inner().tracer.trace(message);
        }
    }
}

/// A registered pending post-upload task: its cancellation token
/// (also stored in the `pending_post_upload` slot) and the session
/// generation captured at registration.
struct PendingPostUploadAction {
    token: tokio_util::sync::CancellationToken,
    generation: u64,
}

/// Gate + slot registration for the detached post-upload task.
/// Returns `Some` only when the gate passes (action selected,
/// `data_sent`, session not stopped) AND the pending slot is free;
/// the token is stored in the slot before returning. Callers invoke
/// this from the session-end callback while the session claim is
/// still held, so no new session can slip between the session
/// finishing and the registration (design §4.1).
fn register_pending_post_upload_action(
    state: &AppState,
    context: &SessionEndContext,
) -> Option<PendingPostUploadAction> {
    if context.result != crate::youtube::UploaderResult::DataSent || context.upload_stopped {
        return None;
    }
    if *lock_unpoisoned(&state.post_upload_action) == PostUploadAction::None {
        return None;
    }
    let mut slot = lock_unpoisoned(&state.pending_post_upload);
    if slot.is_some() {
        return None;
    }
    let token = tokio_util::sync::CancellationToken::new();
    let generation = state
        .session_generation
        .load(std::sync::atomic::Ordering::SeqCst);
    *slot = Some(token.clone());
    Some(PendingPostUploadAction { token, generation })
}

/// Injectable seams of [`execute_post_upload_action`]: the OS
/// executor, the `Close` flush→exit sequence (two recording-capable
/// closures pin the flush-before-exit order in tests without
/// exiting the test process), the taskbar setter, and the poll/tail
/// durations (production: 5 minutes / 10 seconds; tests: ms-scale).
struct PostUploadDeps<'a> {
    executor: &'a (dyn crate::os_windows::PostUploadOsExecutor + 'a),
    flush_pending_saves: Box<dyn Fn() + Send + Sync>,
    exit_app: Box<dyn Fn() + Send + Sync>,
    set_taskbar_progress: Box<dyn Fn(tauri::window::ProgressBarStatus, Option<u64>) + Send + Sync>,
    poll_interval: std::time::Duration,
    tail_duration: std::time::Duration,
}

/// Postpone wait (design §4.2): while the configured process exists,
/// sleep `poll_interval` (cancellable) and re-check. The setting is
/// read once, before the loop (C# `:820-824`); the postpone toggle
/// likewise is not re-read inside. Returns `true` when cancelled —
/// the caller then exits silently with no dispatch and no tail.
async fn wait_out_postponed_process<S: PostUploadStateAccess>(
    state: &S,
    token: &tokio_util::sync::CancellationToken,
    deps: &PostUploadDeps<'_>,
) -> bool {
    if !state.postpone_post_upload_action_enabled() {
        return false;
    }
    let Some(setting) = state.postpone_process_name_setting() else {
        return false;
    };
    if setting.trim().is_empty() {
        return false;
    }
    let process_name = crate::os_windows::strip_process_name(&setting);
    loop {
        if token.is_cancelled() {
            return true;
        }
        if !deps.executor.process_exists(&process_name) {
            return false;
        }
        tokio::select! {
            _ = tokio::time::sleep(deps.poll_interval) => {}
            _ = token.cancelled() => return true,
        }
    }
}

/// Body of the detached post-upload task:
///
/// 1. postpone wait (cancellable; cancellation exits silently —
///    no dispatch, no tail);
/// 2. re-read the action and dispatch only after re-validation
///    (token not cancelled AND session claim free — the claim
///    check is the belt-and-suspenders equivalent of C#'s post-loop
///    `Idle` re-check; a new session start already cancels the
///    token, so the re-read action is the live selection);
/// 3. common tail (plain, uncancellable sleep), then a taskbar
///    reset guarded by generation equality — for `FlashTaskbar`
///    compared against the generation captured at flash-set time,
///    otherwise against the registration generation — so a stale
///    task never hides a new session's progress. `Close` skips the
///    tail because the app is exiting (C# parity);
/// 4. slot cleanup, only when the generation still matches the
///    registration one (see
///    [`clear_pending_post_upload_if_generation`]).
///
/// Executor failures are traced only; execution continues to the
/// tail and cleanup (C# parity).
async fn execute_post_upload_action<S: PostUploadStateAccess>(
    state: &S,
    token: &tokio_util::sync::CancellationToken,
    registered_generation: u64,
    deps: &PostUploadDeps<'_>,
) {
    let cancelled = wait_out_postponed_process(state, token, deps).await;
    if !cancelled {
        let action = state.post_upload_action();
        let may_dispatch = action != PostUploadAction::None
            && !token.is_cancelled()
            && !state.session_claim_held();
        let mut flash_generation: Option<u64> = None;
        let mut dispatched_close = false;
        if may_dispatch {
            match action {
                PostUploadAction::SleepMode => {
                    if let Err(error) = deps.executor.suspend(false) {
                        state.trace_post_upload(&format!(
                            "Post-upload action SleepMode failed: {error}"
                        ));
                    }
                }
                PostUploadAction::Hibernate => {
                    if let Err(error) = deps.executor.suspend(true) {
                        state.trace_post_upload(&format!(
                            "Post-upload action Hibernate failed: {error}"
                        ));
                    }
                }
                PostUploadAction::Shutdown => {
                    if let Err(error) = deps.executor.shutdown() {
                        state.trace_post_upload(&format!(
                            "Post-upload action Shutdown failed: {error}"
                        ));
                    }
                }
                PostUploadAction::Close => {
                    (deps.flush_pending_saves)();
                    (deps.exit_app)();
                    dispatched_close = true;
                }
                PostUploadAction::FlashTaskbar => {
                    flash_generation = Some(state.session_generation());
                    (deps.set_taskbar_progress)(
                        tauri::window::ProgressBarStatus::Paused,
                        Some(100),
                    );
                }
                PostUploadAction::None => {}
            }
        }
        if !dispatched_close {
            tokio::time::sleep(deps.tail_duration).await;
            let expected_generation = flash_generation.unwrap_or(registered_generation);
            if state.session_generation() == expected_generation {
                (deps.set_taskbar_progress)(tauri::window::ProgressBarStatus::None, None);
            }
        }
    }
    state.clear_pending_post_upload_if_generation(registered_generation);
}

/// Production detached post-upload task. Reads all session state
/// through the managed-state lookup (never a cloned `AppState`),
/// flushes the managed state's pending saves before exiting for
/// `Close`, and drives the taskbar through the 6a helper.
async fn run_detached_post_upload_action<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    token: tokio_util::sync::CancellationToken,
    registered_generation: u64,
) {
    let executor = crate::os_windows::OsPostUploadExecutor;
    let flush_app = app.clone();
    let flush = move || {
        if let Some(state) = flush_app.try_state::<AppState>() {
            crate::flush_pending_saves(state.inner());
        }
    };
    let exit_app = app.clone();
    let exit = move || exit_app.exit(0);
    let bar_app = app.clone();
    let set_taskbar = move |status: tauri::window::ProgressBarStatus, progress: Option<u64>| {
        set_taskbar_progress(&bar_app, status, progress);
    };
    let deps = PostUploadDeps {
        executor: &executor,
        flush_pending_saves: Box::new(flush),
        exit_app: Box::new(exit),
        set_taskbar_progress: Box::new(set_taskbar),
        poll_interval: POST_UPLOAD_POLL_INTERVAL,
        tail_duration: POST_UPLOAD_TAIL_DURATION,
    };
    let state = ManagedPostUploadStateAccess(app);
    execute_post_upload_action(&state, &token, registered_generation, &deps).await;
}

/// Shared hand-off slot for a claim-held registration: the
/// session-end hook stores the pending action here; the
/// `start_uploads` spawn frame takes it and spawns the detached
/// task only after session teardown (sleep inhibition and taskbar
/// guard dropped).
type PendingPostUploadStash =
    std::sync::Arc<std::sync::Mutex<Option<PendingPostUploadAction>>>;

/// Claim-held registration into the spawn-frame stash: runs the
/// registration gate + slot insert (token generation unchanged)
/// and stores the pending action for the spawn frame instead of
/// spawning immediately. Returns whether a pending action was
/// stashed.
fn stash_pending_post_upload_action(
    state: &AppState,
    context: &SessionEndContext,
    stash: &PendingPostUploadStash,
) -> bool {
    match register_pending_post_upload_action(state, context) {
        Some(pending) => {
            *lock_unpoisoned(stash) = Some(pending);
            true
        }
        None => false,
    }
}

/// Registers the pending post-upload action into the stash,
/// reading the managed state via the `AppHandle`. Called from the
/// session-end callback (after the final automation hooks, while
/// the claim is still held); the detached task is spawned later
/// by the spawn frame (see
/// [`spawn_pending_post_upload_after_teardown`]).
fn register_post_upload_action_to_stash<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    context: &SessionEndContext,
    stash: &PendingPostUploadStash,
) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    stash_pending_post_upload_action(state.inner(), context, stash);
}

/// Spawns the stashed detached post-upload task AFTER session
/// teardown. The caller has already awaited
/// `run_upload_session_with`, so its claim guard has dropped.
/// This helper explicitly drops the sleep-inhibition handle
/// (signal + join) first and the taskbar reset guard second,
/// and only then takes the pending action out of the stash and
/// invokes `spawn_detached` — the detached worker can therefore
/// never race the claim release, the inhibition-thread join, or
/// the unconditional taskbar reset to `None`.
///
/// Gap safety: registration (claim-held) and spawn are separated
/// by the claim release. A new session starting in that gap
/// acquires the claim, bumps the generation, and cancels the
/// slot token, so the spawned task dispatch-suppresses on
/// token/claim and tail-reset-suppresses on generation. If the
/// spawn frame itself unwinds (panic) before this call, the
/// stash is dropped with the frame and no action fires —
/// fail-safe, no action.
fn spawn_pending_post_upload_after_teardown<SleepGuard, TaskbarGuard, Spawn>(
    sleep_inhibition: SleepGuard,
    taskbar_guard: TaskbarGuard,
    stash: &PendingPostUploadStash,
    spawn_detached: Spawn,
) where
    Spawn: FnOnce(PendingPostUploadAction),
{
    drop(sleep_inhibition);
    drop(taskbar_guard);
    if let Some(pending) = lock_unpoisoned(stash).take() {
        spawn_detached(pending);
    }
}

/// New-session start bookkeeping (design §4.1): bump the session
/// generation and cancel + clear any pending post-upload task.
/// Invoked in `start_uploads` only AFTER the claim was acquired —
/// only the claim holder may cancel — and before the runner task
/// is spawned. The token is taken under the lock and cancelled
/// after the guard drops (the toggle-off pattern of
/// `set_postpone_post_upload_action_impl`).
fn cancel_pending_post_upload_at_new_session_start(state: &AppState) {
    state
        .session_generation
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let pending = lock_unpoisoned(&state.pending_post_upload).take();
    if let Some(token) = pending {
        token.cancel();
    }
}

/// `sign_in` cancel-registry registration. Check + insert happens
/// synchronously before any service call; `Drop` removes the entry on
/// every return, error, cancellation, or panic unwind. Duplicate
/// registration is rejected before calling `AuthService`.
pub struct SignInRegistration<'a> {
    registry:
        &'a std::sync::Mutex<std::collections::HashMap<Uuid, tokio_util::sync::CancellationToken>>,
    account_guid: Uuid,
}

impl<'a> SignInRegistration<'a> {
    pub fn register(
        registry: &'a std::sync::Mutex<
            std::collections::HashMap<Uuid, tokio_util::sync::CancellationToken>,
        >,
        account_guid: Uuid,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Self, String> {
        let mut registry_guard = lock_unpoisoned(registry);
        if registry_guard.contains_key(&account_guid) {
            return Err("sign-in already in progress for this account".to_string());
        }
        registry_guard.insert(account_guid, cancel);
        drop(registry_guard);
        Ok(Self {
            registry,
            account_guid,
        })
    }
}

fn lock_unpoisoned<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Drop for SignInRegistration<'_> {
    fn drop(&mut self) {
        lock_unpoisoned(self.registry).remove(&self.account_guid);
    }
}

/// Interactive OAuth sign-in for `account_guid`. Async and awaited;
/// duplicate per-account registration is rejected before calling
/// `AuthService`. Cancellation is registered under the same key and
/// `cancel_sign_in` can cancel/remove it. All registry insertions are
/// removed on success and error.
#[tauri::command]
pub async fn sign_in(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    account_guid: Uuid,
) -> Result<(), CommandError> {
    let cancel = tokio_util::sync::CancellationToken::new();
    let _registration =
        SignInRegistration::register(&state.sign_in_cancel, account_guid, cancel.clone())?;
    let opener = TauriBrowserOpener(app);
    let result = state
        .auth
        .sign_in(state.store.as_ref(), account_guid, &opener, cancel)
        .await;
    result.map_err(|error| error.to_string())
}

/// Cancels + removes a pending sign-in; no-op when absent.
pub fn cancel_sign_in_impl(state: &AppState, account_guid: Uuid) {
    let cancel = lock_unpoisoned(&state.sign_in_cancel).remove(&account_guid);
    if let Some(cancel) = cancel {
        cancel.cancel();
    }
}

#[tauri::command]
pub fn cancel_sign_in(state: tauri::State<'_, AppState>, account_guid: Uuid) {
    cancel_sign_in_impl(state.inner(), account_guid);
}

/// Signs out `account_guid`, clearing the active refresh token and
/// cached access token; persists the account list through `AuthService`.
pub fn sign_out_impl(state: &AppState, account_guid: Uuid) -> Result<(), String> {
    crate::youtube::sign_out(
        state.store.as_ref(),
        account_guid,
        state.token_service.as_ref(),
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn sign_out(state: tauri::State<'_, AppState>, account_guid: Uuid) -> Result<(), CommandError> {
    sign_out_impl(state.inner(), account_guid)
}

// ---------------------------------------------------------------------------
// Phase 6d Task 2: folder-watch consumer loop
// ---------------------------------------------------------------------------

/// Outcome of one write-ready probe (design §4.2, C# BUG-08 parity):
/// the file can be opened for reading, it is still locked by the
/// writer, or it has vanished (missing / not found).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteReady {
    Ready,
    Locked,
    Vanished,
}

/// Production write-ready attempts before a locked file is skipped
/// (design §4.2: 最大10回).
pub const WATCH_WRITE_READY_ATTEMPTS: usize = 10;

/// Production interval between write-ready attempts (design §4.2:
/// 本番30秒). Tests inject a short interval.
pub const WATCH_WRITE_READY_INTERVAL: std::time::Duration =
    std::time::Duration::from_secs(30);

/// Production [`WriteReady`] probe: try opening the file for
/// reading. `NotFound` maps to [`WriteReady::Vanished`]; every other
/// open failure maps to [`WriteReady::Locked`].
pub fn production_write_ready(path: &std::path::Path) -> WriteReady {
    match std::fs::OpenOptions::new().read(true).open(path) {
        Ok(_) => WriteReady::Ready,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => WriteReady::Vanished,
        Err(_) => WriteReady::Locked,
    }
}

/// Outcome of processing one intake path in the watch consumer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchIntakeOutcome {
    /// Intake ran (or the path was cleanly dropped: non-file, no
    /// subscriber, vanished, retries exhausted, no account).
    Consumed,
    /// Consumer cancellation interrupted processing; the loop must
    /// exit now.
    Cancelled,
}

/// State access for the folder-watch consumer (design §4.2 managed
/// state rule): production looks the managed `AppState` up through
/// the `AppHandle` on EVERY call ([`ManagedWatchConsumerAccess`]),
/// because the session claim and resume toggle live only on the
/// managed instance — a cloned/shadow `AppState` would diverge.
/// Tests use a recording double over a direct `AppState`.
pub trait WatchConsumerAccess: Send + Sync {
    fn matching_subscribers(&self, path: &std::path::Path) -> Vec<Uuid>;
    fn first_account(&self) -> Option<Uuid>;
    fn add_watched_file(
        &self,
        path: &std::path::Path,
        fallback_account_id: Uuid,
    ) -> Result<AddFilesOutput, String>;
    fn emit_upload_added(&self, view: &UploadAddedView);
    fn begin_session(&self) -> Result<StartUploadsAck, String>;
    fn resync_watcher(&self);
    fn trace_watch(&self, message: &str);
}

/// Production [`WatchConsumerAccess`]: every method re-looks-up the
/// managed `AppState` via the `AppHandle` (`try_state`). A missing
/// managed state cannot happen in production; fallbacks fail safe
/// (no match, no account, intake error, no-op emit/resync/trace).
pub struct ManagedWatchConsumerAccess<R: tauri::Runtime>(pub tauri::AppHandle<R>);

impl<R: tauri::Runtime> WatchConsumerAccess for ManagedWatchConsumerAccess<R> {
    fn matching_subscribers(&self, path: &std::path::Path) -> Vec<Uuid> {
        match self.0.try_state::<AppState>() {
            Some(state) => match state.watcher.as_ref() {
                Some(manager) => manager.matching_subscribers(path),
                None => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    fn first_account(&self) -> Option<Uuid> {
        self.0
            .try_state::<AppState>()
            .and_then(|state| state.store.graph_snapshot().accounts.first().map(|a| a.guid))
    }

    fn add_watched_file(
        &self,
        path: &std::path::Path,
        fallback_account_id: Uuid,
    ) -> Result<AddFilesOutput, String> {
        match self.0.try_state::<AppState>() {
            Some(state) => add_files_impl(
                state.inner(),
                vec![absolute_path_string(path)],
                fallback_account_id,
                Some(true),
            ),
            None => Err("folder-watch intake: managed state unavailable".to_string()),
        }
    }

    fn emit_upload_added(&self, view: &UploadAddedView) {
        safe_emit(&self.0, UPLOAD_ADDED_EVENT, view.clone());
    }

    fn begin_session(&self) -> Result<StartUploadsAck, String> {
        match self.0.try_state::<AppState>() {
            Some(state) => {
                let resume_uploads = state
                    .resume_uploads
                    .load(std::sync::atomic::Ordering::SeqCst);
                begin_upload_session(self.0.clone(), state.inner(), resume_uploads)
            }
            None => Err("folder-watch auto-start: managed state unavailable".to_string()),
        }
    }

    fn resync_watcher(&self) {
        if let Some(state) = self.0.try_state::<AppState>() {
            resync_watcher_from_graph(state.inner());
        }
    }

    fn trace_watch(&self, message: &str) {
        if let Some(state) = self.0.try_state::<AppState>() {
            state.tracer.trace(message);
        }
    }
}

/// Rebuilds the folder-watch set from the current graph templates
/// (design §4.1): no-op when no watcher is installed (tests), and
/// failures are traced only — a resync failure must never fail the
/// template command that triggered it.
pub fn resync_watcher_from_graph(state: &AppState) {
    let Some(manager) = state.watcher.as_ref() else {
        return;
    };
    let templates = state.store.graph_snapshot().templates;
    if let Err(error) = manager.resync(&templates) {
        state
            .tracer
            .trace(&format!("folder watcher resync failed: {error}"));
    }
}

/// Processes one intake path (design §4.2 pipeline): `is_file`
/// first (folder creations also enqueue on Windows), then the
/// subscriber match, then the write-ready retry (up to
/// [`WATCH_WRITE_READY_ATTEMPTS`] probes spaced by
/// `retry_interval`; vanished skips at once, exhausted traces and
/// skips), then the fallback-account intake with
/// `consider_automation_dir=true`, the `upload:added` emission for
/// non-empty results, and finally the internal session start when
/// the intake result requests auto-upload (an already-running
/// rejection is traced and dropped — no retry queue).
///
/// While waiting between retry attempts the consumer stays
/// responsive: intake paths arriving during the wait are deduped
/// against `in_flight` and queued in `pending`, resync signals run
/// a resync immediately, and cancellation aborts the wait.
pub async fn process_watched_intake<A: WatchConsumerAccess>(
    access: &A,
    path: &std::path::Path,
    opener: &(dyn Fn(&std::path::Path) -> WriteReady + Send + Sync),
    retry_interval: std::time::Duration,
    cancel: &tokio_util::sync::CancellationToken,
    intake_rx: &mut tokio::sync::mpsc::UnboundedReceiver<std::path::PathBuf>,
    resync_rx: &mut tokio::sync::mpsc::UnboundedReceiver<()>,
    pending: &mut std::collections::VecDeque<std::path::PathBuf>,
    in_flight: &mut std::collections::HashSet<std::path::PathBuf>,
) -> WatchIntakeOutcome {
    // `is_file` FIRST: on Windows the backend maps folder creations
    // to the same intake path as files, so non-files (folders,
    // vanished paths) drop here before any matching or retry work.
    if !path.is_file() {
        return WatchIntakeOutcome::Consumed;
    }
    // No current subscriber (folder/filter changed since enqueue):
    // drop silently — the watch set no longer covers this file.
    if access.matching_subscribers(path).is_empty() {
        return WatchIntakeOutcome::Consumed;
    }

    // Write-ready retry: up to WATCH_WRITE_READY_ATTEMPTS probes
    // spaced by `retry_interval`. The wait stays responsive: intake
    // arriving during it is deduped into `pending`, resync signals
    // resync immediately, cancellation aborts.
    let mut attempt = 0usize;
    loop {
        attempt += 1;
        match opener(path) {
            WriteReady::Ready => break,
            WriteReady::Vanished => return WatchIntakeOutcome::Consumed,
            WriteReady::Locked => {
                if attempt >= WATCH_WRITE_READY_ATTEMPTS {
                    access.trace_watch(&format!(
                        "folder-watch intake skipped {path:?}: still locked after {attempt} attempts"
                    ));
                    return WatchIntakeOutcome::Consumed;
                }
                let deadline = tokio::time::Instant::now() + retry_interval;
                let mut intake_open = true;
                let mut resync_open = true;
                loop {
                    tokio::select! {
                        _ = cancel.cancelled() => return WatchIntakeOutcome::Cancelled,
                        _ = tokio::time::sleep_until(deadline) => break,
                        msg = intake_rx.recv(), if intake_open => match msg {
                            Some(incoming) => {
                                if in_flight.insert(incoming.clone()) {
                                    pending.push_back(incoming);
                                }
                            }
                            None => intake_open = false,
                        },
                        msg = resync_rx.recv(), if resync_open => match msg {
                            Some(()) => access.resync_watcher(),
                            None => resync_open = false,
                        },
                    }
                }
            }
        }
    }

    // Fallback account: the graph's first account (design §4.2).
    // Without any account the file cannot be intaken anywhere.
    let Some(fallback_account_id) = access.first_account() else {
        access.trace_watch(&format!(
            "folder-watch intake skipped {path:?}: no YouTube account configured"
        ));
        return WatchIntakeOutcome::Consumed;
    };

    let output = match access.add_watched_file(path, fallback_account_id) {
        Ok(output) => output,
        Err(error) => {
            access.trace_watch(&format!(
                "folder-watch intake failed for {path:?}: {error}"
            ));
            return WatchIntakeOutcome::Consumed;
        }
    };

    if !output.added.is_empty() {
        access.emit_upload_added(&UploadAddedView {
            guids: output.added.iter().map(|upload| upload.guid).collect(),
        });
    }

    if output.result.start_auto_upload {
        // Already-running (claim held by a live session) is traced
        // and dropped by design: the running session re-snapshots
        // every loop iteration, so it picks the new upload up.
        // No retry queue is kept.
        if let Err(error) = access.begin_session() {
            access.trace_watch(&format!(
                "folder-watch auto-start for {path:?} dropped: {error}"
            ));
        }
    }

    WatchIntakeOutcome::Consumed
}

/// Synchronously moves every currently-queued intake path from
/// the channel into `pending`, skipping paths already in
/// `in_flight` (queued or being processed). Runs to channel-empty
/// (`try_recv`); a closed channel simply stops the drain (the
/// idle `recv` in the loop then observes the close and exits).
/// Callers rely on this to capture duplicates that arrived while
/// the consumer was busy processing — in particular right before
/// removing a path from `in_flight`, with no await in between.
fn drain_intake(
    intake_rx: &mut tokio::sync::mpsc::UnboundedReceiver<std::path::PathBuf>,
    pending: &mut std::collections::VecDeque<std::path::PathBuf>,
    in_flight: &mut std::collections::HashSet<std::path::PathBuf>,
) {
    while let Ok(incoming) = intake_rx.try_recv() {
        if in_flight.insert(incoming.clone()) {
            pending.push_back(incoming);
        }
    }
}

/// Sequential watch consumer loop (design §4.2): receives intake
/// paths and resync signals, dedupes paths already queued or in
/// flight, and processes one path at a time via
/// [`process_watched_intake`]. Exits on cancellation or when the
/// intake channel closes (backend dropped at teardown).
pub async fn run_watch_consumer_loop<A: WatchConsumerAccess>(
    access: &A,
    mut intake_rx: tokio::sync::mpsc::UnboundedReceiver<std::path::PathBuf>,
    mut resync_rx: tokio::sync::mpsc::UnboundedReceiver<()>,
    cancel: tokio_util::sync::CancellationToken,
    opener: &(dyn Fn(&std::path::Path) -> WriteReady + Send + Sync),
    retry_interval: std::time::Duration,
) {
    // In-flight set: every path queued in `pending` plus the path
    // currently being processed. Insertion happens at receive time
    // (idle select, the retry-wait drain inside
    // `process_watched_intake`, and `drain_intake` below share this
    // set), so a repeated event for a queued/processing path never
    // enqueues twice.
    //
    // Dedupe invariant (fix round 1): a path leaves `in_flight`
    // only in the synchronous block right after a `drain_intake`
    // that observed the channel empty, with no await between the
    // drain and the removal. Therefore every duplicate enqueued at
    // or before that drain is dropped: co-emitted Create +
    // Rename-To duplicates already queued in the channel before
    // processing starts, and duplicates arriving while intake is
    // in flight — including during the synchronous `add_files`
    // call, which has no drain point of its own. (There is no
    // graph-level path dedupe to fall back on: `add_files` creates
    // a fresh upload per file.) A duplicate enqueued strictly
    // after that block is a separate, later watcher event for an
    // already-intaken path and legitimately re-intakes — C# parity
    // (a second `Created` event re-adds there too), and it keeps a
    // genuine later re-drop of the same path working after its
    // upload was deleted.
    let mut in_flight: std::collections::HashSet<std::path::PathBuf> =
        std::collections::HashSet::new();
    let mut pending: std::collections::VecDeque<std::path::PathBuf> =
        std::collections::VecDeque::new();
    let mut resync_open = true;

    'consumer: loop {
        if cancel.is_cancelled() {
            break;
        }
        // Pre-pop drain: capture channel-queued duplicates of
        // still-pending paths before the next pop, while those
        // paths are in `in_flight` (duplicates of already-removed
        // paths insert as fresh events, per the invariant above).
        drain_intake(&mut intake_rx, &mut pending, &mut in_flight);
        if let Some(path) = pending.pop_front() {
            let outcome = process_watched_intake(
                access,
                &path,
                opener,
                retry_interval,
                &cancel,
                &mut intake_rx,
                &mut resync_rx,
                &mut pending,
                &mut in_flight,
            )
            .await;
            // Drain-before-remove, no await in between: duplicates
            // that arrived during processing (queued in the channel
            // or sent while `add_files` ran synchronously) are
            // captured here, while `path` is still in `in_flight`,
            // and dropped instead of being received as fresh
            // intakes on the next iteration.
            drain_intake(&mut intake_rx, &mut pending, &mut in_flight);
            in_flight.remove(&path);
            if outcome == WatchIntakeOutcome::Cancelled {
                break 'consumer;
            }
            continue 'consumer;
        }
        tokio::select! {
            _ = cancel.cancelled() => break 'consumer,
            msg = intake_rx.recv() => match msg {
                Some(incoming) => {
                    if in_flight.insert(incoming.clone()) {
                        pending.push_back(incoming);
                    }
                }
                // Intake sender dropped == backend stopped
                // (teardown): no further paths can arrive.
                None => break 'consumer,
            },
            msg = resync_rx.recv(), if resync_open => match msg {
                Some(()) => access.resync_watcher(),
                None => resync_open = false,
            },
        }
    }
}

/// Production consumer entry: managed-state access, production
/// write-ready probe and production retry interval.
pub async fn run_watch_consumer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    intake_rx: tokio::sync::mpsc::UnboundedReceiver<std::path::PathBuf>,
    resync_rx: tokio::sync::mpsc::UnboundedReceiver<()>,
    cancel: tokio_util::sync::CancellationToken,
) {
    let access = ManagedWatchConsumerAccess(app);
    run_watch_consumer_loop(
        &access,
        intake_rx,
        resync_rx,
        cancel,
        &production_write_ready,
        WATCH_WRITE_READY_INTERVAL,
    )
    .await;
}

/// Starts one session. The command-layer claim is taken synchronously
/// BEFORE `tauri::async_runtime::spawn`. Returns immediately with an acknowledgement;
/// `resume_uploads` is authoritative for THIS run. Final result travels
/// only in `upload:session-finished`. A held claim returns `Err` with
/// stable `already-running` prefix and emits ZERO session events.
#[tauri::command]
pub fn start_uploads<R>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    resume_uploads: bool,
) -> Result<StartUploadsAck, String>
where
    R: tauri::Runtime,
{
    begin_upload_session(app, state.inner(), resume_uploads)
}

/// Internal session-start entry shared by the `start_uploads`
/// command and the folder-watch consumer's auto-start (Phase 6d,
/// design §4.2): the exact command contract above, parameterized
/// by the caller-supplied `resume_uploads` value (the consumer
/// passes the managed state's current toggle). A held claim
/// returns the stable `already-running` `Err` and emits ZERO
/// session events.
pub fn begin_upload_session<R>(
    app: tauri::AppHandle<R>,
    state: &AppState,
    resume_uploads: bool,
) -> Result<StartUploadsAck, String>
where
    R: tauri::Runtime,
{
    let runner = std::sync::Arc::clone(&state.runner);
    let store = std::sync::Arc::clone(&state.store);
    let tracer = std::sync::Arc::clone(&state.tracer);
    let automation_executor = std::sync::Arc::clone(&state.automation_executor);
    let automation_session_state = std::sync::Arc::clone(&state.automation_session_state);
    let session_claim = std::sync::Arc::clone(&state.session_claim);
    // Borrowed synchronously by the `start_uploads_with` closure
    // below (executed inline, before any spawn): the new-session
    // bookkeeping runs on the managed state.
    let state_for_start: &AppState = state;

    start_uploads_with(&session_claim, move |claim_guard| {
        // Claim acquired: cancel any pending post-upload task and
        // bump the session generation BEFORE spawning the runner
        // (design §4.1 — only the claim holder may cancel).
        cancel_pending_post_upload_at_new_session_start(state_for_start);
        let app = app.clone();
        let runner = std::sync::Arc::clone(&runner);
        let store = std::sync::Arc::clone(&store);
        let tracer = std::sync::Arc::clone(&tracer);
        let automation_executor = std::sync::Arc::clone(&automation_executor);
        let automation_session_state = std::sync::Arc::clone(&automation_session_state);
        let _session_task = tauri::async_runtime::spawn(async move {
            let params = {
                let settings = store.settings_snapshot();
                let credential_snapshot =
                    crate::youtube::CredentialSnapshot::from_settings(&settings);
                let credentials = crate::youtube::resolve_credentials(&credential_snapshot);
                crate::youtube::UploadSessionParams {
                    resume_uploads,
                    use_custom_youtube_api_credentials: settings.use_custom_youtube_api_credentials,
                    credentials,
                }
            };
            let events = TauriSessionEventSink {
                app: app.clone(),
                automation_state: std::sync::Arc::clone(&automation_session_state),
            };
            let runner_for_run = std::sync::Arc::clone(&runner);
            let runner_for_status = std::sync::Arc::clone(&runner);
            // Final automation hooks: invoked by
            // `run_upload_session_with` after the session-finished
            // emission, while the claim is still held.
            let final_store = std::sync::Arc::clone(&store);
            let final_tracer = std::sync::Arc::clone(&tracer);
            let final_executor = std::sync::Arc::clone(&automation_executor);
            let final_session_state = std::sync::Arc::clone(&automation_session_state);
            let end_app = app.clone();
            // Stash hand-off: the session-end hook registers the
            // pending post-upload action here while the claim is
            // still held; the spawn frame below takes it out and
            // spawns the detached task only after teardown.
            let pending_stash: PendingPostUploadStash =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            let stash_for_hook = std::sync::Arc::clone(&pending_stash);
            let on_session_end = move |context: &SessionEndContext| {
                fire_final_automation_hooks(
                    &final_store,
                    &final_tracer,
                    &final_executor,
                    &final_session_state,
                    context,
                );
                // Post-upload action: register into the stash
                // AFTER the final hooks, at the same claim-held
                // point, so a new session cannot slip between
                // session end and registration (design §4.1). The
                // detached spawn is deferred to after the session
                // frame drops its guards (below).
                register_post_upload_action_to_stash(
                    end_app.clone(),
                    context,
                    &stash_for_hook,
                );
            };
            // Scoped to the session call: dropping the guard (normal
            // return, `Err`, or panic unwind) always hides the
            // taskbar progress bar.
            let taskbar_guard = TaskbarResetGuard(app.clone());
            // Sleep inhibition for the session: the handle owns a
            // dedicated thread that acquires/releases the
            // thread-scoped guard on itself. It is dropped
            // explicitly below (signal + join) after the run
            // returns, before the detached post-upload spawn.
            // Acquire failure is trace-only inside the owner
            // thread.
            let sleep_inhibition = SleepInhibitionHandle::start(tracer);
            let _payload = run_upload_session_with(
                &events,
                claim_guard,
                move || async move { runner_for_run.run(&params).await },
                move || runner_for_status.upload_stopped(),
                Some(&on_session_end as &(dyn Fn(&SessionEndContext) + Sync)),
            )
            .await;
            // Session teardown complete: `run_upload_session_with`
            // has dropped the claim guard. Now drop the sleep
            // inhibition (signal + join) and the taskbar guard,
            // and only then spawn the detached post-upload task
            // from the stash — never before those drops.
            let spawn_app = app.clone();
            spawn_pending_post_upload_after_teardown(
                sleep_inhibition,
                taskbar_guard,
                &pending_stash,
                move |pending| {
                    let _session_task = tauri::async_runtime::spawn(
                        run_detached_post_upload_action(
                            spawn_app,
                            pending.token,
                            pending.generation,
                        ),
                    );
                },
            );
        });
    })
}

#[tauri::command]
pub fn stop_uploads(state: tauri::State<'_, AppState>) {
    state.runner.stop();
}

/// C# `MaximumUploadKbps` / `MaxUploadInKiloBytesPerSecond` clamp,
/// transcribed from `MainWindowViewModel`: `kbps * 1024`; below 32768
/// or below half `network_package_size_in_bytes` -> 0. Saturating;
/// session-only; applies immediately to the shared throttle.
pub fn clamp_max_upload_kbps(kbps: u64, network_package_size_in_bytes: i32) -> u64 {
    let new_upload_in_bytes_per_second = kbps.saturating_mul(1024);
    let half_package_size =
        u64::try_from(network_package_size_in_bytes.saturating_div(2).max(0)).unwrap_or(0);
    if new_upload_in_bytes_per_second < 32_768 || new_upload_in_bytes_per_second < half_package_size
    {
        0
    } else {
        new_upload_in_bytes_per_second
    }
}

pub fn set_max_upload_kbps_impl(state: &AppState, kbps: u64) -> u64 {
    let settings = state.store.settings_snapshot();
    let applied = clamp_max_upload_kbps(kbps, settings.network_package_size_in_bytes);
    state.runner.throttle().set_max_bytes_per_second(applied);
    applied
}

#[tauri::command]
pub fn set_max_upload_kbps(state: tauri::State<'_, AppState>, kbps: u64) -> u64 {
    set_max_upload_kbps_impl(state.inner(), kbps)
}

/// Session-state only; applies from the NEXT session. `start_uploads`
/// receives its `resume_uploads` argument per run; this stored value
/// does not override it and is never serialized to settings.
pub fn set_resume_uploads_impl(state: &AppState, resume_uploads: bool) {
    state
        .resume_uploads
        .store(resume_uploads, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
pub fn set_resume_uploads(state: tauri::State<'_, AppState>, resume_uploads: bool) {
    set_resume_uploads_impl(state.inner(), resume_uploads);
}

/// Stores and returns the applied session-only post-upload action
/// selection (C# parity: session state, never written to settings).
pub fn set_post_upload_action_impl(
    state: &AppState,
    action: PostUploadAction,
) -> PostUploadAction {
    *lock_unpoisoned(&state.post_upload_action) = action;
    action
}

#[tauri::command]
pub fn set_post_upload_action(
    state: tauri::State<'_, AppState>,
    action: PostUploadAction,
) -> PostUploadAction {
    set_post_upload_action_impl(state.inner(), action)
}

/// Stores the session-only postpone toggle and returns the applied
/// value. Turning it off cancels a pending post-upload task and
/// clears the slot (C# parity); turning it on neither reserves nor
/// resumes one.
pub fn set_postpone_post_upload_action_impl(state: &AppState, enabled: bool) -> bool {
    state
        .postpone_post_upload_action
        .store(enabled, std::sync::atomic::Ordering::SeqCst);
    if !enabled {
        let pending = lock_unpoisoned(&state.pending_post_upload).take();
        if let Some(token) = pending {
            token.cancel();
        }
    }
    enabled
}

#[tauri::command]
pub fn set_postpone_post_upload_action(state: tauri::State<'_, AppState>, enabled: bool) -> bool {
    set_postpone_post_upload_action_impl(state.inner(), enabled)
}

// ---------------------------------------------------------------------------
// Image rendering (Task 4)
// ---------------------------------------------------------------------------

/// Resolves and renders a banner image (see `image_render`): GUID targets
/// never fail and fall back to the bundled default image; path targets are
/// guarded (png/jpg/jpeg, existing file, <= 32 MiB) and guard failures are
/// errors. The wire carries raw bytes only; every result is encoded PNG.
pub fn get_render_image_impl(
    state: &AppState,
    target: crate::image_render::ImageTarget,
) -> Result<crate::image_render::RenderedImage, String> {
    let graph = state.store.graph_snapshot();
    crate::image_render::render_for_target(&graph, &state.image_cache, target)
}

/// `get_render_image` command: raw PNG bytes via `tauri::ipc::Response`.
#[tauri::command]
pub fn get_render_image(
    state: tauri::State<AppState>,
    target: crate::image_render::ImageTarget,
) -> Result<tauri::ipc::Response, String> {
    get_render_image_impl(state.inner(), target)
        .map(|rendered| tauri::ipc::Response::new(rendered.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LoadOutcomeSummary;
    use crate::domain::account::YoutubeAccount;
    use crate::domain::enums::{TraceLevel, UplStatus, Visibility};
    use crate::domain::playlist::Playlist;
    use crate::domain::schedule::dotnet_min_naive;
    use crate::domain::upload::Upload;
    use crate::domain::user_settings::UserSettings;
    use crate::persistence::load::ReserializeFlags;
    use crate::persistence::paths::StoragePaths;
    use crate::persistence::save::{ContentGraph, ContentStore};
    use crate::tracer::Tracer;
    use crate::youtube::token_cache::TokenService;
    use chrono::{NaiveDate, NaiveDateTime};
    use std::sync::Arc;
    use uuid::Uuid;

    const SENTINEL_REFRESH_TOKEN: &str = "SENTINEL_REFRESH_TOKEN";
    const SENTINEL_REFRESH_TOKEN_CUSTOM: &str = "SENTINEL_REFRESH_TOKEN_CUSTOM";
    const SENTINEL_CLIENT_SECRET: &str = "SENTINEL_CLIENT_SECRET";
    const SENTINEL_SESSION_URI: &str = "SENTINEL_SESSION_URI";

    struct NoopUploadEventSink;

    impl crate::youtube::UploadEventSink for NoopUploadEventSink {
        fn emit(&self, _event: crate::youtube::UploadEvent) {}
    }

    const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const T1: &str = "61ed37cf-2e7c-4f98-8348-9b469a76fc66";
    const U1: &str = "11111111-2222-3333-4444-555555555555";

    fn stamp() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn test_state(dir: &std::path::Path) -> AppState {
        let store = ContentStore::new_arc(StoragePaths::from_dir(dir.to_path_buf()));
        let tracer = Arc::new(Tracer::new());
        tracer.init(&UserSettings::default(), dir);
        let token_service = Arc::new(TokenService::new());
        let runner = Arc::new(crate::youtube::UploadRunner::new(
            store.clone(),
            token_service.clone(),
            Arc::new(crate::youtube::Throttle::new(Arc::new(
                std::sync::atomic::AtomicU64::new(0),
            ))),
            Arc::new(NoopUploadEventSink),
        ));
        AppState {
            store,
            tracer,
            load_outcome: LoadOutcomeSummary {
                reserialize: ReserializeFlags::default(),
                backup_recovered_files: Vec::new(),
            },
            token_service,
            image_cache: crate::image_render::new_image_cache(),
            auth: Arc::new(crate::youtube::AuthService::new()),
            runner,
            sign_in_cancel: std::sync::Mutex::new(std::collections::HashMap::new()),
            session_claim: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            auto_set_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            auto_set_notify: Arc::new(tokio::sync::Notify::new()),
            auto_set_cancel: tokio_util::sync::CancellationToken::new(),
            resume_uploads: std::sync::atomic::AtomicBool::new(true),
            post_upload_action: std::sync::Mutex::new(PostUploadAction::None),
            postpone_post_upload_action: std::sync::atomic::AtomicBool::new(false),
            pending_post_upload: std::sync::Mutex::new(None),
            session_generation: std::sync::atomic::AtomicU64::new(0),
            automation_executor: noop_automation_executor(),
            automation_session_state: Arc::new(AutomationSessionState::new()),
            watcher: None,
            watcher_cancel: tokio_util::sync::CancellationToken::new(),
        }
    }

    fn sample_upload() -> Upload {
        Upload {
            guid: Uuid::parse_str(U1).unwrap(),
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: r"C:\Videos\first.mkv".to_string(),
            thumbnail_file_path: None,
            playlist_id: None,
            template_id: None,
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "First Upload".to_string(),
            description: None,
            tags: vec!["tag".to_string()],
            visibility: Visibility::Private,
            resumable_session_uri: Some(SENTINEL_SESSION_URI.to_string()),
            bytes_sent: 0,
            video_id: None,
            not_exists_on_youtube: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: Uuid::parse_str(ACCT).unwrap(),
        }
    }

    #[test]
    fn task5_set_max_upload_kbps_applies_live_returns_clamped_and_does_not_persist() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut settings = UserSettings::default();
        settings.network_package_size_in_bytes = 65_536;
        state.store.set_settings(settings.clone());

        let applied = set_max_upload_kbps_impl(&state, 32);

        assert_eq!(applied, 32 * 1024);
        assert_eq!(state.runner.throttle().max_bytes_per_second(), applied);
        assert_eq!(state.store.settings_snapshot(), settings);
        assert!(!state.store.paths().dir.join("settings.json").exists());
    }

    #[test]
    fn task5_set_resume_uploads_is_session_only_and_defaults_from_csharp() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let before = state.store.settings_snapshot();
        let settings_path = state.store.paths().dir.join("settings.json");

        assert!(
            state
                .resume_uploads
                .load(std::sync::atomic::Ordering::SeqCst)
        );
        set_resume_uploads_impl(&state, false);

        assert!(
            !state
                .resume_uploads
                .load(std::sync::atomic::Ordering::SeqCst)
        );
        assert_eq!(state.store.settings_snapshot(), before);
        assert!(!settings_path.exists());
    }

    // --- Phase 6c Task 2: post-upload session state + commands ---

    #[test]
    fn phase6c_task2_post_upload_state_defaults_match_frontend_and_set_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());

        // App.tsx defaults: action `None`, postpone `false`, no pending task.
        assert_eq!(
            *lock_unpoisoned(&state.post_upload_action),
            PostUploadAction::None
        );
        assert!(
            !state
                .postpone_post_upload_action
                .load(std::sync::atomic::Ordering::SeqCst)
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
        assert_eq!(
            state
                .session_generation
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );

        // Commands only SET: round-trip every action through the returned
        // applied value and the stored state.
        for action in [
            PostUploadAction::FlashTaskbar,
            PostUploadAction::Close,
            PostUploadAction::SleepMode,
            PostUploadAction::Hibernate,
            PostUploadAction::Shutdown,
            PostUploadAction::None,
        ] {
            let applied = set_post_upload_action_impl(&state, action);
            assert_eq!(applied, action);
            assert_eq!(*lock_unpoisoned(&state.post_upload_action), action);
        }

        assert!(set_postpone_post_upload_action_impl(&state, true));
        assert!(
            state
                .postpone_post_upload_action
                .load(std::sync::atomic::Ordering::SeqCst)
        );
        assert!(!set_postpone_post_upload_action_impl(&state, false));
        assert!(
            !state
                .postpone_post_upload_action
                .load(std::sync::atomic::Ordering::SeqCst)
        );

        // Session state only: nothing was written to settings.json.
        assert!(!state.store.paths().dir.join("settings.json").exists());
    }

    #[test]
    fn phase6c_task2_post_upload_action_wire_strings_match_frontend_union() {
        // Exactly the `PostUploadAction` union in types.ts.
        let cases = [
            (PostUploadAction::None, "None"),
            (PostUploadAction::FlashTaskbar, "FlashTaskbar"),
            (PostUploadAction::Close, "Close"),
            (PostUploadAction::SleepMode, "SleepMode"),
            (PostUploadAction::Hibernate, "Hibernate"),
            (PostUploadAction::Shutdown, "Shutdown"),
        ];
        for (action, wire) in cases {
            assert_eq!(serde_json::to_value(action).unwrap(), serde_json::json!(wire));
            assert_eq!(
                serde_json::from_value::<PostUploadAction>(serde_json::json!(wire)).unwrap(),
                action
            );
        }
    }

    #[test]
    fn phase6c_task2_postpone_off_cancels_pending_token_and_clears_slot() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let token = tokio_util::sync::CancellationToken::new();
        *lock_unpoisoned(&state.pending_post_upload) = Some(token.clone());

        assert!(!set_postpone_post_upload_action_impl(&state, false));

        assert!(token.is_cancelled());
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
    }

    #[test]
    fn phase6c_task2_postpone_on_leaves_pending_token_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let token = tokio_util::sync::CancellationToken::new();
        *lock_unpoisoned(&state.pending_post_upload) = Some(token.clone());

        assert!(set_postpone_post_upload_action_impl(&state, true));

        assert!(!token.is_cancelled());
        let slot = lock_unpoisoned(&state.pending_post_upload);
        assert!(slot.is_some());
        assert!(!slot.as_ref().unwrap().is_cancelled());
    }

    // --- Phase 6c Task 3: post-upload action execution (fakes only) ---
    //
    // SAFETY: every test below drives the recording fake executor and
    // fake close/taskbar seams. The production OS executor is never
    // constructed here, so no real suspend/shutdown and no real
    // process snapshot can be reached from this test module.

    struct FakePostUploadExecutor {
        calls: Arc<std::sync::Mutex<Vec<String>>>,
        exists_script: std::sync::Mutex<std::collections::VecDeque<bool>>,
        exists_default: bool,
        suspend_error: Option<String>,
        shutdown_error: Option<String>,
    }

    impl FakePostUploadExecutor {
        fn new(exists_script: Vec<bool>, exists_default: bool) -> Self {
            Self {
                calls: Arc::new(std::sync::Mutex::new(Vec::new())),
                exists_script: std::sync::Mutex::new(exists_script.into()),
                exists_default,
                suspend_error: None,
                shutdown_error: None,
            }
        }

        fn with_suspend_error(mut self, error: &str) -> Self {
            self.suspend_error = Some(error.to_string());
            self
        }

        fn calls_snapshot(&self) -> Vec<String> {
            lock_unpoisoned(&self.calls).clone()
        }

        fn exists_call_count(&self) -> usize {
            self.calls_snapshot()
                .iter()
                .filter(|call| call.starts_with("exists:"))
                .count()
        }
    }

    impl crate::os_windows::PostUploadOsExecutor for FakePostUploadExecutor {
        fn suspend(&self, hibernate: bool) -> Result<(), String> {
            lock_unpoisoned(&self.calls).push(format!("suspend:{hibernate}"));
            match &self.suspend_error {
                Some(error) => Err(error.clone()),
                None => Ok(()),
            }
        }

        fn shutdown(&self) -> Result<(), String> {
            lock_unpoisoned(&self.calls).push("shutdown".to_string());
            match &self.shutdown_error {
                Some(error) => Err(error.clone()),
                None => Ok(()),
            }
        }

        fn process_exists(&self, process_name: &str) -> bool {
            lock_unpoisoned(&self.calls).push(format!("exists:{process_name}"));
            lock_unpoisoned(&self.exists_script)
                .pop_front()
                .unwrap_or(self.exists_default)
        }
    }

    fn recording_post_upload_deps<'a>(
        executor: &'a FakePostUploadExecutor,
        order: &'a Arc<std::sync::Mutex<Vec<String>>>,
        taskbar: &'a Arc<std::sync::Mutex<Vec<String>>>,
        paused_signal: Option<Arc<std::sync::atomic::AtomicBool>>,
        poll_interval: std::time::Duration,
        tail_duration: std::time::Duration,
    ) -> PostUploadDeps<'a> {
        let flush_order = Arc::clone(order);
        let flush = move || lock_unpoisoned(&flush_order).push("flush".to_string());
        let exit_order = Arc::clone(order);
        let exit = move || lock_unpoisoned(&exit_order).push("exit".to_string());
        let taskbar_calls = Arc::clone(taskbar);
        let set_taskbar = move |status: tauri::window::ProgressBarStatus, progress: Option<u64>| {
            if matches!(status, tauri::window::ProgressBarStatus::Paused) {
                if let Some(signal) = &paused_signal {
                    signal.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            lock_unpoisoned(&taskbar_calls).push(format!("{status:?}@{progress:?}"));
        };
        PostUploadDeps {
            executor,
            flush_pending_saves: Box::new(flush),
            exit_app: Box::new(exit),
            set_taskbar_progress: Box::new(set_taskbar),
            poll_interval,
            tail_duration,
        }
    }

    fn data_sent_context() -> SessionEndContext {
        SessionEndContext {
            result: crate::youtube::UploaderResult::DataSent,
            upload_stopped: false,
        }
    }

    fn post_upload_test_state(
        dir: &std::path::Path,
        action: PostUploadAction,
        postpone: bool,
        process_name_setting: Option<&str>,
    ) -> AppState {
        let state = test_state(dir);
        set_post_upload_action_impl(&state, action);
        assert_eq!(
            set_postpone_post_upload_action_impl(&state, postpone),
            postpone
        );
        let mut settings = state.store.settings_snapshot();
        settings.postpone_post_upload_action_process_name =
            process_name_setting.map(str::to_string);
        state.store.set_settings(settings);
        state
    }

    #[test]
    fn phase6c_task3_gate_suppresses_none_action_no_data_and_stopped() {
        let tmp = tempfile::tempdir().unwrap();
        // (a) action None even though data was sent.
        let state = post_upload_test_state(tmp.path(), PostUploadAction::None, false, None);
        let executor = FakePostUploadExecutor::new(vec![], false);
        assert!(
            register_pending_post_upload_action(&state, &data_sent_context()).is_none(),
            "None action must not register a pending task"
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());

        // (a) no data sent (both non-DataSent results), action selected.
        set_post_upload_action_impl(&state, PostUploadAction::SleepMode);
        for result in [
            crate::youtube::UploaderResult::NothingDone,
            crate::youtube::UploaderResult::NoDataSent,
        ] {
            let context = SessionEndContext {
                result,
                upload_stopped: false,
            };
            assert!(
                register_pending_post_upload_action(&state, &context).is_none(),
                "{result:?} must not register a pending task"
            );
            assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
        }

        // (a) session stopped, data sent, action selected.
        let stopped = SessionEndContext {
            result: crate::youtube::UploaderResult::DataSent,
            upload_stopped: true,
        };
        assert!(
            register_pending_post_upload_action(&state, &stopped).is_none(),
            "stopped session must not register a pending task"
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
        assert!(
            executor.calls_snapshot().is_empty(),
            "gate suppression must never reach the executor"
        );
    }

    #[tokio::test]
    async fn phase6c_task3_postpone_waits_for_process_then_executes() {
        let tmp = tempfile::tempdir().unwrap();
        // (b) process exists twice, then disappears; action fires after.
        let state = post_upload_test_state(
            tmp.path(),
            PostUploadAction::SleepMode,
            true,
            Some(r"C:\Games\PlayerOne.exe"),
        );
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor = FakePostUploadExecutor::new(vec![true, true, false], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::from_millis(5),
            std::time::Duration::ZERO,
        );

        execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

        assert_eq!(
            executor.calls_snapshot(),
            vec![
                "exists:PlayerOne".to_string(),
                "exists:PlayerOne".to_string(),
                "exists:PlayerOne".to_string(),
                "suspend:false".to_string(),
            ],
            "stripped process name is polled until gone, then sleep fires"
        );
        assert!(
            lock_unpoisoned(&state.pending_post_upload).is_none(),
            "slot cleared at task end (generation unchanged)"
        );
    }

    #[tokio::test]
    async fn phase6c_task3_postpone_skipped_when_process_setting_blank() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::SleepMode, true, None);
        let executor = FakePostUploadExecutor::new(vec![], true);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));

        for setting in [None, Some("   ")] {
            let mut settings = state.store.settings_snapshot();
            settings.postpone_post_upload_action_process_name = setting.map(str::to_string);
            state.store.set_settings(settings);
            let pending = register_pending_post_upload_action(&state, &data_sent_context())
                .expect("gate passes and slot is free");
            let deps = recording_post_upload_deps(
                &executor,
                &order,
                &taskbar,
                None,
                std::time::Duration::from_millis(5),
                std::time::Duration::ZERO,
            );
            execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;
        }

        assert_eq!(
            executor.calls_snapshot(),
            vec!["suspend:false".to_string(), "suspend:false".to_string()],
            "blank setting skips the postpone loop entirely (no exists checks)"
        );
    }

    #[tokio::test]
    async fn phase6c_task3_cancel_during_postpone_wait_aborts_without_execution() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(
            tmp.path(),
            PostUploadAction::SleepMode,
            true,
            Some("PlayerOne.exe"),
        );
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor = FakePostUploadExecutor::new(vec![], true);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::from_millis(5),
            std::time::Duration::ZERO,
        );
        let cancel_token = pending.token.clone();
        let canceller = async {
            while executor.exists_call_count() == 0 {
                tokio::task::yield_now().await;
            }
            cancel_token.cancel();
        };

        // (c) cancellation lands during the poll sleep.
        tokio::join!(
            execute_post_upload_action(&state, &pending.token, pending.generation, &deps),
            canceller
        );

        let calls = executor.calls_snapshot();
        assert!(
            calls.iter().all(|call| call.starts_with("exists:")),
            "cancelled wait must not dispatch any action: {calls:?}"
        );
        assert!(
            executor.exists_call_count() >= 1,
            "the wait was actually entered before cancellation"
        );
        assert!(
            lock_unpoisoned(&taskbar).is_empty(),
            "cancellation exits silently: no tail, no taskbar reset"
        );
        assert!(
            lock_unpoisoned(&state.pending_post_upload).is_none(),
            "slot cleared at task end (generation unchanged)"
        );
    }

    #[tokio::test]
    async fn phase6c_task3_claim_held_at_dispatch_suppresses_execution() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::SleepMode, false, None);
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        // (d) a new session holds the claim by dispatch time.
        state
            .session_claim
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let executor = FakePostUploadExecutor::new(vec![], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::ZERO,
            std::time::Duration::ZERO,
        );

        execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

        assert!(
            executor.calls_snapshot().is_empty(),
            "claim held at dispatch must never reach the executor"
        );
        assert!(
            lock_unpoisoned(&state.pending_post_upload).is_none(),
            "slot cleared at task end (generation unchanged)"
        );
    }

    #[tokio::test]
    async fn phase6c_task3_close_flushes_before_exit_in_order() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::Close, false, None);
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor = FakePostUploadExecutor::new(vec![], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::ZERO,
            std::time::Duration::ZERO,
        );

        // (e) the fake seams record flush-before-exit; the test process
        // itself never exits.
        execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

        assert_eq!(
            *lock_unpoisoned(&order),
            vec!["flush".to_string(), "exit".to_string()],
            "Close must flush pending saves before exiting"
        );
        assert!(executor.calls_snapshot().is_empty());
        assert!(
            lock_unpoisoned(&taskbar).is_empty(),
            "Close skips the common tail (the app is exiting)"
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
    }

    #[tokio::test]
    async fn phase6c_task3_flash_taskbar_sets_paused_and_resets_after_tail() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::FlashTaskbar, false, None);
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor = FakePostUploadExecutor::new(vec![], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::ZERO,
            std::time::Duration::from_millis(20),
        );

        execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

        assert_eq!(
            *lock_unpoisoned(&taskbar),
            vec!["Paused@Some(100)".to_string(), "None@None".to_string()],
            "FlashTaskbar sets Paused@100, then resets after the tail"
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
    }

    #[tokio::test]
    async fn phase6c_task3_flash_taskbar_skips_tail_reset_when_generation_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::FlashTaskbar, false, None);
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor = FakePostUploadExecutor::new(vec![], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let paused_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            Some(Arc::clone(&paused_seen)),
            std::time::Duration::ZERO,
            std::time::Duration::from_millis(200),
        );
        // (f) a new session starts during the tail: it bumps the
        // generation (as `cancel_pending_post_upload_at_new_session_start`
        // does) while the uncancellable tail is still sleeping.
        let bumper = async {
            while !paused_seen.load(std::sync::atomic::Ordering::SeqCst) {
                tokio::task::yield_now().await;
            }
            state
                .session_generation
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        };

        tokio::join!(
            execute_post_upload_action(&state, &pending.token, pending.generation, &deps),
            bumper
        );

        assert_eq!(
            *lock_unpoisoned(&taskbar),
            vec!["Paused@Some(100)".to_string()],
            "generation changed during tail: the new session's progress must not be reset"
        );
        assert!(
            lock_unpoisoned(&state.pending_post_upload).is_some(),
            "slot cleanup is generation-compared: a stale task must not clear a newer slot"
        );
    }

    #[tokio::test]
    async fn phase6c_task3_double_launch_suppressed_while_slot_occupied() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::SleepMode, false, None);
        let first = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("first registration succeeds");

        // (g) occupied slot: a second launch attempt is a no-op.
        assert!(
            register_pending_post_upload_action(&state, &data_sent_context()).is_none(),
            "second launch while slot is occupied must be suppressed"
        );
        assert!(!first.token.is_cancelled());
        assert!(lock_unpoisoned(&state.pending_post_upload).is_some());

        let executor = FakePostUploadExecutor::new(vec![], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::ZERO,
            std::time::Duration::ZERO,
        );
        execute_post_upload_action(&state, &first.token, first.generation, &deps).await;
        assert_eq!(executor.calls_snapshot(), vec!["suspend:false".to_string()]);

        // After the first task cleared its own slot, registering works again.
        let second = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("slot free after first task ended");
        assert!(!second.token.is_cancelled());
        assert!(!set_postpone_post_upload_action_impl(&state, false));
        assert!(second.token.is_cancelled());
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
    }

    #[tokio::test]
    async fn phase6c_task3_hibernate_and_shutdown_dispatch_to_executor() {
        for (action, expected_call) in [
            (PostUploadAction::Hibernate, "suspend:true"),
            (PostUploadAction::Shutdown, "shutdown"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let state = post_upload_test_state(tmp.path(), action, false, None);
            let pending = register_pending_post_upload_action(&state, &data_sent_context())
                .expect("gate passes and slot is free");
            let executor = FakePostUploadExecutor::new(vec![], false);
            let order = Arc::new(std::sync::Mutex::new(Vec::new()));
            let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
            let deps = recording_post_upload_deps(
                &executor,
                &order,
                &taskbar,
                None,
                std::time::Duration::ZERO,
                std::time::Duration::ZERO,
            );

            execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

            assert_eq!(
                executor.calls_snapshot(),
                vec![expected_call.to_string()],
                "{action:?} must dispatch to the executor exactly once"
            );
            assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
        }
    }

    #[tokio::test]
    async fn phase6c_task3_executor_error_is_traced_and_execution_continues() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::SleepMode, false, None);
        let mut trace_settings = UserSettings::default();
        trace_settings.trace = true;
        state.tracer.init(&trace_settings, tmp.path());
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor =
            FakePostUploadExecutor::new(vec![], false).with_suspend_error("fake suspend failure");
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::ZERO,
            std::time::Duration::ZERO,
        );

        execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

        // Failure is trace-only (C# parity): the tail and slot cleanup
        // still ran, and the error detail reached the tracer.
        assert_eq!(executor.calls_snapshot(), vec!["suspend:false".to_string()]);
        assert_eq!(*lock_unpoisoned(&taskbar), vec!["None@None".to_string()]);
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
        let mut trace_contents = String::new();
        for entry in std::fs::read_dir(tmp.path()).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("trace_") && name.ends_with(".txt") {
                trace_contents.push_str(&std::fs::read_to_string(entry.path()).unwrap());
            }
        }
        assert!(
            trace_contents.contains("fake suspend failure"),
            "executor error must be traced: {trace_contents:?}"
        );
        assert!(trace_contents.contains("SleepMode"), "{trace_contents:?}");
    }

    #[test]
    fn phase6c_task3_new_session_start_bumps_generation_and_cancels_pending() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let token = tokio_util::sync::CancellationToken::new();
        *lock_unpoisoned(&state.pending_post_upload) = Some(token.clone());

        cancel_pending_post_upload_at_new_session_start(&state);

        assert_eq!(
            state
                .session_generation
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert!(token.is_cancelled());
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());

        // Empty slot: still bumps, never panics.
        cancel_pending_post_upload_at_new_session_start(&state);
        assert_eq!(
            state
                .session_generation
                .load(std::sync::atomic::Ordering::SeqCst),
            2
        );
    }

    // --- Final fix wave: spawn-after-teardown sequencing + gap safety ---

    /// Fake session-frame guard whose `Drop` records into a shared
    /// sequence log, standing in for the taskbar reset guard and
    /// the sleep-inhibition handle.
    struct RecordingDropGuard {
        log: Arc<std::sync::Mutex<Vec<String>>>,
        label: &'static str,
    }

    impl Drop for RecordingDropGuard {
        fn drop(&mut self) {
            lock_unpoisoned(&self.log).push(self.label.to_string());
        }
    }

    #[tokio::test]
    async fn phase6c_final_spawn_observable_only_after_guard_drops() {
        let tmp = tempfile::tempdir().unwrap();
        let state = Arc::new(post_upload_test_state(
            tmp.path(),
            PostUploadAction::SleepMode,
            false,
            None,
        ));
        let stash: PendingPostUploadStash = Arc::new(std::sync::Mutex::new(None));
        assert!(
            stash_pending_post_upload_action(&state, &data_sent_context(), &stash),
            "claim-held registration stashes the pending action"
        );
        assert!(lock_unpoisoned(&stash).is_some());

        let sequence = Arc::new(std::sync::Mutex::new(Vec::new()));
        let executor = Arc::new(FakePostUploadExecutor::new(vec![], false));
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let handle_slot: Arc<std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>> =
            Arc::new(std::sync::Mutex::new(None));

        let sequence_spawn = Arc::clone(&sequence);
        let executor_spawn = Arc::clone(&executor);
        let state_spawn = Arc::clone(&state);
        let order_spawn = Arc::clone(&order);
        let taskbar_spawn = Arc::clone(&taskbar);
        let handle_spawn = Arc::clone(&handle_slot);
        // The production call path: drop sleep inhibition, drop
        // taskbar guard, THEN spawn the detached task from the
        // stash. The spawn closure records synchronously and runs
        // the real `execute_post_upload_action` body on the
        // recording fake executor inside the spawned task.
        spawn_pending_post_upload_after_teardown(
            RecordingDropGuard {
                log: Arc::clone(&sequence),
                label: "drop:sleep-inhibition",
            },
            RecordingDropGuard {
                log: Arc::clone(&sequence),
                label: "drop:taskbar-guard",
            },
            &stash,
            move |pending| {
                lock_unpoisoned(&sequence_spawn).push("spawn".to_string());
                let handle = tokio::spawn(async move {
                    let deps = recording_post_upload_deps(
                        &executor_spawn,
                        &order_spawn,
                        &taskbar_spawn,
                        None,
                        std::time::Duration::ZERO,
                        std::time::Duration::ZERO,
                    );
                    execute_post_upload_action(
                        &*state_spawn,
                        &pending.token,
                        pending.generation,
                        &deps,
                    )
                    .await;
                });
                *lock_unpoisoned(&handle_spawn) = Some(handle);
            },
        );

        let handle = lock_unpoisoned(&handle_slot)
            .take()
            .expect("spawn closure ran and stored its task handle");
        handle.await.unwrap();
        assert!(lock_unpoisoned(&stash).is_none(), "stash taken at spawn");

        let recorded = lock_unpoisoned(&sequence).clone();
        assert_eq!(
            recorded,
            vec![
                "drop:sleep-inhibition".to_string(),
                "drop:taskbar-guard".to_string(),
                "spawn".to_string(),
            ],
            "spawn must be observable only after both guard drops"
        );
        let spawn_index = recorded.iter().position(|e| e == "spawn").unwrap();
        for guard in ["drop:sleep-inhibition", "drop:taskbar-guard"] {
            let guard_index = recorded.iter().position(|e| e == guard).unwrap();
            assert!(
                guard_index < spawn_index,
                "{guard} must drop before spawn: {recorded:?}"
            );
        }
        assert_eq!(
            executor.calls_snapshot(),
            vec!["suspend:false".to_string()],
            "the detached task spawned after teardown still executes"
        );
    }

    #[tokio::test]
    async fn phase6c_final_new_session_in_registration_gap_suppresses_dispatch() {
        let tmp = tempfile::tempdir().unwrap();
        let state = post_upload_test_state(tmp.path(), PostUploadAction::SleepMode, false, None);
        let stash: PendingPostUploadStash = Arc::new(std::sync::Mutex::new(None));
        assert!(stash_pending_post_upload_action(
            &state,
            &data_sent_context(),
            &stash
        ));
        let registered_token = lock_unpoisoned(&stash)
            .as_ref()
            .expect("pending action stashed")
            .token
            .clone();
        assert!(!registered_token.is_cancelled());

        // Gap: claim released after registration, then a new
        // session starts before the spawn frame spawns. The new
        // session is the claim holder: it bumps the generation,
        // cancels the slot token, and holds the claim.
        cancel_pending_post_upload_at_new_session_start(&state);
        state
            .session_claim
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(registered_token.is_cancelled());
        assert_eq!(
            state
                .session_generation
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );

        let captured: Arc<std::sync::Mutex<Option<PendingPostUploadAction>>> =
            Arc::new(std::sync::Mutex::new(None));
        let captured_spawn = Arc::clone(&captured);
        spawn_pending_post_upload_after_teardown((), (), &stash, move |pending| {
            *lock_unpoisoned(&captured_spawn) = Some(pending);
        });
        assert!(
            lock_unpoisoned(&stash).is_none(),
            "stash taken at spawn even in the gap case"
        );
        let pending = lock_unpoisoned(&captured)
            .take()
            .expect("detached task was spawned from the stash");

        let executor = FakePostUploadExecutor::new(vec![], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::ZERO,
            std::time::Duration::ZERO,
        );
        execute_post_upload_action(&state, &pending.token, pending.generation, &deps).await;

        assert!(
            executor.calls_snapshot().is_empty(),
            "new session in the gap must suppress dispatch entirely"
        );
        assert!(
            lock_unpoisoned(&taskbar).is_empty(),
            "tail reset is generation-suppressed after the bump"
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
    }

    #[tokio::test]
    async fn phase6c_final_mid_wait_action_reread_executes_new_action() {
        let tmp = tempfile::tempdir().unwrap();
        // Registered under SleepMode; the action flips to Hibernate
        // after the first exists-check, during the postpone wait.
        let state = post_upload_test_state(
            tmp.path(),
            PostUploadAction::SleepMode,
            true,
            Some("PlayerOne.exe"),
        );
        let pending = register_pending_post_upload_action(&state, &data_sent_context())
            .expect("gate passes and slot is free");
        let executor = FakePostUploadExecutor::new(vec![true, true, false], false);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let taskbar = Arc::new(std::sync::Mutex::new(Vec::new()));
        let deps = recording_post_upload_deps(
            &executor,
            &order,
            &taskbar,
            None,
            std::time::Duration::from_millis(5),
            std::time::Duration::ZERO,
        );
        // Bumper pattern (cf. the generation-changed test above):
        // flip the selection as soon as the first exists-check has
        // been recorded, while the wait is still polling.
        let flipper = async {
            while executor.exists_call_count() == 0 {
                tokio::task::yield_now().await;
            }
            set_post_upload_action_impl(&state, PostUploadAction::Hibernate);
        };

        tokio::join!(
            execute_post_upload_action(&state, &pending.token, pending.generation, &deps),
            flipper
        );

        assert_eq!(
            executor.calls_snapshot(),
            vec![
                "exists:PlayerOne".to_string(),
                "exists:PlayerOne".to_string(),
                "exists:PlayerOne".to_string(),
                "suspend:true".to_string(),
            ],
            "the action re-read after the wait executes, not the entered one"
        );
        assert!(lock_unpoisoned(&state.pending_post_upload).is_none());
    }

    #[test]
    fn task5_cancel_sign_in_cancels_and_removes_or_noops() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let account_guid = Uuid::new_v4();
        let cancel = tokio_util::sync::CancellationToken::new();
        state
            .sign_in_cancel
            .lock()
            .unwrap()
            .insert(account_guid, cancel.clone());

        cancel_sign_in_impl(&state, account_guid);

        assert!(cancel.is_cancelled());
        assert!(
            !state
                .sign_in_cancel
                .lock()
                .unwrap()
                .contains_key(&account_guid)
        );
        cancel_sign_in_impl(&state, account_guid); // absent no-op
    }

    #[test]
    fn task5_start_uploads_real_ipc_command_works_outside_tokio_runtime() {
        use tauri::{Listener, Manager};

        let tmp = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .invoke_handler(tauri::generate_handler![super::start_uploads])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(test_state(tmp.path()));

        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        // Tauri sync commands run inline on an IPC callback thread with no
        // current Tokio runtime. This test deliberately uses plain #[test],
        // not #[tokio::test], to reproduce the real command runtime shape.
        assert!(tokio::runtime::Handle::try_current().is_err());

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        {
            let events = Arc::clone(&events);
            app.listen(UPLOAD_SESSION_STARTED_EVENT, move |event| {
                events.lock().unwrap().push((
                    UPLOAD_SESSION_STARTED_EVENT.to_string(),
                    event.payload().to_string(),
                ));
            });
        }
        {
            let events = Arc::clone(&events);
            app.listen(UPLOAD_SESSION_FINISHED_EVENT, move |event| {
                events.lock().unwrap().push((
                    UPLOAD_SESSION_FINISHED_EVENT.to_string(),
                    event.payload().to_string(),
                ));
            });
        }

        let request = tauri::webview::InvokeRequest {
            cmd: "start_uploads".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: tauri::ipc::InvokeBody::Json(serde_json::json!({
                "resumeUploads": false,
            })),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        };

        let response = tauri::test::get_ipc_response(&webview, request).unwrap();
        let response_json: serde_json::Value = response.deserialize().unwrap();
        assert_eq!(response_json, serde_json::json!({ "accepted": true }));

        // Session events are emitted by the spawned session; session-finished
        // proves `run` returned. No sleeps are needed beyond this bounded
        // condition wait. This session has no matching uploads (`NothingDone`).
        for _ in 0..500 {
            if events
                .lock()
                .unwrap()
                .iter()
                .any(|(name, _)| name == UPLOAD_SESSION_FINISHED_EVENT)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let events = events.lock().unwrap().clone();
        let started = events
            .iter()
            .filter(|(name, _)| name == UPLOAD_SESSION_STARTED_EVENT)
            .count();
        let finished = events
            .iter()
            .filter(|(name, _)| name == UPLOAD_SESSION_FINISHED_EVENT)
            .count();
        assert_eq!(started, 1, "{events:?}");
        assert_eq!(finished, 1, "{events:?}");
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(events[0].0, UPLOAD_SESSION_STARTED_EVENT);
        assert_eq!(events[1].0, UPLOAD_SESSION_FINISHED_EVENT);

        let started_payload: serde_json::Value = serde_json::from_str(&events[0].1).unwrap();
        assert_eq!(started_payload, serde_json::json!({}));
        let finished_payload: serde_json::Value = serde_json::from_str(&events[1].1).unwrap();
        assert_eq!(
            finished_payload,
            serde_json::json!({
                "result": "NothingDone",
                "data_sent": false,
                "upload_stopped": false,
            })
        );

        let session_claim = app.state::<AppState>().session_claim.clone();
        assert!(!session_claim.load(std::sync::atomic::Ordering::SeqCst));
    }

    // --- Phase 6a Task 1: Windows taskbar progress ---

    #[test]
    fn taskbar_progress_percent_maps_fraction_and_clamps_to_0_100() {
        assert_eq!(taskbar_progress_percent(0.0), 0);
        assert_eq!(taskbar_progress_percent(0.5), 50);
        assert_eq!(taskbar_progress_percent(1.0), 100);
        assert_eq!(taskbar_progress_percent(-0.25), 0);
        assert_eq!(taskbar_progress_percent(1.25), 100);
        assert_eq!(taskbar_progress_percent(f32::NAN), 0);
    }

    // --- Task 8: accounts + auto-set playlists ---

    fn task8_account(guid: &str, name: &str) -> YoutubeAccount {
        YoutubeAccount {
            guid: Uuid::parse_str(guid).unwrap(),
            name: name.to_string(),
            refresh_token: Some("test-refresh-token".to_string()),
            refresh_token_custom_api_credentials: None,
        }
    }

    fn task8_template(
        guid: &str,
        account: Uuid,
        playlist_id: Option<&str>,
        set_after: bool,
        upload_ids: Vec<Uuid>,
    ) -> crate::domain::template::Template {
        crate::domain::template::Template {
            guid: Uuid::parse_str(guid).unwrap(),
            created: stamp(),
            last_modified: stamp(),
            name: format!("Template {guid}"),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids,
            image_file_path: None,
            template_mode: crate::domain::enums::TemplateMode::FolderBased,
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist_id: playlist_id.map(str::to_string),
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: set_after,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: account,
            enable_automation: false,
            automation_settings: None,
        }
    }

    fn task8_upload(
        guid: &str,
        account: Uuid,
        template_id: Option<Uuid>,
        status: UplStatus,
        video_id: Option<&str>,
        playlist_id: Option<&str>,
    ) -> Upload {
        Upload {
            guid: Uuid::parse_str(guid).unwrap(),
            title: format!("Upload {guid}"),
            status,
            video_id: video_id.map(str::to_string),
            playlist_id: playlist_id.map(str::to_string),
            template_id,
            youtube_account_id: account,
            ..sample_upload()
        }
    }

    #[test]
    fn task8_create_and_rename_account_persist_immediately() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        assert!(create_account_impl(&state, "   ".to_string()).is_err());

        let created = create_account_impl(&state, "New Acc".to_string()).unwrap();
        assert_eq!(created.name, "New Acc");
        assert!(!created.is_authenticated);
        let account_file = std::fs::read_to_string(tmp.path().join("accountlist.json")).unwrap();
        assert!(account_file.contains("New Acc"), "{account_file}");

        let renamed =
            update_account_name_impl(&state, created.guid, "Renamed Acc".to_string()).unwrap();
        assert_eq!(renamed.name, "Renamed Acc");
        assert_eq!(renamed.guid, created.guid);
        let account_file = std::fs::read_to_string(tmp.path().join("accountlist.json")).unwrap();
        assert!(account_file.contains("Renamed Acc"), "{account_file}");
        assert!(!account_file.contains("New Acc"), "{account_file}");

        assert!(update_account_name_impl(&state, Uuid::new_v4(), "X".to_string()).is_err());
    }

    #[test]
    fn task8_delete_account_cascades_and_persists_survivor_sets() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let victim = Uuid::parse_str("aaaaaaaa-1111-4111-8111-111111111111").unwrap();
        let survivor = Uuid::parse_str("bbbbbbbb-2222-4222-8222-222222222222").unwrap();
        let t_victim = task8_template(
            "cccccccc-1111-4111-8111-111111111111",
            victim,
            Some("PL-VICTIM"),
            false,
            vec![
                Uuid::parse_str("dddddddd-1111-4111-8111-111111111111").unwrap(),
                Uuid::parse_str("dddddddd-2222-4222-8222-222222222222").unwrap(),
            ],
        );
        let t_survivor_guid = Uuid::parse_str("cccccccc-2222-4222-8222-222222222222").unwrap();
        let u_survivor = Uuid::parse_str("dddddddd-3333-4333-8333-333333333333").unwrap();
        let graph = ContentGraph {
            accounts: vec![
                task8_account(&victim.to_string(), "Victim"),
                task8_account(&survivor.to_string(), "Survivor"),
            ],
            playlists: vec![
                Playlist {
                    playlist_id: "PL-VICTIM".to_string(),
                    title: "Victim Playlist".to_string(),
                    created: stamp(),
                    last_modified: stamp(),
                    not_exists_on_youtube: false,
                    youtube_account_id: victim,
                },
                Playlist {
                    playlist_id: "PL-SURVIVOR".to_string(),
                    title: "Survivor Playlist".to_string(),
                    created: stamp(),
                    last_modified: stamp(),
                    not_exists_on_youtube: false,
                    youtube_account_id: survivor,
                },
            ],
            templates: vec![
                t_victim.clone(),
                task8_template(
                    &t_survivor_guid.to_string(),
                    survivor,
                    Some("PL-SURVIVOR"),
                    false,
                    vec![u_survivor],
                ),
            ],
            uploads_all: vec![
                task8_upload(
                    "dddddddd-1111-4111-8111-111111111111",
                    victim,
                    Some(t_victim.guid),
                    UplStatus::Finished,
                    Some("vid-victim-1"),
                    None,
                ),
                task8_upload(
                    "dddddddd-2222-4222-8222-222222222222",
                    victim,
                    Some(t_victim.guid),
                    UplStatus::ReadyForUpload,
                    None,
                    None,
                ),
                task8_upload(
                    &u_survivor.to_string(),
                    survivor,
                    Some(t_survivor_guid),
                    UplStatus::ReadyForUpload,
                    None,
                    Some("PL-SURVIVOR"),
                ),
            ],
            upload_list_order: vec![
                Uuid::parse_str("dddddddd-1111-4111-8111-111111111111").unwrap(),
                Uuid::parse_str("dddddddd-2222-4222-8222-222222222222").unwrap(),
                u_survivor,
            ],
        };
        state.store.replace_graph(graph);

        let result = delete_account_impl(&state, victim).unwrap();
        assert_eq!(result.removed_uploads, 2);
        assert_eq!(result.removed_templates, 1);
        assert_eq!(result.removed_playlists, 1);

        let after = state.store.graph_snapshot();
        assert_eq!(after.accounts.len(), 1);
        assert_eq!(after.accounts[0].guid, survivor);
        assert_eq!(after.templates.len(), 1);
        assert_eq!(after.templates[0].guid, t_survivor_guid);
        assert_eq!(after.playlists.len(), 1);
        assert_eq!(after.playlists[0].playlist_id, "PL-SURVIVOR");
        assert_eq!(after.uploads_all.len(), 1);
        assert_eq!(after.uploads_all[0].guid, u_survivor);
        assert_eq!(after.upload_list_order, vec![u_survivor]);

        // all affected lists persisted synchronously
        let accounts_file = std::fs::read_to_string(tmp.path().join("accountlist.json")).unwrap();
        assert!(!accounts_file.contains("Victim"), "{accounts_file}");
        assert!(accounts_file.contains("Survivor"), "{accounts_file}");
        let templates_file = std::fs::read_to_string(tmp.path().join("templatelist.json")).unwrap();
        assert!(!templates_file.contains(&t_victim.guid.to_string()), "{templates_file}");
        assert!(templates_file.contains(&t_survivor_guid.to_string()), "{templates_file}");
        let playlists_file = std::fs::read_to_string(tmp.path().join("playlistlist.json")).unwrap();
        assert!(!playlists_file.contains("PL-VICTIM"), "{playlists_file}");
        assert!(playlists_file.contains("PL-SURVIVOR"), "{playlists_file}");
        let uploads_file = std::fs::read_to_string(tmp.path().join("uploads.json")).unwrap();
        assert!(!uploads_file.contains("vid-victim-1"), "{uploads_file}");
        let list_file = std::fs::read_to_string(tmp.path().join("uploadlist.json")).unwrap();
        assert!(list_file.contains(&u_survivor.to_string()), "{list_file}");
        assert!(
            !list_file.contains("dddddddd-1111-4111-8111-111111111111"),
            "{list_file}"
        );

        // last-account refusal + unknown account
        let last_error = delete_account_impl(&state, survivor).unwrap_err();
        assert!(last_error.contains("last"), "{last_error}");
        assert!(delete_account_impl(&state, Uuid::new_v4()).is_err());
    }

    #[tokio::test]
    async fn task8_run_auto_set_playlists_groups_skips_gates_and_adds() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.query-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        // PL1 currently contains only vid-already on YouTube.
        Mock::given(method("GET"))
            .and(path("/playlistItems"))
            .and(query_param("playlistId", "PL1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [{ "snippet": { "resourceId": { "videoId": "vid-already" } } }]
            })))
            .mount(&server)
            .await;
        // vid-added is public, vid-private is not.
        Mock::given(method("GET"))
            .and(path("/videos"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items": [
                    { "id": "vid-added", "status": { "privacyStatus": "public" } },
                    { "id": "vid-private", "status": { "privacyStatus": "private" } }
                ]
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/playlistItems"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;
        state.token_service = Arc::new(crate::youtube::TokenService::with_token_endpoint(
            format!("{}/token", server.uri()),
        ));

        let account = Uuid::parse_str(ACCT).unwrap();
        let t_main = Uuid::parse_str(T1).unwrap();
        let t_other = Uuid::parse_str("61ed37cf-2e7c-4f98-8348-9b469a76fc67").unwrap();
        let guids = [
            "11111111-0000-4000-8000-000000000001",
            "11111111-0000-4000-8000-000000000002",
            "11111111-0000-4000-8000-000000000003",
            "11111111-0000-4000-8000-000000000004",
            "11111111-0000-4000-8000-000000000005",
            "11111111-0000-4000-8000-000000000006",
        ];
        let parsed: Vec<Uuid> = guids.iter().map(|g| Uuid::parse_str(g).unwrap()).collect();
        let graph = ContentGraph {
            accounts: vec![task8_account(ACCT, "Main")],
            playlists: vec![Playlist {
                playlist_id: "PL1".to_string(),
                title: "Main Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: account,
            }],
            templates: vec![
                task8_template(&t_main.to_string(), account, Some("PL1"), true, parsed[..4].to_vec()),
                task8_template(&t_other.to_string(), account, Some("PL1"), false, vec![parsed[5]]),
            ],
            uploads_all: vec![
                task8_upload(&guids[0], account, Some(t_main), UplStatus::Finished, Some("vid-already"), None),
                task8_upload(&guids[1], account, Some(t_main), UplStatus::Finished, Some("vid-added"), None),
                task8_upload(&guids[2], account, Some(t_main), UplStatus::Finished, Some("vid-private"), None),
                task8_upload(&guids[3], account, Some(t_main), UplStatus::ReadyForUpload, Some("vid-unfinished"), None),
                task8_upload(&guids[4], account, Some(t_main), UplStatus::Finished, Some("vid-hasplaylist"), Some("PL1")),
                task8_upload(&guids[5], account, Some(t_other), UplStatus::Finished, Some("vid-other-template"), None),
            ],
            upload_list_order: parsed.clone(),
        };
        state.store.replace_graph(graph);
        let before_stamp = state.store.settings_snapshot().last_auto_add_to_playlist;

        let result = run_auto_set_playlists_with_endpoints(
            &state,
            &format!("{}/playlistItems", server.uri()),
            &format!("{}/videos", server.uri()),
            &format!("{}/playlistItems", server.uri()),
            &|_| {},
        )
        .await
        .unwrap();

        assert_eq!(result.added_count, 1, "{result:?}");
        assert_eq!(result.already_in_playlist_count, 1, "{result:?}");
        assert_eq!(result.not_public_count, 1, "{result:?}");
        assert_eq!(result.failed_add_count, 0, "{result:?}");
        assert!(!result.success, "already-in removal clears success: {result:?}");
        let codes: Vec<&str> = result.messages.iter().map(|m| m.code.as_str()).collect();
        assert!(codes.contains(&"INF0008"), "{codes:?}");
        assert!(codes.contains(&"INF0012"), "{codes:?}");

        let after = state.store.graph_snapshot();
        let playlist_of = |guid: Uuid| {
            after
                .uploads_all
                .iter()
                .find(|u| u.guid == guid)
                .unwrap()
                .playlist_id
                .clone()
        };
        assert_eq!(playlist_of(parsed[0]).as_deref(), Some("PL1")); // already-in assigned
        assert_eq!(playlist_of(parsed[1]).as_deref(), Some("PL1")); // added
        assert_eq!(playlist_of(parsed[2]), None); // private: gated, no add
        assert_eq!(playlist_of(parsed[3]), None); // unfinished: not grouped
        assert_eq!(playlist_of(parsed[5]), None); // template not eligible

        // exactly one add POST (for vid-added)
        let requests = server.received_requests().await.unwrap();
        let adds = requests
            .iter()
            .filter(|r| r.method == wiremock::http::Method::POST && r.url.path() == "/playlistItems")
            .count();
        assert_eq!(adds, 1, "{requests:?}");

        // last-auto-add stamped + persisted
        let settings_after = state.store.settings_snapshot();
        assert_ne!(settings_after.last_auto_add_to_playlist, before_stamp);
        assert_eq!(result.last_auto_add_to_playlist, settings_after.last_auto_add_to_playlist);
        assert!(tmp.path().join("settings.json").exists());
        assert!(!state.auto_set_running.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[tokio::test]
    async fn task8_run_auto_set_playlists_playlist_404_marks_not_exists() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.query-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/playlistItems"))
            .respond_with(ResponseTemplate::new(404).set_body_string("gone"))
            .mount(&server)
            .await;
        state.token_service = Arc::new(crate::youtube::TokenService::with_token_endpoint(
            format!("{}/token", server.uri()),
        ));

        let account = Uuid::parse_str(ACCT).unwrap();
        let upload_guid = Uuid::parse_str("11111111-0000-4000-8000-000000000007").unwrap();
        let graph = ContentGraph {
            accounts: vec![task8_account(ACCT, "Main")],
            playlists: vec![Playlist {
                playlist_id: "PL-GONE".to_string(),
                title: "Gone Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: account,
            }],
            templates: vec![task8_template(
                T1,
                account,
                Some("PL-GONE"),
                true,
                vec![upload_guid],
            )],
            uploads_all: vec![task8_upload(
                &upload_guid.to_string(),
                account,
                Some(Uuid::parse_str(T1).unwrap()),
                UplStatus::Finished,
                Some("vid-x"),
                None,
            )],
            upload_list_order: vec![upload_guid],
        };
        state.store.replace_graph(graph);

        let result = run_auto_set_playlists_with_endpoints(
            &state,
            &format!("{}/playlistItems", server.uri()),
            &format!("{}/videos", server.uri()),
            &format!("{}/playlistItems", server.uri()),
            &|_| {},
        )
        .await
        .unwrap();

        assert!(!result.success);
        assert_eq!(result.removed_playlist_count, 1, "{result:?}");
        assert_eq!(result.added_count, 0);
        let codes: Vec<&str> = result.messages.iter().map(|m| m.code.as_str()).collect();
        assert!(codes.contains(&"INF0006"), "{codes:?}");
        assert!(codes.contains(&"INF0015"), "{codes:?}");
        let after = state.store.graph_snapshot();
        assert!(after.playlists[0].not_exists_on_youtube);
        assert_eq!(after.uploads_all[0].playlist_id, None);
    }

    #[tokio::test]
    async fn task8_run_auto_set_playlists_no_eligible_uploads_no_http() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let before_stamp = state.store.settings_snapshot().last_auto_add_to_playlist;
        // unreachable endpoints: any HTTP attempt would fail the run
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            "http://127.0.0.1:1/playlistItems",
            "http://127.0.0.1:1/videos",
            "http://127.0.0.1:1/playlistItems",
            &|_| {},
        )
        .await
        .unwrap();
        assert!(result.success);
        assert_eq!(result.added_count, 0);
        let codes: Vec<&str> = result.messages.iter().map(|m| m.code.as_str()).collect();
        assert!(codes.contains(&"INF0016"), "{codes:?}");
        assert_ne!(
            state.store.settings_snapshot().last_auto_add_to_playlist,
            before_stamp
        );
    }

    // --- Phase 7a Task 1: create_youtube_playlist ---

    fn create_playlist_state(dir: &std::path::Path, server: &wiremock::MockServer) -> AppState {
        let mut state = test_state(dir);
        state.token_service = Arc::new(crate::youtube::TokenService::with_token_endpoint(
            format!("{}/token", server.uri()),
        ));
        state.store.replace_graph(ContentGraph {
            accounts: vec![task8_account(ACCT, "Main")],
            playlists: Vec::new(),
            templates: Vec::new(),
            uploads_all: Vec::new(),
            upload_list_order: Vec::new(),
        });
        state
    }

    async fn create_playlist_token_server(token_status: u16) -> wiremock::MockServer {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let mock = Mock::given(method("POST")).and(path("/token"));
        let mock = if token_status == 200 {
            mock.respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.create-playlist-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
        } else {
            mock.respond_with(
                ResponseTemplate::new(token_status).set_body_string("bad credentials"),
            )
        };
        mock.mount(&server).await;
        server
    }

    #[tokio::test]
    async fn create_youtube_playlist_success_posts_registers_and_persists() {
        use crate::youtube::dto::PlaylistPrivacy;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let server = create_playlist_token_server(200).await;
        Mock::given(method("POST"))
            .and(path("/youtube/v3/playlists"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "PL-created",
                "snippet": {"title": "Server-side title"}
            })))
            .mount(&server)
            .await;
        let state = create_playlist_state(tmp.path(), &server);
        let account = Uuid::parse_str(ACCT).unwrap();

        let view = create_youtube_playlist_with_endpoint(
            &state,
            account,
            "My New Playlist".to_string(),
            Some("A description".to_string()),
            PlaylistPrivacy::Private,
            &format!("{}/youtube/v3/playlists", server.uri()),
        )
        .await
        .unwrap();

        assert_eq!(view.status_information, None);
        let playlist = view.playlist.as_ref().expect("created playlist view");
        // Registered title is the REQUEST title, not the response snippet.
        assert_eq!(playlist.id, "PL-created");
        assert_eq!(playlist.title, "My New Playlist");
        assert_eq!(playlist.account_id, account);
        let view_json = serde_json::to_string(&view).unwrap();
        assert!(!view_json.contains("test-refresh-token"), "{view_json}");

        let graph = state.store.graph_snapshot();
        assert_eq!(graph.playlists.len(), 1);
        assert_eq!(graph.playlists[0].playlist_id, "PL-created");
        assert_eq!(graph.playlists[0].title, "My New Playlist");
        assert_eq!(graph.playlists[0].youtube_account_id, account);

        let disk =
            std::fs::read_to_string(&state.store.paths().playlist_list).unwrap();
        assert!(disk.contains("PL-created"), "{disk}");
        assert!(disk.contains("My New Playlist"), "{disk}");

        let requests = server.received_requests().await.unwrap();
        let posts: Vec<_> = requests
            .iter()
            .filter(|r| r.url.path() == "/youtube/v3/playlists")
            .collect();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].method, wiremock::http::Method::POST);
        let part = posts[0]
            .url
            .query_pairs()
            .find(|(k, _)| k == "part")
            .map(|(_, v)| v.into_owned());
        assert_eq!(part.as_deref(), Some("snippet,status"));
        let body: serde_json::Value =
            serde_json::from_str(&String::from_utf8(posts[0].body.clone()).unwrap()).unwrap();
        assert_eq!(body["snippet"]["title"], "My New Playlist");
        assert_eq!(body["snippet"]["description"], "A description");
        assert_eq!(body["status"]["privacyStatus"], "private");
    }

    #[tokio::test]
    async fn create_youtube_playlist_quota_maps_err0016_without_registering() {
        use crate::youtube::dto::PlaylistPrivacy;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let server = create_playlist_token_server(200).await;
        Mock::given(method("POST"))
            .and(path("/youtube/v3/playlists"))
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_string("{\"error\":{\"message\":\"quotaExceeded\"}}"),
            )
            .mount(&server)
            .await;
        let state = create_playlist_state(tmp.path(), &server);
        let account = Uuid::parse_str(ACCT).unwrap();

        let view = create_youtube_playlist_with_endpoint(
            &state,
            account,
            "My New Playlist".to_string(),
            None,
            PlaylistPrivacy::Private,
            &format!("{}/youtube/v3/playlists", server.uri()),
        )
        .await
        .unwrap();

        assert_eq!(view.playlist, None);
        let status = view.status_information.expect("quota status");
        assert_eq!(status.code, "ERR0016");
        assert!(status.message.contains("quotaExceeded"), "{}", status.message);
        assert!(state.store.graph_snapshot().playlists.is_empty());
    }

    #[tokio::test]
    async fn create_youtube_playlist_auth_maps_err0015_without_registering() {
        use crate::youtube::dto::PlaylistPrivacy;

        let tmp = tempfile::tempdir().unwrap();
        let server = create_playlist_token_server(401).await;
        let state = create_playlist_state(tmp.path(), &server);
        let account = Uuid::parse_str(ACCT).unwrap();

        let view = create_youtube_playlist_with_endpoint(
            &state,
            account,
            "My New Playlist".to_string(),
            None,
            PlaylistPrivacy::Private,
            &format!("{}/youtube/v3/playlists", server.uri()),
        )
        .await
        .unwrap();

        assert_eq!(view.playlist, None);
        let status = view.status_information.expect("auth status");
        assert_eq!(status.code, "ERR0015");
        assert!(
            status.message.contains("Could not create playlist."),
            "{}",
            status.message
        );
        assert!(state.store.graph_snapshot().playlists.is_empty());
        // The token fetch failed, so the playlists endpoint was never hit.
        assert_eq!(
            server
                .received_requests()
                .await
                .unwrap()
                .iter()
                .filter(|r| r.url.path() == "/youtube/v3/playlists")
                .count(),
            0
        );
    }

    #[tokio::test]
    async fn create_youtube_playlist_blank_title_errs_before_any_http() {
        use crate::youtube::dto::PlaylistPrivacy;

        let tmp = tempfile::tempdir().unwrap();
        let server = create_playlist_token_server(200).await;
        let state = create_playlist_state(tmp.path(), &server);
        let account = Uuid::parse_str(ACCT).unwrap();

        let error = create_youtube_playlist_with_endpoint(
            &state,
            account,
            "   ".to_string(),
            None,
            PlaylistPrivacy::Private,
            &format!("{}/youtube/v3/playlists", server.uri()),
        )
        .await
        .unwrap_err();

        assert_eq!(error, "Playlist title must not be null or empty.");
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
        assert!(state.store.graph_snapshot().playlists.is_empty());
    }

    #[tokio::test]
    async fn create_youtube_playlist_missing_account_errs_before_http() {
        use crate::youtube::dto::PlaylistPrivacy;

        let tmp = tempfile::tempdir().unwrap();
        let server = create_playlist_token_server(200).await;
        let state = create_playlist_state(tmp.path(), &server);
        let missing = Uuid::from_u128(999);

        let error = create_youtube_playlist_with_endpoint(
            &state,
            missing,
            "My New Playlist".to_string(),
            None,
            PlaylistPrivacy::Private,
            &format!("{}/youtube/v3/playlists", server.uri()),
        )
        .await
        .unwrap_err();

        assert!(error.contains("not found"), "{error}");
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn create_youtube_playlist_duplicate_response_id_registers_once() {
        use crate::youtube::dto::PlaylistPrivacy;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let server = create_playlist_token_server(200).await;
        Mock::given(method("POST"))
            .and(path("/youtube/v3/playlists"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "PL-existing",
                "snippet": {"title": "Server-side title"}
            })))
            .mount(&server)
            .await;
        let state = create_playlist_state(tmp.path(), &server);
        let account = Uuid::parse_str(ACCT).unwrap();
        let mut graph = state.store.graph_snapshot();
        graph.playlists.push(Playlist {
            playlist_id: "PL-existing".to_string(),
            title: "Existing".to_string(),
            created: stamp(),
            last_modified: stamp(),
            not_exists_on_youtube: false,
            youtube_account_id: account,
        });
        state.store.replace_graph(graph);

        let view = create_youtube_playlist_with_endpoint(
            &state,
            account,
            "Request Title".to_string(),
            None,
            PlaylistPrivacy::Public,
            &format!("{}/youtube/v3/playlists", server.uri()),
        )
        .await
        .unwrap();

        assert_eq!(view.status_information, None);
        assert_eq!(view.playlist.expect("playlist view").id, "PL-existing");
        let graph = state.store.graph_snapshot();
        assert_eq!(graph.playlists.len(), 1);
        assert_eq!(graph.playlists[0].title, "Existing");
    }

    // --- Phase 6a Task 3: auto-playlist timer pure functions / seed / DTO ---

    fn p6a_now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 11)
            .unwrap()
            .and_hms_opt(8, 0, 0)
            .unwrap()
    }

    #[test]
    fn p6a_next_auto_set_run_at_disabled_is_none() {
        assert_eq!(next_auto_set_run_at(p6a_now(), p6a_now(), false), None);
    }

    #[test]
    fn p6a_next_auto_set_run_at_within_window() {
        let now = p6a_now();
        let last = now - chrono::Duration::hours(1);
        assert_eq!(
            next_auto_set_run_at(last, now, true),
            Some(last + chrono::Duration::hours(12))
        );
    }

    #[test]
    fn p6a_next_auto_set_run_at_expired_returns_past_time() {
        let now = p6a_now();
        let last = now - chrono::Duration::hours(13);
        let next = next_auto_set_run_at(last, now, true).unwrap();
        assert_eq!(next, last + chrono::Duration::hours(12));
        assert!(next < now); // caller treats <= now as immediate
    }

    #[test]
    fn p6a_next_auto_set_run_at_min_value_stamp_does_not_overflow() {
        let now = p6a_now();
        let min = dotnet_min_naive();
        assert_eq!(
            next_auto_set_run_at(min, now, true),
            Some(min + chrono::Duration::hours(12))
        );
    }

    #[test]
    fn p6a_next_auto_set_run_at_far_future_overflow_falls_back_to_now() {
        let now = p6a_now();
        let far = NaiveDate::MAX.and_hms_opt(23, 59, 59).unwrap();
        assert_eq!(next_auto_set_run_at(far, now, true), Some(now));
    }

    #[test]
    fn p6a_auto_set_timer_seed_disabled() {
        let mut settings = UserSettings::default();
        settings.auto_set_playlists = false;
        let seed = derive_auto_set_timer(&settings, false, p6a_now());
        assert!(!seed.enabled);
        assert!(!seed.running);
        assert_eq!(seed.next_run_at, None);
        assert_eq!(seed.message, "Autosetting playlists is disabled.");
    }

    #[test]
    fn p6a_auto_set_timer_seed_enabled_future() {
        let mut settings = UserSettings::default();
        settings.auto_set_playlists = true;
        settings.last_auto_add_to_playlist = p6a_now() - chrono::Duration::hours(1);
        let seed = derive_auto_set_timer(&settings, false, p6a_now());
        assert!(seed.enabled);
        assert!(!seed.running);
        assert_eq!(seed.next_run_at.as_deref(), Some("2026-12-11 19:00:00"));
        assert_eq!(
            seed.message,
            "Next auto set playlists: 2026-12-11 19:00:00."
        );
    }

    #[test]
    fn p6a_auto_set_timer_seed_running() {
        let mut settings = UserSettings::default();
        settings.auto_set_playlists = true;
        settings.last_auto_add_to_playlist = p6a_now() - chrono::Duration::hours(1);
        let seed = derive_auto_set_timer(&settings, true, p6a_now());
        assert!(seed.enabled);
        assert!(seed.running);
        assert_eq!(seed.next_run_at.as_deref(), Some("2026-12-11 19:00:00"));
        assert_eq!(seed.message, "Auto setting playlists is running...");
    }

    #[test]
    fn p6a_initial_state_seeds_auto_set_timer() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let initial = get_initial_state_impl(&state);
        // default settings: auto-set disabled
        assert!(!initial.auto_set_timer.enabled);
        assert!(!initial.auto_set_timer.running);
        assert_eq!(initial.auto_set_timer.next_run_at, None);
        assert_eq!(
            initial.auto_set_timer.message,
            "Autosetting playlists is disabled."
        );
    }

    #[test]
    fn p6a_auto_set_event_and_seed_dto_serialize_snake_case_secret_free() {
        let event = AutoSettingPlaylistsChangedView {
            success: true,
            running: false,
            message: "x".to_string(),
        };
        let value: serde_json::Value = serde_json::to_value(&event).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"success": true, "running": false, "message": "x"})
        );
        let seed = AutoSetTimerView {
            enabled: true,
            running: false,
            next_run_at: Some("2026-12-11 19:00:00".to_string()),
            message: "Next auto set playlists: 2026-12-11 19:00:00.".to_string(),
        };
        let value: serde_json::Value = serde_json::to_value(&seed).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "enabled": true,
                "running": false,
                "next_run_at": "2026-12-11 19:00:00",
                "message": "Next auto set playlists: 2026-12-11 19:00:00."
            })
        );
        let rendered = value.to_string();
        assert!(!rendered.contains("secret"), "{rendered}");
        assert!(!rendered.contains("token"), "{rendered}");
    }

    #[tokio::test]
    async fn p6a_run_emits_running_then_completion() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            "http://127.0.0.1:1/playlistItems",
            "http://127.0.0.1:1/videos",
            "http://127.0.0.1:1/playlistItems",
            &move |view: AutoSettingPlaylistsChangedView| recorded.lock().unwrap().push(view),
        )
        .await
        .unwrap();
        assert!(result.success);
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(events[0].running && events[0].success, "{events:?}");
        assert_eq!(events[0].message, "Auto setting playlists is running...");
        assert!(!events[1].running && events[1].success, "{events:?}");
        assert!(
            events[1].message.contains("Starting autosetting playlists."),
            "{}",
            events[1].message
        );
        assert!(
            events[1].message.contains("No videos to add to playlists."),
            "{}",
            events[1].message
        );
    }

    #[tokio::test]
    async fn p6a_run_claim_failure_emits_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        state
            .auto_set_running
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            "http://127.0.0.1:1/playlistItems",
            "http://127.0.0.1:1/videos",
            "http://127.0.0.1:1/playlistItems",
            &move |view: AutoSettingPlaylistsChangedView| recorded.lock().unwrap().push(view),
        )
        .await;
        let error = result.unwrap_err();
        assert!(error.starts_with(ALREADY_RUNNING_ERROR_PREFIX), "{error}");
        assert!(events.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn p6a_completed_run_signals_auto_set_notify() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let notified = state.auto_set_notify.notified();
        tokio::pin!(notified);
        assert!(!notified.as_mut().enable());
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            "http://127.0.0.1:1/playlistItems",
            "http://127.0.0.1:1/videos",
            "http://127.0.0.1:1/playlistItems",
            &|_| {},
        )
        .await
        .unwrap();
        assert!(result.success);
        tokio::time::timeout(std::time::Duration::from_secs(2), notified)
            .await
            .expect("completion must signal auto_set_notify on claim release");
    }

    #[tokio::test]
    async fn p6a_run_inf0018_names_next_scheduled_time_when_enabled() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut settings = state.store.settings_snapshot();
        settings.auto_set_playlists = true;
        state.store.set_settings(settings);
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            "http://127.0.0.1:1/playlistItems",
            "http://127.0.0.1:1/videos",
            "http://127.0.0.1:1/playlistItems",
            &|_| {},
        )
        .await
        .unwrap();
        let inf0018 = result
            .messages
            .iter()
            .find(|message| message.code == "INF0018")
            .expect("INF0018 present when enabled");
        let expected_next = result.last_auto_add_to_playlist + chrono::Duration::hours(12);
        assert_eq!(
            inf0018.message,
            format!(
                "Next auto set playlists: {}.",
                expected_next.format("%Y-%m-%d %H:%M:%S")
            )
        );
    }

    #[tokio::test]
    async fn p6a_update_settings_toggle_notifies_scheduler_only_on_change() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let notified = state.auto_set_notify.notified();
        tokio::pin!(notified);
        assert!(!notified.as_mut().enable());
        update_settings_impl(
            &state,
            SettingsPatch {
                auto_set_playlists: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), notified)
            .await
            .expect("effective toggle change must notify");

        let notified = state.auto_set_notify.notified();
        tokio::pin!(notified);
        assert!(!notified.as_mut().enable());
        update_settings_impl(
            &state,
            SettingsPatch {
                auto_set_playlists: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let elapsed = tokio::time::timeout(std::time::Duration::from_millis(100), notified).await;
        assert!(elapsed.is_err(), "unchanged toggle must not notify");
    }

    #[tokio::test]
    async fn p6a_scheduler_claim_fail_holder_completion_in_window_still_recomputes() {
        // Pins the claim-failure lost-wakeup race (fix round 1): the
        // holder (manual run) completes *inside* the window between
        // the scheduler's failed claim and its wait — stamp advances,
        // flag released, completion signaled, all synchronously via
        // the `on_claim_failed` seam. The waiter registered at loop
        // top (before the runner attempt) must catch that signal and
        // the scheduler must recompute from the advanced stamp. A
        // waiter registered only after the Err loses the signal and
        // this test times out. Also pins: no running event is ever
        // emitted for the failed claim.
        let tmp = tempfile::tempdir().unwrap();
        let state = Arc::new(test_state(tmp.path()));
        let mut settings = state.store.settings_snapshot();
        settings.auto_set_playlists = true;
        settings.last_auto_add_to_playlist = p6a_now() - chrono::Duration::hours(13);
        state.store.set_settings(settings);
        // Holder (manual run in progress) owns the claim.
        state
            .auto_set_running
            .store(true, std::sync::atomic::Ordering::SeqCst);

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let emit = move |view: AutoSettingPlaylistsChangedView| {
            recorded.lock().unwrap().push(view);
        };
        let holder = state.clone();
        let on_claim_failed = move || {
            // Holder completes inside the claim-fail window — exactly
            // what a finished run does (AutoSetRunGuard::drop).
            let mut current = holder.store.settings_snapshot();
            current.last_auto_add_to_playlist = now_wall_clock();
            holder.store.set_settings(current);
            holder
                .auto_set_running
                .store(false, std::sync::atomic::Ordering::SeqCst);
            holder.auto_set_notify.notify_waiters();
        };

        let scheduler_state = state.clone();
        let handle = tokio::spawn(async move {
            run_auto_set_playlist_scheduler_with_endpoints(
                scheduler_state,
                "http://127.0.0.1:1/playlistItems",
                "http://127.0.0.1:1/videos",
                "http://127.0.0.1:1/playlistItems",
                &emit,
                Some(&on_claim_failed),
            )
            .await;
        });

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let next_message = loop {
            {
                let events = events.lock().unwrap();
                if let Some(view) = events.iter().find(|view| {
                    !view.running && view.message.starts_with("Next auto set playlists:")
                }) {
                    assert!(
                        events.iter().all(|view| !view.running),
                        "claim failure must never emit a running event: {events:?}"
                    );
                    break view.message.clone();
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "scheduler lost the holder-completion wakeup in the claim-fail window"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        };
        let stamp = state.store.settings_snapshot().last_auto_add_to_playlist;
        assert_eq!(
            next_message,
            next_auto_set_message(stamp + chrono::Duration::hours(12))
        );

        state.auto_set_cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("scheduler exits on cancel")
            .unwrap();
    }

    // --- Final fix wave: completion remains the last word, converter
    // preamble, pre-stamp failure completion ---

    #[test]
    fn p6a_join_auto_set_messages_prepends_quota_preamble() {
        use crate::domain::enums::StatusInformationType;
        let quota = crate::domain::status_information::StatusInformation {
            date_time: p6a_now(),
            code: "ERR0004".to_string(),
            message: "Could not add public videos to playlists:\nquota".to_string(),
            status_information_type: StatusInformationType::QuotaError
                | StatusInformationType::Other,
        };
        let joined = join_auto_set_messages(&[quota]);
        let expected_preamble = "VidUp's YouTube access is limited to a few requests per minute, try again in one minute.\n Also total requests per day are limitted, if the problem persists, API access may also be completely closed for today (API quota exceeded). Try again after midnight pacific time (UTC-8).";
        assert!(
            joined.starts_with(expected_preamble),
            "completion must start with the verbatim quota preamble: {joined}"
        );
        assert!(joined.contains("Could not add public videos to playlists:"));
        // Both flags: quota line first, then the auth line (converter
        // order, StatusInformationToStringConverter.cs:22-30).
        let both = crate::domain::status_information::StatusInformation {
            status_information_type: StatusInformationType::QuotaError
                | StatusInformationType::AuthenticationApiResponseError
                | StatusInformationType::Other,
            ..crate::domain::status_information::StatusInformation {
                date_time: p6a_now(),
                code: "ERR0004".to_string(),
                message: "both".to_string(),
                status_information_type: StatusInformationType::Other,
            }
        };
        let joined = join_auto_set_messages(&[both]);
        assert!(
            joined.starts_with(expected_preamble),
            "quota line must come first when both flags apply: {joined}"
        );
        assert!(
            joined.contains(
                "\nAuthentication denied. If the error is permanent, maybe try re-sign in under Settings->YouTube Account->Kebab Menu.\n"
            ),
            "auth line must follow the quota line when both flags apply: {joined}"
        );
    }

    #[test]
    fn p6a_join_auto_set_messages_prepends_auth_preamble_only() {
        use crate::domain::enums::StatusInformationType;
        let auth = crate::domain::status_information::StatusInformation {
            date_time: p6a_now(),
            code: "ERR0003".to_string(),
            message: "auth failed".to_string(),
            status_information_type: StatusInformationType::AuthenticationApiResponseError
                | StatusInformationType::Other,
        };
        let joined = join_auto_set_messages(&[auth]);
        let expected_preamble = "Authentication denied. If the error is permanent, maybe try re-sign in under Settings->YouTube Account->Kebab Menu.";
        assert!(
            joined.starts_with(expected_preamble),
            "completion must start with the verbatim auth preamble: {joined}"
        );
        assert!(!joined.contains("limitted"), "{joined}");
    }

    #[test]
    fn p6a_join_auto_set_messages_without_flags_is_unchanged() {
        let messages = vec![
            auto_set_message(p6a_now(), "INF0002", "Starting autosetting playlists."),
            auto_set_message(p6a_now(), "INF0016", "No videos to add to playlists."),
        ];
        assert_eq!(
            join_auto_set_messages(&messages),
            "2026-12-11 08:00:00 Starting autosetting playlists.\n\
             2026-12-11 08:00:00 No videos to add to playlists."
        );
        assert_eq!(join_auto_set_messages(&[]), "");
    }

    /// Polls until a non-running scheduler event appears, then waits a
    /// settle window so an erroneous standalone "next" event (emitted
    /// immediately after the run on the pre-fix scheduler) would land
    /// before the caller snapshots the event list.
    async fn p6a_wait_for_scheduler_terminal(
        events: &Arc<std::sync::Mutex<Vec<AutoSettingPlaylistsChangedView>>>,
    ) -> Vec<AutoSettingPlaylistsChangedView> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if events.lock().unwrap().iter().any(|view| !view.running) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "scheduler never emitted a terminal event: {:?}",
                events.lock().unwrap()
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        events.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn p6a_scheduler_own_run_completion_remains_last_event() {
        // Final-fix-wave pin: after a scheduler-triggered run the
        // completion event (which already carries INF0018) must remain
        // the last word — the scheduler must record the recomputed
        // next time silently instead of replacing the completion with
        // a standalone success=true "Next auto set playlists: …".
        let tmp = tempfile::tempdir().unwrap();
        let state = Arc::new(test_state(tmp.path()));
        let mut settings = state.store.settings_snapshot();
        settings.auto_set_playlists = true;
        settings.last_auto_add_to_playlist =
            now_wall_clock() - chrono::Duration::hours(13);
        state.store.set_settings(settings);

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let emit = move |view: AutoSettingPlaylistsChangedView| {
            recorded.lock().unwrap().push(view);
        };
        let scheduler_state = state.clone();
        let handle = tokio::spawn(async move {
            run_auto_set_playlist_scheduler_with_endpoints(
                scheduler_state,
                "http://127.0.0.1:1/playlistItems",
                "http://127.0.0.1:1/videos",
                "http://127.0.0.1:1/playlistItems",
                &emit,
                None,
            )
            .await;
        });

        let snapshot = p6a_wait_for_scheduler_terminal(&events).await;
        state.auto_set_cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("scheduler exits on cancel")
            .unwrap();

        assert_eq!(snapshot.len(), 2, "{snapshot:?}");
        assert!(snapshot[0].running && snapshot[0].success, "{snapshot:?}");
        let completion = snapshot.last().unwrap();
        assert!(!completion.running && completion.success, "{snapshot:?}");
        assert!(
            completion.message.contains("No videos to add to playlists."),
            "{}",
            completion.message
        );
        assert!(
            completion.message.contains("Next auto set playlists:"),
            "INF0018 must be inside the completion: {}",
            completion.message
        );
    }

    #[tokio::test]
    async fn p6a_scheduler_own_failed_run_completion_remains_last_event() {
        // Same pin for a scheduler-own run whose completion carries
        // success=false (playlist gone on YouTube): the standalone
        // next announce must not overwrite it with success=true.
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let mut owned_state = test_state(tmp.path());
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.query-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/playlistItems"))
            .respond_with(ResponseTemplate::new(404).set_body_string("gone"))
            .mount(&server)
            .await;
        owned_state.token_service = Arc::new(crate::youtube::TokenService::with_token_endpoint(
            format!("{}/token", server.uri()),
        ));

        let account = Uuid::parse_str(ACCT).unwrap();
        let upload_guid = Uuid::parse_str("11111111-0000-4000-8000-000000000007").unwrap();
        let graph = ContentGraph {
            accounts: vec![task8_account(ACCT, "Main")],
            playlists: vec![Playlist {
                playlist_id: "PL-GONE".to_string(),
                title: "Gone Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: account,
            }],
            templates: vec![task8_template(
                T1,
                account,
                Some("PL-GONE"),
                true,
                vec![upload_guid],
            )],
            uploads_all: vec![task8_upload(
                &upload_guid.to_string(),
                account,
                Some(Uuid::parse_str(T1).unwrap()),
                UplStatus::Finished,
                Some("vid-x"),
                None,
            )],
            upload_list_order: vec![upload_guid],
        };
        owned_state.store.replace_graph(graph);
        let mut settings = owned_state.store.settings_snapshot();
        settings.auto_set_playlists = true;
        settings.last_auto_add_to_playlist =
            now_wall_clock() - chrono::Duration::hours(13);
        owned_state.store.set_settings(settings);
        let state = Arc::new(owned_state);

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let emit = move |view: AutoSettingPlaylistsChangedView| {
            recorded.lock().unwrap().push(view);
        };
        let playlist_items = format!("{}/playlistItems", server.uri());
        let videos = format!("{}/videos", server.uri());
        let scheduler_state = state.clone();
        let handle = tokio::spawn(async move {
            run_auto_set_playlist_scheduler_with_endpoints(
                scheduler_state,
                &playlist_items,
                &videos,
                &playlist_items,
                &emit,
                None,
            )
            .await;
        });

        // Wait until the failed (success=false) completion shows.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let ready = events
                .lock()
                .unwrap()
                .iter()
                .any(|view| !view.running && !view.success);
            if ready {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "scheduler never emitted the failed completion: {:?}",
                events.lock().unwrap()
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let snapshot = events.lock().unwrap().clone();
        state.auto_set_cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("scheduler exits on cancel")
            .unwrap();

        assert_eq!(snapshot.len(), 2, "{snapshot:?}");
        assert!(snapshot[0].running && snapshot[0].success, "{snapshot:?}");
        let completion = snapshot.last().unwrap();
        assert!(!completion.running && !completion.success, "{snapshot:?}");
        assert!(
            completion
                .message
                .contains("All playlists with videos to add were removed on Youtube."),
            "{}",
            completion.message
        );
        assert!(
            completion.message.contains("Next auto set playlists:"),
            "INF0018 must be inside the completion: {}",
            completion.message
        );
    }

    #[tokio::test]
    async fn p6a_run_serialize_failure_emits_failure_completion_exactly_once() {
        // Failure injection without a new seam: a directory at the
        // atomic writer's tmp path (`settings.json.tmp`) makes the
        // final `serialize_settings` fail. The shared runner must end
        // in exactly one terminal failure completion (success=false,
        // running=false, message = the error) so the manual indicator
        // cannot stick at "running".
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("settings.json.tmp")).unwrap();
        let state = test_state(tmp.path());
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            "http://127.0.0.1:1/playlistItems",
            "http://127.0.0.1:1/videos",
            "http://127.0.0.1:1/playlistItems",
            &move |view: AutoSettingPlaylistsChangedView| recorded.lock().unwrap().push(view),
        )
        .await;
        let error = result.unwrap_err();
        assert!(!error.is_empty());
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(events[0].running && events[0].success, "{events:?}");
        assert!(!events[1].running && !events[1].success, "{events:?}");
        assert_eq!(events[1].message, error, "{events:?}");
    }

    #[tokio::test]
    async fn p6a_scheduler_own_failure_completion_remains_last_event() {
        // Scheduler-own pre-stamp failure path: the runner's failure
        // completion is the last word; the retry re-arm must be
        // recorded silently, not announced over it.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("settings.json.tmp")).unwrap();
        let state = Arc::new(test_state(tmp.path()));
        let mut settings = state.store.settings_snapshot();
        settings.auto_set_playlists = true;
        settings.last_auto_add_to_playlist =
            now_wall_clock() - chrono::Duration::hours(13);
        state.store.set_settings(settings);

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let emit = move |view: AutoSettingPlaylistsChangedView| {
            recorded.lock().unwrap().push(view);
        };
        let scheduler_state = state.clone();
        let handle = tokio::spawn(async move {
            run_auto_set_playlist_scheduler_with_endpoints(
                scheduler_state,
                "http://127.0.0.1:1/playlistItems",
                "http://127.0.0.1:1/videos",
                "http://127.0.0.1:1/playlistItems",
                &emit,
                None,
            )
            .await;
        });

        let snapshot = p6a_wait_for_scheduler_terminal(&events).await;
        state.auto_set_cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("scheduler exits on cancel")
            .unwrap();

        assert_eq!(snapshot.len(), 2, "{snapshot:?}");
        assert!(snapshot[0].running && snapshot[0].success, "{snapshot:?}");
        let completion = snapshot.last().unwrap();
        assert!(!completion.running && !completion.success, "{snapshot:?}");
        assert!(!completion.message.is_empty(), "{snapshot:?}");
        assert!(
            !completion.message.starts_with("Next auto set playlists:"),
            "failure completion must not be replaced by a next announce: {}",
            completion.message
        );
    }

    // --- Typing follow-up (F2): quota/auth types must survive the
    // runner into the joined completion messages end-to-end ---

    #[tokio::test]
    async fn p6a_run_quota_failure_completion_starts_with_quota_preamble() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "ya29.query-token",
                "expires_in": 3600,
                "token_type": "Bearer"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/playlistItems"))
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_string("{\"error\":{\"message\":\"quotaExceeded\"}}"),
            )
            .mount(&server)
            .await;
        state.token_service = Arc::new(crate::youtube::TokenService::with_token_endpoint(
            format!("{}/token", server.uri()),
        ));

        let account = Uuid::parse_str(ACCT).unwrap();
        let upload_guid = Uuid::parse_str("11111111-0000-4000-8000-000000000007").unwrap();
        let graph = ContentGraph {
            accounts: vec![task8_account(ACCT, "Main")],
            playlists: vec![Playlist {
                playlist_id: "PL1".to_string(),
                title: "Main Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: account,
            }],
            templates: vec![task8_template(
                T1,
                account,
                Some("PL1"),
                true,
                vec![upload_guid],
            )],
            uploads_all: vec![task8_upload(
                &upload_guid.to_string(),
                account,
                Some(Uuid::parse_str(T1).unwrap()),
                UplStatus::Finished,
                Some("vid-x"),
                None,
            )],
            upload_list_order: vec![upload_guid],
        };
        state.store.replace_graph(graph);

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            &format!("{}/playlistItems", server.uri()),
            &format!("{}/videos", server.uri()),
            &format!("{}/playlistItems", server.uri()),
            &move |view: AutoSettingPlaylistsChangedView| recorded.lock().unwrap().push(view),
        )
        .await
        .unwrap();
        assert!(!result.success, "{result:?}");

        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(events[0].running && events[0].success, "{events:?}");
        let completion = events.last().unwrap();
        assert!(!completion.running && !completion.success, "{events:?}");
        let expected_preamble = "VidUp's YouTube access is limited to a few requests per minute, try again in one minute.\n Also total requests per day are limitted, if the problem persists, API access may also be completely closed for today (API quota exceeded). Try again after midnight pacific time (UTC-8).";
        assert!(
            completion.message.starts_with(expected_preamble),
            "quota completion must start with the quota preamble: {}",
            completion.message
        );
        assert!(
            completion.message.contains("Could not receive playlist content:"),
            "{}",
            completion.message
        );
    }

    #[tokio::test]
    async fn p6a_run_auth_failure_completion_starts_with_auth_preamble() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let server = MockServer::start().await;
        // Token endpoint denies authentication (401 → ApiResponse,
        // typed AuthenticationError | AuthenticationApiResponseError
        // by the playlist-items service).
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(401).set_body_string("denied"))
            .mount(&server)
            .await;
        state.token_service = Arc::new(crate::youtube::TokenService::with_token_endpoint(
            format!("{}/token", server.uri()),
        ));

        let account = Uuid::parse_str(ACCT).unwrap();
        let upload_guid = Uuid::parse_str("11111111-0000-4000-8000-000000000007").unwrap();
        let graph = ContentGraph {
            accounts: vec![task8_account(ACCT, "Main")],
            playlists: vec![Playlist {
                playlist_id: "PL1".to_string(),
                title: "Main Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: account,
            }],
            templates: vec![task8_template(
                T1,
                account,
                Some("PL1"),
                true,
                vec![upload_guid],
            )],
            uploads_all: vec![task8_upload(
                &upload_guid.to_string(),
                account,
                Some(Uuid::parse_str(T1).unwrap()),
                UplStatus::Finished,
                Some("vid-x"),
                None,
            )],
            upload_list_order: vec![upload_guid],
        };
        state.store.replace_graph(graph);

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = events.clone();
        let result = run_auto_set_playlists_with_endpoints(
            &state,
            &format!("{}/playlistItems", server.uri()),
            &format!("{}/videos", server.uri()),
            &format!("{}/playlistItems", server.uri()),
            &move |view: AutoSettingPlaylistsChangedView| recorded.lock().unwrap().push(view),
        )
        .await
        .unwrap();
        assert!(!result.success, "{result:?}");

        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(events[0].running && events[0].success, "{events:?}");
        let completion = events.last().unwrap();
        assert!(!completion.running && !completion.success, "{events:?}");
        let expected_preamble = "Authentication denied. If the error is permanent, maybe try re-sign in under Settings->YouTube Account->Kebab Menu.";
        assert!(
            completion.message.starts_with(expected_preamble),
            "auth completion must start with the auth preamble: {}",
            completion.message
        );
        assert!(
            completion.message.contains("Could not receive playlist content:"),
            "{}",
            completion.message
        );
    }

    #[test]
    fn get_categories_returns_all_32_categories() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let categories = get_categories_impl(&state);
        assert_eq!(categories.len(), 32);
        let domain: Vec<(i32, String)> = crate::domain::category::CATEGORIES
            .iter()
            .map(|c| (c.id, c.name.to_string()))
            .collect();
        let actual: Vec<(i32, String)> =
            categories.iter().map(|c| (c.id, c.name.clone())).collect();
        assert_eq!(actual, domain);
    }

    #[test]
    fn get_settings_returns_secret_free_view_of_current_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut settings = UserSettings::default();
        settings.client_secret = Some(SENTINEL_CLIENT_SECRET.to_string());
        settings.client_id = Some("client-id".to_string());
        settings.trace = true;
        state.store.set_settings(settings);
        let view = get_settings_impl(&state);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains(SENTINEL_CLIENT_SECRET), "{json}");
        assert_eq!(view.has_client_secret, true);
        assert_eq!(view.client_id.as_deref(), Some("client-id"));
        assert!(view.trace);
    }

    #[test]
    fn get_initial_state_shape_and_secret_free() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let mut settings = UserSettings::default();
        settings.client_secret = Some(SENTINEL_CLIENT_SECRET.to_string());
        state.store.set_settings(settings);

        let template = crate::domain::template::Template {
            guid: Uuid::parse_str(T1).unwrap(),
            created: stamp(),
            last_modified: stamp(),
            name: "T".to_string(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids: Vec::new(),
            image_file_path: None,
            template_mode: crate::domain::enums::TemplateMode::FolderBased,
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: Uuid::parse_str(ACCT).unwrap(),
            enable_automation: false,
            automation_settings: None,
        };
        let graph = ContentGraph {
            accounts: vec![YoutubeAccount {
                guid: Uuid::parse_str(ACCT).unwrap(),
                name: "DefaultAccount".to_string(),
                refresh_token: Some(SENTINEL_REFRESH_TOKEN.to_string()),
                refresh_token_custom_api_credentials: Some(
                    SENTINEL_REFRESH_TOKEN_CUSTOM.to_string(),
                ),
            }],
            playlists: vec![Playlist {
                playlist_id: "FirstPlaylistId".to_string(),
                title: "First Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: Uuid::parse_str(ACCT).unwrap(),
            }],
            templates: vec![template],
            uploads_all: vec![sample_upload()],
            upload_list_order: vec![Uuid::parse_str(U1).unwrap()],
        };
        state.store.replace_graph(graph);
        state.load_outcome = LoadOutcomeSummary {
            reserialize: ReserializeFlags::default(),
            backup_recovered_files: Vec::new(),
        };

        let initial = get_initial_state_impl(&state);
        let json = serde_json::to_string(&initial).unwrap();
        for sentinel in [
            SENTINEL_REFRESH_TOKEN,
            SENTINEL_REFRESH_TOKEN_CUSTOM,
            SENTINEL_CLIENT_SECRET,
            SENTINEL_SESSION_URI,
        ] {
            assert!(!json.contains(sentinel), "{sentinel} leaked in {json}");
        }
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        for key in [
            "uploads",
            "templates",
            "playlists",
            "accounts",
            "settings",
            "load",
        ] {
            assert!(value.get(key).is_some(), "missing {key} in {json}");
        }
        assert_eq!(value["uploads"].as_array().unwrap().len(), 1);
        assert_eq!(value["templates"].as_array().unwrap().len(), 1);
        assert_eq!(value["playlists"].as_array().unwrap().len(), 1);
        assert_eq!(value["accounts"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn get_initial_state_load_view_is_uniformly_snake_case() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        state.load_outcome = LoadOutcomeSummary {
            reserialize: ReserializeFlags {
                all_uploads: true,
                upload_list: false,
                template_list: true,
                playlist_list: false,
                youtube_account_list: true,
            },
            backup_recovered_files: vec!["settings.json".to_string()],
        };
        let initial = get_initial_state_impl(&state);
        let value = serde_json::to_value(&initial).unwrap();
        let load = value["load"].as_object().unwrap();
        let reserialize = load["reserialize"].as_object().unwrap();
        // ONE consistent snake_case scheme for ALL fields
        for key in [
            "all_uploads",
            "upload_list",
            "template_list",
            "playlist_list",
            "youtube_account_list",
        ] {
            assert!(
                reserialize.contains_key(key),
                "missing {key} in {reserialize:?}"
            );
        }
        assert_eq!(reserialize.len(), 5);
        assert!(!reserialize.contains_key("allUploads"), "{reserialize:?}");
        assert!(load.contains_key("backup_recovered_files"), "{load:?}");
        assert!(!load.contains_key("backupRecoveredFiles"), "{load:?}");
        assert_eq!(reserialize["all_uploads"], true);
        assert_eq!(reserialize["template_list"], true);
        assert_eq!(reserialize["youtube_account_list"], true);
        assert_eq!(load["backup_recovered_files"][0], "settings.json");
    }

    #[test]
    fn update_settings_applies_partial_patch_and_serializes_immediately() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let patch = SettingsPatch {
            trace: Some(true),
            ..Default::default()
        };
        let view = update_settings_impl(&state, patch).unwrap();
        assert!(view.trace);
        // immediate serialize
        let disk = std::fs::read_to_string(tmp.path().join("settings.json")).unwrap();
        let on_disk: serde_json::Value = serde_json::from_str(&disk).unwrap();
        assert_eq!(on_disk["trace"], true, "{disk}");
        // unrelated fields unchanged
        let before = UserSettings::default();
        assert_eq!(view.auto_set_playlists, before.auto_set_playlists);
    }

    #[test]
    fn update_settings_applies_every_field() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let last_auto_add_to_playlist = NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_opt(3, 4, 5)
            .unwrap();
        let patch = SettingsPatch {
            trace: Some(true),
            trace_level: Some(TraceLevel::Detailed),
            auto_set_playlists: Some(true),
            last_auto_add_to_playlist: Some(last_auto_add_to_playlist),
            window_width: Some(1200),
            window_height: Some(800),
            window_left: Some(10),
            window_top: Some(20),
            video_languages_filter: Some(vec!["en-US".to_string(), "de-DE".to_string()]),
            postpone_post_upload_action_process_name: Some("notepad".to_string()),
            use_custom_youtube_api_credentials: Some(true),
            client_id: Some("my-client-id".to_string()),
            client_secret: Some(Some(SENTINEL_CLIENT_SECRET.to_string())),
            network_package_size_in_bytes: Some(1_048_576),
            keep_last_upload_per_template: Some(true),
            keep_last_upload_per_template_side: Some(true),
            automation_delay_in_seconds: Some(30),
        };
        let view = update_settings_impl(&state, patch).unwrap();
        assert!(view.trace);
        assert_eq!(view.trace_level, TraceLevel::Detailed);
        assert!(view.auto_set_playlists);
        assert_eq!(view.last_auto_add_to_playlist, last_auto_add_to_playlist);
        assert_eq!(view.window_width, Some(1200));
        assert_eq!(view.window_height, Some(800));
        assert_eq!(view.window_left, Some(10));
        assert_eq!(view.window_top, Some(20));
        assert_eq!(
            view.video_languages_filter,
            vec!["en-US".to_string(), "de-DE".to_string()]
        );
        assert_eq!(
            view.postpone_post_upload_action_process_name.as_deref(),
            Some("notepad")
        );
        assert!(view.use_custom_youtube_api_credentials);
        assert_eq!(view.client_id.as_deref(), Some("my-client-id"));
        assert!(view.has_client_secret);
        assert_eq!(view.network_package_size_in_bytes, 1_048_576);
        assert!(view.keep_last_upload_per_template);
        assert!(view.keep_last_upload_per_template_side);
        assert_eq!(view.automation_delay_in_seconds, 30);
        // secret itself never returned
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains(SENTINEL_CLIENT_SECRET), "{json}");
        // stored
        let stored = state.store.settings_snapshot();
        assert_eq!(
            stored.client_secret.as_deref(),
            Some(SENTINEL_CLIENT_SECRET)
        );
    }

    // --- client_secret three-state semantics ---

    fn store_with_secret(dir: &std::path::Path, secret: Option<String>) -> AppState {
        let state = test_state(dir);
        let mut settings = UserSettings::default();
        settings.client_secret = secret;
        state.store.set_settings(settings);
        state
    }

    #[test]
    fn client_secret_absent_keeps_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let state = store_with_secret(tmp.path(), Some("existing-secret".to_string()));
        let patch = SettingsPatch::default();
        assert!(patch.client_secret.is_none());
        update_settings_impl(&state, patch).unwrap();
        assert_eq!(
            state.store.settings_snapshot().client_secret.as_deref(),
            Some("existing-secret")
        );
    }

    #[test]
    fn client_secret_explicit_null_keeps_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let state = store_with_secret(tmp.path(), Some("existing-secret".to_string()));
        // wire-level explicit null
        let patch: SettingsPatch =
            serde_json::from_value(serde_json::json!({"client_secret": null})).unwrap();
        update_settings_impl(&state, patch).unwrap();
        assert_eq!(
            state.store.settings_snapshot().client_secret.as_deref(),
            Some("existing-secret")
        );
    }

    #[test]
    fn client_secret_empty_string_clears_to_none() {
        let tmp = tempfile::tempdir().unwrap();
        let state = store_with_secret(tmp.path(), Some("existing-secret".to_string()));
        let patch: SettingsPatch =
            serde_json::from_value(serde_json::json!({"client_secret": ""})).unwrap();
        let view = update_settings_impl(&state, patch).unwrap();
        assert_eq!(state.store.settings_snapshot().client_secret, None);
        assert!(!view.has_client_secret);
    }

    #[test]
    fn client_secret_non_empty_string_sets() {
        let tmp = tempfile::tempdir().unwrap();
        let state = store_with_secret(tmp.path(), Some("existing-secret".to_string()));
        let patch: SettingsPatch =
            serde_json::from_value(serde_json::json!({"client_secret": "new-secret"})).unwrap();
        let view = update_settings_impl(&state, patch).unwrap();
        assert_eq!(
            state.store.settings_snapshot().client_secret.as_deref(),
            Some("new-secret")
        );
        assert!(view.has_client_secret);
    }

    // --- token cache clearing ---

    fn base_settings() -> UserSettings {
        UserSettings::default()
    }

    #[test]
    fn token_cache_clearing_trigger_conditions() {
        let old = base_settings();
        let mut new = base_settings();
        assert!(!token_cache_needs_clear(&old, &new));
        // custom-credentials flag
        new.use_custom_youtube_api_credentials = true;
        assert!(token_cache_needs_clear(&old, &new));
        let mut new = base_settings();
        // client_id change
        new.client_id = Some("x".to_string());
        assert!(token_cache_needs_clear(&old, &new));
        let mut old_with_id = base_settings();
        old_with_id.client_id = Some("x".to_string());
        assert!(!token_cache_needs_clear(&old_with_id, &old_with_id));
        let mut new_with_other_id = base_settings();
        new_with_other_id.client_id = Some("y".to_string());
        assert!(token_cache_needs_clear(&old_with_id, &new_with_other_id));
        // client_secret change
        let mut new = base_settings();
        new.client_secret = Some("s".to_string());
        assert!(token_cache_needs_clear(&old, &new));
        // unrelated field change
        let mut new = base_settings();
        new.trace = true;
        new.network_package_size_in_bytes = 42;
        assert!(!token_cache_needs_clear(&old, &new));
    }

    async fn request_count(server: &wiremock::MockServer) -> usize {
        server
            .received_requests()
            .await
            .expect("wiremock received requests")
            .len()
    }

    async fn token_server() -> wiremock::MockServer {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/token"))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "access_token": "ya29.test-token",
                    "expires_in": 3600,
                    "token_type": "Bearer"
                })),
            )
            .mount(&server)
            .await;
        server
    }

    async fn insert_cached_token(token_service: &TokenService, account_id: Uuid) {
        token_service
            .ensure_access_token(
                account_id,
                Some("refresh-token"),
                ("client-id", "client-secret"),
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn update_settings_clears_token_cache_when_client_id_changes() {
        let server = token_server().await;
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let token_service = Arc::new(TokenService::with_token_endpoint(format!(
            "{}/token",
            server.uri()
        )));
        state.token_service = token_service.clone();

        let mut settings = UserSettings::default();
        settings.client_id = Some("old-id".to_string());
        state.store.set_settings(settings);

        let account_id = Uuid::parse_str(ACCT).unwrap();
        insert_cached_token(&token_service, account_id).await;
        assert_eq!(request_count(&server).await, 1);

        update_settings_impl(
            &state,
            SettingsPatch {
                client_id: Some("new-id".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        // cache cleared: the next call must fetch a fresh token
        insert_cached_token(&token_service, account_id).await;
        assert_eq!(request_count(&server).await, 2);
    }

    #[tokio::test]
    async fn update_settings_does_not_clear_cache_when_credentials_unchanged() {
        let server = token_server().await;
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let token_service = Arc::new(TokenService::with_token_endpoint(format!(
            "{}/token",
            server.uri()
        )));
        state.token_service = token_service.clone();

        let mut settings = UserSettings::default();
        settings.client_id = Some("old-id".to_string());
        state.store.set_settings(settings);

        let account_id = Uuid::parse_str(ACCT).unwrap();
        insert_cached_token(&token_service, account_id).await;
        assert_eq!(request_count(&server).await, 1);

        update_settings_impl(
            &state,
            SettingsPatch {
                trace: Some(true), // unrelated change
                ..Default::default()
            },
        )
        .unwrap();

        // cache retained: served from cache, no second token request
        insert_cached_token(&token_service, account_id).await;
        assert_eq!(request_count(&server).await, 1);
    }

    // --- tracer re-init ---

    #[test]
    fn update_settings_reinits_tracer_from_new_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let dir = state.store.paths().dir.clone();
        let patch = SettingsPatch {
            trace: Some(true),
            ..Default::default()
        };
        update_settings_impl(&state, patch).unwrap();
        state.tracer.trace("hello after update_settings");
        let trace_files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("trace_") && name.ends_with(".txt")
            })
            .collect();
        assert_eq!(trace_files.len(), 1, "trace file created after re-init");
    }

    #[test]
    fn update_settings_reinits_tracer_trace_level() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let dir = state.store.paths().dir.clone();
        let patch = SettingsPatch {
            trace: Some(true),
            trace_level: Some(TraceLevel::Normal),
            ..Default::default()
        };
        update_settings_impl(&state, patch).unwrap();
        state.tracer.trace_detailed("filtered at Normal");
        let count_traces = |dir: &std::path::Path| {
            std::fs::read_dir(dir)
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok())
                        .filter(|e| e.file_name().to_string_lossy().starts_with("trace_"))
                        .count()
                })
                .unwrap_or(0)
        };
        assert_eq!(count_traces(&dir), 0);
    }

    // --- serde shapes ---

    #[test]
    fn settings_patch_absent_fields_default_and_client_secret_tri_state() {
        let patch: SettingsPatch = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(patch, SettingsPatch::default());
        let absent: SettingsPatch = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(absent.client_secret.is_none());
        let null: SettingsPatch =
            serde_json::from_value(serde_json::json!({"client_secret": null})).unwrap();
        assert_eq!(null.client_secret, Some(None)); // explicit null observed, applied as keep
        let empty: SettingsPatch =
            serde_json::from_value(serde_json::json!({"client_secret": ""})).unwrap();
        assert_eq!(empty.client_secret, Some(Some(String::new())));
        let value: SettingsPatch =
            serde_json::from_value(serde_json::json!({"client_secret": "abc"})).unwrap();
        assert_eq!(value.client_secret, Some(Some("abc".to_string())));
    }

    #[test]
    fn get_cultures_command_delegates_with_current_filter_list() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut settings = UserSettings::default();
        settings.video_languages_filter = vec!["en-US".to_string()];
        state.store.set_settings(settings);
        let results = get_cultures_impl(&state, Some("germany".to_string()));
        assert_eq!(results[0].name, "en-US");
    }

    #[test]
    fn last_auto_add_to_playlist_defaults_to_dotnet_min() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let view = get_settings_impl(&state);
        assert_eq!(view.last_auto_add_to_playlist, dotnet_min_naive());
    }

    // --- Phase 6b automation hook wiring ---
    //
    // All spawns go through a recording fake `ProcessSpawner`; no
    // test ever launches a real executable (the production
    // `CommandSpawner` is never constructed here).
    use crate::youtube::UploadEventSink as _;

    #[derive(Clone)]
    struct HookSpawnCall {
        exe: std::path::PathBuf,
        arg: std::path::PathBuf,
        cwd: std::path::PathBuf,
    }

    #[derive(Default)]
    struct HookRecorder {
        calls: std::sync::Mutex<Vec<HookSpawnCall>>,
    }

    struct HookRecordingSpawner {
        recorder: Arc<HookRecorder>,
    }

    impl crate::automation::ProcessSpawner for HookRecordingSpawner {
        fn spawn(
            &self,
            exe: &std::path::Path,
            arg: &std::path::Path,
            cwd: &std::path::Path,
        ) -> Result<(), String> {
            self.recorder.calls.lock().unwrap().push(HookSpawnCall {
                exe: exe.to_path_buf(),
                arg: arg.to_path_buf(),
                cwd: cwd.to_path_buf(),
            });
            Ok(())
        }
    }

    fn hook_executor() -> (
        Arc<crate::automation::AutomationExecutor>,
        Arc<HookRecorder>,
    ) {
        let recorder = Arc::new(HookRecorder::default());
        let spawner: Arc<dyn crate::automation::ProcessSpawner> = Arc::new(HookRecordingSpawner {
            recorder: recorder.clone(),
        });
        (
            Arc::new(crate::automation::AutomationExecutor::new(spawner)),
            recorder,
        )
    }

    fn hook_calls(recorder: &HookRecorder) -> Vec<HookSpawnCall> {
        recorder.calls.lock().unwrap().clone()
    }

    /// Polls the recording fake (fire_and_forget threads) with a deadline.
    fn wait_for_hook_calls(recorder: &HookRecorder, expected: usize) -> Vec<HookSpawnCall> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let calls = hook_calls(recorder);
            if calls.len() >= expected || std::time::Instant::now() >= deadline {
                return calls;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Bounded negative wait: proves no further hook thread spawns.
    fn assert_hook_calls_settled(recorder: &HookRecorder, expected: usize) {
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert_eq!(
            hook_calls(recorder).len(),
            expected,
            "hook spawn count settled at {expected}"
        );
    }

    fn hook_payload(call: &HookSpawnCall) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&call.arg).unwrap()).unwrap()
    }

    struct RecordingUploadSink {
        events: Arc<std::sync::Mutex<Vec<crate::youtube::UploadEvent>>>,
    }

    impl RecordingUploadSink {
        fn new() -> (
            Self,
            Arc<std::sync::Mutex<Vec<crate::youtube::UploadEvent>>>,
        ) {
            let events = Arc::new(std::sync::Mutex::new(Vec::new()));
            (
                Self {
                    events: events.clone(),
                },
                events,
            )
        }
    }

    impl crate::youtube::UploadEventSink for RecordingUploadSink {
        fn emit(&self, event: crate::youtube::UploadEvent) {
            self.events.lock().unwrap().push(event);
        }
    }

    fn hook_template(
        guid: Uuid,
        name: &str,
        enable_automation: bool,
        each_path: Option<&str>,
        template_path: Option<&str>,
        all_path: Option<&str>,
    ) -> crate::domain::template::Template {
        crate::domain::template::Template {
            guid,
            created: stamp(),
            last_modified: stamp(),
            name: name.to_string(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids: Vec::new(),
            image_file_path: None,
            template_mode: crate::domain::enums::TemplateMode::FolderBased,
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: Uuid::parse_str(ACCT).unwrap(),
            enable_automation,
            automation_settings: Some(crate::domain::automation_settings::AutomationSettings {
                execute_after_each_path: each_path.map(str::to_string),
                execute_after_template_path: template_path.map(str::to_string),
                execute_after_all_path: all_path.map(str::to_string),
                ..Default::default()
            }),
        }
    }

    fn hook_upload(
        guid: Uuid,
        file_path: &str,
        template_id: Option<Uuid>,
        status: UplStatus,
    ) -> Upload {
        Upload {
            guid,
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: file_path.to_string(),
            thumbnail_file_path: None,
            playlist_id: None,
            template_id,
            status,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "Hook Upload".to_string(),
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            resumable_session_uri: None,
            bytes_sent: 0,
            video_id: None,
            not_exists_on_youtube: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: Uuid::parse_str(ACCT).unwrap(),
        }
    }

    fn replace_hook_graph(
        store: &ContentStore,
        templates: Vec<crate::domain::template::Template>,
        uploads: Vec<Upload>,
    ) {
        let order = uploads.iter().map(|upload| upload.guid).collect();
        store.replace_graph(ContentGraph {
            accounts: Vec::new(),
            playlists: Vec::new(),
            templates,
            uploads_all: uploads,
            upload_list_order: order,
        });
    }

    fn hook_store_with(
        dir: &std::path::Path,
        templates: Vec<crate::domain::template::Template>,
        uploads: Vec<Upload>,
    ) -> Arc<ContentStore> {
        let store = ContentStore::new_arc(StoragePaths::from_dir(dir.to_path_buf()));
        replace_hook_graph(&store, templates, uploads);
        store
    }

    fn hook_sink(
        store: Arc<ContentStore>,
        tracer: Arc<Tracer>,
        executor: Arc<crate::automation::AutomationExecutor>,
        session_state: Arc<AutomationSessionState>,
    ) -> (
        AutomationHookSink,
        Arc<std::sync::Mutex<Vec<crate::youtube::UploadEvent>>>,
    ) {
        let (inner, events) = RecordingUploadSink::new();
        (
            AutomationHookSink::new(Arc::new(inner), store, tracer, executor, session_state),
            events,
        )
    }

    fn finished_event(guid: Uuid) -> crate::youtube::UploadEvent {
        crate::youtube::UploadEvent::UploadFinished { upload_guid: guid }
    }

    #[test]
    fn phase6b_each_hook_fires_once_per_finished_upload_with_single_file_payload() {
        let tmp = tempfile::tempdir().unwrap();
        let template_id = Uuid::from_u128(0x61);
        let u1 = Uuid::from_u128(0x611);
        let u2 = Uuid::from_u128(0x612);
        let each_exe = tmp.path().join("hooks").join("each.exe");
        let template = hook_template(
            template_id,
            "Tpl Hooks",
            true,
            Some(&each_exe.to_string_lossy()),
            None,
            None,
        );
        let store = hook_store_with(
            tmp.path(),
            vec![template],
            vec![
                hook_upload(
                    u1,
                    r"C:\Videos\a.mkv",
                    Some(template_id),
                    UplStatus::Finished,
                ),
                hook_upload(
                    u2,
                    r"C:\Videos\b.mkv",
                    Some(template_id),
                    UplStatus::Finished,
                ),
            ],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let (sink, inner_events) = hook_sink(
            store,
            Arc::new(Tracer::new()),
            executor,
            session_state.clone(),
        );

        sink.emit(finished_event(u1));
        sink.emit(finished_event(u2));

        let calls = wait_for_hook_calls(&recorder, 2);
        assert_eq!(calls.len(), 2, "each hook fired once per finished upload");
        for call in &calls {
            assert_eq!(call.exe, each_exe);
            assert_eq!(call.cwd, tmp.path().join("hooks"));
        }
        let mut payloads: Vec<serde_json::Value> = calls.iter().map(hook_payload).collect();
        payloads.sort_by_key(|value| value.to_string());
        assert_eq!(
            payloads[0],
            serde_json::json!({"uploadedFiles": {r"C:\Videos\a.mkv": "Finished"}})
        );
        assert_eq!(
            payloads[1],
            serde_json::json!({"uploadedFiles": {r"C:\Videos\b.mkv": "Finished"}})
        );
        // Forwarding to the inner sink is unchanged and in order.
        assert_eq!(
            *inner_events.lock().unwrap(),
            vec![finished_event(u1), finished_event(u2)]
        );
        assert_eq!(session_state.records_snapshot().len(), 2);
    }

    #[test]
    fn phase6b_payload_keys_use_absolutized_file_path_at_capture() {
        let tmp = tempfile::tempdir().unwrap();
        let template_id = Uuid::from_u128(0x6a);
        let u1 = Uuid::from_u128(0x6a1);
        let each_exe = tmp.path().join("hooks").join("each.exe");
        let template = hook_template(
            template_id,
            "Tpl Relative",
            true,
            Some(&each_exe.to_string_lossy()),
            None,
            None,
        );
        let store = hook_store_with(
            tmp.path(),
            vec![template],
            vec![hook_upload(
                u1,
                r"videos\relative.mkv",
                Some(template_id),
                UplStatus::Finished,
            )],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let (sink, _inner_events) = hook_sink(
            store,
            Arc::new(Tracer::new()),
            executor,
            session_state.clone(),
        );

        sink.emit(finished_event(u1));

        let expected_key = absolute_path_string(std::path::Path::new(r"videos\relative.mkv"));
        let records = session_state.records_snapshot();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].file_path, expected_key);
        let calls = wait_for_hook_calls(&recorder, 1);
        assert_eq!(calls.len(), 1);
        assert_eq!(
            hook_payload(&calls[0]),
            serde_json::json!({"uploadedFiles": {expected_key: "Finished"}})
        );
    }

    #[test]
    fn phase6b_template_hook_fires_only_when_last_non_ready_completes_paused_counts_done() {
        let tmp = tempfile::tempdir().unwrap();
        let t1 = Uuid::from_u128(0x62);
        let t2 = Uuid::from_u128(0x63);
        let (u1, u2, u3, u4) = (
            Uuid::from_u128(0x621),
            Uuid::from_u128(0x622),
            Uuid::from_u128(0x623),
            Uuid::from_u128(0x624),
        );
        let template_exe = tmp.path().join("hooks").join("template.exe");
        let tpl1 = hook_template(
            t1,
            "Tpl One",
            true,
            None,
            Some(&template_exe.to_string_lossy()),
            None,
        );
        let tpl2 = hook_template(t2, "Tpl Two", true, None, None, None);
        let store = hook_store_with(
            tmp.path(),
            vec![tpl1.clone(), tpl2.clone()],
            vec![
                hook_upload(
                    u1,
                    r"C:\Videos\one.mkv",
                    Some(t1),
                    UplStatus::ReadyForUpload,
                ),
                hook_upload(
                    u2,
                    r"C:\Videos\two.mkv",
                    Some(t1),
                    UplStatus::ReadyForUpload,
                ),
                // Paused siblings count as done (C# predicate parity).
                hook_upload(u3, r"C:\Videos\three.mkv", Some(t1), UplStatus::Paused),
                hook_upload(u4, r"C:\Videos\four.mkv", Some(t2), UplStatus::Finished),
            ],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let (sink, inner_events) = hook_sink(
            store.clone(),
            Arc::new(Tracer::new()),
            executor,
            session_state.clone(),
        );

        // Another template completing must not fire Tpl One's template hook
        // while Tpl One still has a ReadyForUpload upload.
        sink.emit(finished_event(u4));
        assert_hook_calls_settled(&recorder, 0);

        // First Tpl One completion: u2 still Ready, no fire.
        replace_hook_graph(
            &store,
            vec![tpl1.clone(), tpl2.clone()],
            vec![
                hook_upload(u1, r"C:\Videos\one.mkv", Some(t1), UplStatus::Finished),
                hook_upload(
                    u2,
                    r"C:\Videos\two.mkv",
                    Some(t1),
                    UplStatus::ReadyForUpload,
                ),
                hook_upload(u3, r"C:\Videos\three.mkv", Some(t1), UplStatus::Paused),
                hook_upload(u4, r"C:\Videos\four.mkv", Some(t2), UplStatus::Finished),
            ],
        );
        sink.emit(finished_event(u1));
        assert_hook_calls_settled(&recorder, 0);

        // Last non-ready completion: template hook fires once with the
        // session records of this template only (u4 of Tpl Two excluded).
        replace_hook_graph(
            &store,
            vec![tpl1, tpl2],
            vec![
                hook_upload(u1, r"C:\Videos\one.mkv", Some(t1), UplStatus::Finished),
                hook_upload(u2, r"C:\Videos\two.mkv", Some(t1), UplStatus::Finished),
                hook_upload(u3, r"C:\Videos\three.mkv", Some(t1), UplStatus::Paused),
                hook_upload(u4, r"C:\Videos\four.mkv", Some(t2), UplStatus::Finished),
            ],
        );
        sink.emit(finished_event(u2));

        let calls = wait_for_hook_calls(&recorder, 1);
        assert_eq!(calls.len(), 1, "template hook fired exactly once");
        assert_eq!(calls[0].exe, template_exe);
        assert_eq!(
            hook_payload(&calls[0]),
            serde_json::json!({
                "templateName": "Tpl One",
                "uploadedFiles": {
                    r"C:\Videos\one.mkv": "Finished",
                    r"C:\Videos\two.mkv": "Finished",
                },
            })
        );
        assert_eq!(inner_events.lock().unwrap().len(), 3);
    }

    #[test]
    fn phase6b_disabled_automation_fires_nothing_and_finals_stay_silent() {
        let tmp = tempfile::tempdir().unwrap();
        let template_id = Uuid::from_u128(0x64);
        let u1 = Uuid::from_u128(0x641);
        let exe = |name: &str| {
            tmp.path()
                .join("hooks")
                .join(name)
                .to_string_lossy()
                .into_owned()
        };
        let template = hook_template(
            template_id,
            "Tpl Disabled",
            false,
            Some(&exe("each.exe")),
            Some(&exe("template.exe")),
            Some(&exe("all.exe")),
        );
        let store = hook_store_with(
            tmp.path(),
            vec![template],
            vec![hook_upload(
                u1,
                r"C:\Videos\a.mkv",
                Some(template_id),
                UplStatus::Finished,
            )],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let tracer = Arc::new(Tracer::new());
        let (sink, _inner_events) = hook_sink(
            store.clone(),
            tracer.clone(),
            executor.clone(),
            session_state.clone(),
        );

        sink.emit(finished_event(u1));
        assert_hook_calls_settled(&recorder, 0);
        // The record is still captured (finals gate on the captured flag).
        let records = session_state.records_snapshot();
        assert_eq!(records.len(), 1);
        assert!(!records[0].enable_automation);

        fire_final_automation_hooks(
            &store,
            &tracer,
            &executor,
            &session_state,
            &SessionEndContext {
                result: crate::youtube::UploaderResult::DataSent,
                upload_stopped: false,
            },
        );
        assert_hook_calls_settled(&recorder, 0);
    }

    #[test]
    fn phase6b_session_started_clears_finished_records_no_cross_session_leakage() {
        let tmp = tempfile::tempdir().unwrap();
        let template_id = Uuid::from_u128(0x65);
        let (u1, u2) = (Uuid::from_u128(0x651), Uuid::from_u128(0x652));
        let each_exe = tmp.path().join("hooks").join("each.exe");
        let template = hook_template(
            template_id,
            "Tpl Hooks",
            true,
            Some(&each_exe.to_string_lossy()),
            None,
            None,
        );
        let store = hook_store_with(
            tmp.path(),
            vec![template],
            vec![
                hook_upload(
                    u1,
                    r"C:\Videos\a.mkv",
                    Some(template_id),
                    UplStatus::Finished,
                ),
                hook_upload(
                    u2,
                    r"C:\Videos\b.mkv",
                    Some(template_id),
                    UplStatus::Finished,
                ),
            ],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let (sink, _inner_events) = hook_sink(
            store,
            Arc::new(Tracer::new()),
            executor,
            session_state.clone(),
        );

        sink.emit(finished_event(u1));
        assert_eq!(
            session_state
                .records_snapshot()
                .iter()
                .map(|record| record.guid)
                .collect::<Vec<_>>(),
            vec![u1]
        );
        assert_eq!(wait_for_hook_calls(&recorder, 1).len(), 1);

        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let session_sink = TauriSessionEventSink {
            app: app.handle().clone(),
            automation_state: session_state.clone(),
        };
        session_sink.session_started();
        assert!(session_state.records_snapshot().is_empty());

        sink.emit(finished_event(u2));
        assert_eq!(
            session_state
                .records_snapshot()
                .iter()
                .map(|record| record.guid)
                .collect::<Vec<_>>(),
            vec![u2],
            "second session holds only its own record"
        );
    }

    /// Two templates, one finished upload each, both configured with the
    /// same `all` exe; records seeded through the decorator.
    fn seed_two_template_finished(
        dir: &std::path::Path,
        all_exe: &str,
    ) -> (
        Arc<ContentStore>,
        Arc<Tracer>,
        Arc<crate::automation::AutomationExecutor>,
        Arc<HookRecorder>,
        Arc<AutomationSessionState>,
    ) {
        seed_two_template_finished_with_exes(dir, all_exe, all_exe)
    }

    fn seed_two_template_finished_with_exes(
        dir: &std::path::Path,
        all_exe_a: &str,
        all_exe_b: &str,
    ) -> (
        Arc<ContentStore>,
        Arc<Tracer>,
        Arc<crate::automation::AutomationExecutor>,
        Arc<HookRecorder>,
        Arc<AutomationSessionState>,
    ) {
        let t1 = Uuid::from_u128(0x66);
        let t2 = Uuid::from_u128(0x67);
        let (u1, u2) = (Uuid::from_u128(0x661), Uuid::from_u128(0x671));
        let store = hook_store_with(
            dir,
            vec![
                hook_template(t1, "Tpl A", true, None, None, Some(all_exe_a)),
                hook_template(t2, "Tpl B", true, None, None, Some(all_exe_b)),
            ],
            vec![
                hook_upload(u1, r"C:\Videos\a.mkv", Some(t1), UplStatus::Finished),
                hook_upload(u2, r"C:\Videos\b.mkv", Some(t2), UplStatus::Finished),
            ],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let tracer = Arc::new(Tracer::new());
        let (sink, _inner_events) = hook_sink(
            store.clone(),
            tracer.clone(),
            executor.clone(),
            session_state.clone(),
        );
        sink.emit(finished_event(u1));
        sink.emit(finished_event(u2));
        assert_eq!(session_state.records_snapshot().len(), 2);
        assert!(hook_calls(&recorder).is_empty(), "no each/template paths");
        (store, tracer, executor, recorder, session_state)
    }

    #[test]
    fn phase6b_final_all_hook_dedupes_same_exe_across_templates() {
        let tmp = tempfile::tempdir().unwrap();
        let all_exe = tmp.path().join("hooks").join("all.exe");
        let (store, tracer, executor, recorder, session_state) =
            seed_two_template_finished(tmp.path(), &all_exe.to_string_lossy());

        fire_final_automation_hooks(
            &store,
            &tracer,
            &executor,
            &session_state,
            &SessionEndContext {
                result: crate::youtube::UploaderResult::DataSent,
                upload_stopped: false,
            },
        );

        let calls = wait_for_hook_calls(&recorder, 1);
        assert_eq!(calls.len(), 1, "shared all exe fired exactly once");
        assert_eq!(calls[0].exe, all_exe);
        assert_eq!(
            hook_payload(&calls[0]),
            serde_json::json!({
                "uploadedFiles": {
                    r"C:\Videos\a.mkv": "Finished",
                    r"C:\Videos\b.mkv": "Finished",
                },
            })
        );
        assert_hook_calls_settled(&recorder, 1);
    }

    #[test]
    fn phase6b_final_all_hook_dedupes_relative_and_absolute_spellings() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = std::env::current_dir().unwrap();
        let absolute_exe = cwd.join("phase6b-relative-hooks").join("all.exe");
        let absolute_str = absolute_exe.to_string_lossy().into_owned();
        let relative_str = r"phase6b-relative-hooks\all.exe";
        assert_eq!(
            absolute_path_string(std::path::Path::new(relative_str)),
            absolute_str,
            "relative spelling absolutizes to the absolute spelling"
        );
        let (store, tracer, executor, recorder, session_state) =
            seed_two_template_finished_with_exes(tmp.path(), relative_str, &absolute_str);

        fire_final_automation_hooks(
            &store,
            &tracer,
            &executor,
            &session_state,
            &SessionEndContext {
                result: crate::youtube::UploaderResult::DataSent,
                upload_stopped: false,
            },
        );

        let calls = wait_for_hook_calls(&recorder, 1);
        assert_eq!(calls.len(), 1, "relative+absolute spellings fired exactly once");
        assert_eq!(calls[0].exe, absolute_exe);
        assert_eq!(
            hook_payload(&calls[0]),
            serde_json::json!({
                "uploadedFiles": {
                    r"C:\Videos\a.mkv": "Finished",
                    r"C:\Videos\b.mkv": "Finished",
                },
            })
        );
        assert_hook_calls_settled(&recorder, 1);
    }

    #[test]
    fn phase6b_final_hooks_suppressed_by_nothing_done_gate() {
        let tmp = tempfile::tempdir().unwrap();
        let all_exe = tmp.path().join("hooks").join("all.exe");
        let (store, tracer, executor, recorder, session_state) =
            seed_two_template_finished(tmp.path(), &all_exe.to_string_lossy());

        fire_final_automation_hooks(
            &store,
            &tracer,
            &executor,
            &session_state,
            &SessionEndContext {
                result: crate::youtube::UploaderResult::NothingDone,
                upload_stopped: false,
            },
        );

        assert_hook_calls_settled(&recorder, 0);
    }

    #[test]
    fn phase6b_final_hooks_suppressed_when_upload_stopped() {
        let tmp = tempfile::tempdir().unwrap();
        let all_exe = tmp.path().join("hooks").join("all.exe");
        let (store, tracer, executor, recorder, session_state) =
            seed_two_template_finished(tmp.path(), &all_exe.to_string_lossy());

        fire_final_automation_hooks(
            &store,
            &tracer,
            &executor,
            &session_state,
            &SessionEndContext {
                result: crate::youtube::UploaderResult::DataSent,
                upload_stopped: true,
            },
        );

        assert_hook_calls_settled(&recorder, 0);
    }

    #[test]
    fn phase6b_abort_template_hook_fires_only_for_template_with_ready_remaining() {
        let tmp = tempfile::tempdir().unwrap();
        let (t1, t2) = (Uuid::from_u128(0x68), Uuid::from_u128(0x69));
        let (u1, u2, u3, u4) = (
            Uuid::from_u128(0x681),
            Uuid::from_u128(0x682),
            Uuid::from_u128(0x691),
            Uuid::from_u128(0x692),
        );
        let tpl1_exe = tmp.path().join("hooks").join("t1-template.exe");
        let tpl2_exe = tmp.path().join("hooks").join("t2-template.exe");
        let tpl1 = hook_template(
            t1,
            "Tpl Abort",
            true,
            None,
            Some(&tpl1_exe.to_string_lossy()),
            None,
        );
        let tpl2 = hook_template(
            t2,
            "Tpl Done",
            true,
            None,
            Some(&tpl2_exe.to_string_lossy()),
            None,
        );
        let store = hook_store_with(
            tmp.path(),
            vec![tpl1.clone(), tpl2.clone()],
            vec![
                hook_upload(u1, r"C:\Videos\a.mkv", Some(t1), UplStatus::Finished),
                hook_upload(u2, r"C:\Videos\b.mkv", Some(t1), UplStatus::ReadyForUpload),
                hook_upload(u3, r"C:\Videos\c.mkv", Some(t2), UplStatus::Finished),
                hook_upload(u4, r"C:\Videos\d.mkv", Some(t2), UplStatus::ReadyForUpload),
            ],
        );
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let tracer = Arc::new(Tracer::new());
        let (sink, _inner_events) = hook_sink(
            store.clone(),
            tracer.clone(),
            executor.clone(),
            session_state.clone(),
        );
        sink.emit(finished_event(u1));
        sink.emit(finished_event(u3));
        assert!(
            hook_calls(&recorder).is_empty(),
            "both templates still have Ready uploads: no template hook yet"
        );

        // Tpl Done's remaining upload leaves ReadyForUpload without an
        // intercept (only records count for the payload; the fresh
        // snapshot decides the abort condition).
        replace_hook_graph(
            &store,
            vec![tpl1, tpl2],
            vec![
                hook_upload(u1, r"C:\Videos\a.mkv", Some(t1), UplStatus::Finished),
                hook_upload(u2, r"C:\Videos\b.mkv", Some(t1), UplStatus::ReadyForUpload),
                hook_upload(u3, r"C:\Videos\c.mkv", Some(t2), UplStatus::Finished),
                hook_upload(u4, r"C:\Videos\d.mkv", Some(t2), UplStatus::Finished),
            ],
        );

        fire_final_automation_hooks(
            &store,
            &tracer,
            &executor,
            &session_state,
            &SessionEndContext {
                result: crate::youtube::UploaderResult::DataSent,
                upload_stopped: false,
            },
        );

        let calls = wait_for_hook_calls(&recorder, 1);
        assert_eq!(calls.len(), 1, "only the aborted template fired");
        assert_eq!(calls[0].exe, tpl1_exe);
        assert_eq!(
            hook_payload(&calls[0]),
            serde_json::json!({
                "templateName": "Tpl Abort",
                "uploadedFiles": {r"C:\Videos\a.mkv": "Finished"},
            })
        );
        assert_hook_calls_settled(&recorder, 1);
    }

    #[test]
    fn phase6b_snapshot_miss_records_nothing_traces_and_still_forwards() {
        let tmp = tempfile::tempdir().unwrap();
        let absent = Uuid::from_u128(0x9999);
        let store = hook_store_with(tmp.path(), Vec::new(), Vec::new());
        let (executor, recorder) = hook_executor();
        let session_state = Arc::new(AutomationSessionState::new());
        let tracer = Arc::new(Tracer::new());
        let mut settings = UserSettings::default();
        settings.trace = true;
        tracer.init(&settings, tmp.path());
        let (sink, inner_events) = hook_sink(store, tracer, executor, session_state.clone());

        sink.emit(finished_event(absent));

        assert!(session_state.records_snapshot().is_empty());
        assert_eq!(*inner_events.lock().unwrap(), vec![finished_event(absent)]);
        assert_hook_calls_settled(&recorder, 0);

        let mut trace_text = String::new();
        for entry in std::fs::read_dir(tmp.path()).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("trace_") && name.ends_with(".txt") {
                trace_text.push_str(&std::fs::read_to_string(entry.path()).unwrap());
            }
        }
        assert!(
            trace_text.contains("AutomationHookSink") && trace_text.contains(&absent.to_string()),
            "snapshot-miss is traced: {trace_text:?}"
        );
    }

    struct RecordingSessionSink {
        log: Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl SessionEventSink for RecordingSessionSink {
        fn session_started(&self) {
            self.log.lock().unwrap().push("started".to_string());
        }

        fn session_finished(&self, payload: UploaderResultDto) {
            self.log.lock().unwrap().push(format!(
                "finished:data_sent={}:stopped={}",
                payload.data_sent, payload.upload_stopped
            ));
        }
    }

    #[tokio::test]
    async fn phase6b_session_end_hook_runs_after_finished_while_claim_held() {
        let claim = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let guard = SessionClaimGuard::try_acquire(claim.clone()).unwrap();
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = RecordingSessionSink { log: log.clone() };

        let claim_in_hook = claim.clone();
        let log_in_hook = log.clone();
        let hook = move |context: &SessionEndContext| {
            log_in_hook.lock().unwrap().push(format!(
                "hook:data_sent={}:claim_held={}",
                context.result == crate::youtube::UploaderResult::DataSent,
                claim_in_hook.load(std::sync::atomic::Ordering::SeqCst)
            ));
        };

        let payload = run_upload_session_with(
            &sink,
            guard,
            || async { Ok(crate::youtube::UploaderResult::DataSent) },
            || false,
            Some(&hook as &(dyn Fn(&SessionEndContext) + Sync)),
        )
        .await;

        assert!(payload.data_sent);
        assert_eq!(
            *log.lock().unwrap(),
            vec![
                "started".to_string(),
                "finished:data_sent=true:stopped=false".to_string(),
                "hook:data_sent=true:claim_held=true".to_string(),
            ]
        );
        assert!(
            !claim.load(std::sync::atomic::Ordering::SeqCst),
            "claim released only after the session-end hook returned"
        );
    }

    #[tokio::test]
    async fn phase6b_session_end_context_already_running_maps_to_nothing_done_payload_unchanged() {
        let claim = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let guard = SessionClaimGuard::try_acquire(claim.clone()).unwrap();
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = RecordingSessionSink { log: log.clone() };

        let log_in_hook = log.clone();
        let hook = move |context: &SessionEndContext| {
            log_in_hook.lock().unwrap().push(format!(
                "hook:nothing_done={}",
                context.result == crate::youtube::UploaderResult::NothingDone
            ));
        };

        let payload = run_upload_session_with(
            &sink,
            guard,
            || async { Err(crate::youtube::UploadRunnerError::AlreadyRunning) },
            || false,
            Some(&hook as &(dyn Fn(&SessionEndContext) + Sync)),
        )
        .await;

        assert_eq!(payload.result, UploaderResultKind::NoDataSent);
        assert!(!payload.data_sent);
        assert_eq!(
            *log.lock().unwrap(),
            vec![
                "started".to_string(),
                "finished:data_sent=false:stopped=false".to_string(),
                "hook:nothing_done=true".to_string(),
            ]
        );
    }

    #[tokio::test]
    async fn phase6b_session_end_hook_none_is_mechanical_noop() {
        let claim = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let guard = SessionClaimGuard::try_acquire(claim.clone()).unwrap();
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = RecordingSessionSink { log: log.clone() };

        let payload = run_upload_session_with(
            &sink,
            guard,
            || async { Ok(crate::youtube::UploaderResult::NoDataSent) },
            || true,
            None,
        )
        .await;

        assert!(!payload.data_sent);
        assert!(payload.upload_stopped);
        assert_eq!(
            *log.lock().unwrap(),
            vec![
                "started".to_string(),
                "finished:data_sent=false:stopped=true".to_string(),
            ]
        );
        assert!(!claim.load(std::sync::atomic::Ordering::SeqCst));
    }

    // --- Phase 6d Task 2: folder-watch consumer ---

    #[derive(Clone, Default)]
    struct RecordingWatchBackend {
        calls: Arc<std::sync::Mutex<Vec<String>>>,
        fail: Arc<std::sync::Mutex<bool>>,
    }

    impl RecordingWatchBackend {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
        fn set_fail(&self, fail: bool) {
            *self.fail.lock().unwrap() = fail;
        }
    }

    impl crate::watcher::WatchBackend for RecordingWatchBackend {
        fn watch(
            &mut self,
            path: &std::path::Path,
            recursive: bool,
        ) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("watch:{path:?}:{recursive}"));
            if *self.fail.lock().unwrap() {
                Err("watch failed".to_string())
            } else {
                Ok(())
            }
        }

        fn unwatch(&mut self, path: &std::path::Path) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("unwatch:{path:?}"));
            if *self.fail.lock().unwrap() {
                Err("unwatch failed".to_string())
            } else {
                Ok(())
            }
        }
    }

    fn watch_template(
        dir: &std::path::Path,
        start_uploading_after_add: bool,
    ) -> crate::domain::template::Template {
        crate::domain::template::Template {
            guid: Uuid::from_u128(0x6111),
            created: stamp(),
            last_modified: stamp(),
            name: "Watch".to_string(),
            title: Some("T #0#".to_string()),
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids: Vec::new(),
            image_file_path: None,
            template_mode: crate::domain::enums::TemplateMode::FolderBased,
            root_folder_path: None,
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: Uuid::parse_str(ACCT).unwrap(),
            enable_automation: true,
            automation_settings: Some(crate::domain::automation_settings::AutomationSettings {
                add_new_files_automatically: true,
                start_uploading_after_add,
                deviating_folder_path: Some(dir.to_string_lossy().into_owned()),
                ..crate::domain::automation_settings::AutomationSettings::default()
            }),
        }
    }

    fn seed_watch_state(
        dir: &std::path::Path,
        with_account: bool,
        start_uploading_after_add: bool,
    ) -> (Arc<AppState>, RecordingWatchBackend) {
        let mut state = test_state(dir);
        let template = watch_template(dir, start_uploading_after_add);
        let backend = RecordingWatchBackend::default();
        let manager =
            crate::watcher::WatcherManager::new_with_backend(Box::new(backend.clone()));
        manager.resync(&[template.clone()]).unwrap();
        let mut graph = ContentGraph::default();
        graph.templates = vec![template];
        if with_account {
            graph.accounts = vec![YoutubeAccount {
                guid: Uuid::parse_str(ACCT).unwrap(),
                name: "Main".to_string(),
                refresh_token: None,
                refresh_token_custom_api_credentials: None,
            }];
        }
        state.store.replace_graph(graph);
        state.watcher = Some(Arc::new(manager));
        (Arc::new(state), backend)
    }

    struct TestWatchAccess {
        state: Arc<AppState>,
        added_views: Arc<std::sync::Mutex<Vec<UploadAddedView>>>,
        begin_calls: Arc<std::sync::Mutex<usize>>,
        begin_error: Option<String>,
    }

    impl TestWatchAccess {
        fn new(state: Arc<AppState>, begin_error: Option<String>) -> Self {
            Self {
                state,
                added_views: Arc::new(std::sync::Mutex::new(Vec::new())),
                begin_calls: Arc::new(std::sync::Mutex::new(0)),
                begin_error,
            }
        }
    }

    impl WatchConsumerAccess for TestWatchAccess {
        fn matching_subscribers(&self, path: &std::path::Path) -> Vec<Uuid> {
            match self.state.watcher.as_ref() {
                Some(manager) => manager.matching_subscribers(path),
                None => Vec::new(),
            }
        }

        fn first_account(&self) -> Option<Uuid> {
            self.state
                .store
                .graph_snapshot()
                .accounts
                .first()
                .map(|account| account.guid)
        }

        fn add_watched_file(
            &self,
            path: &std::path::Path,
            fallback_account_id: Uuid,
        ) -> Result<AddFilesOutput, String> {
            add_files_impl(
                &self.state,
                vec![absolute_path_string(path)],
                fallback_account_id,
                Some(true),
            )
        }

        fn emit_upload_added(&self, view: &UploadAddedView) {
            self.added_views.lock().unwrap().push(view.clone());
        }

        fn begin_session(&self) -> Result<StartUploadsAck, String> {
            *self.begin_calls.lock().unwrap() += 1;
            match &self.begin_error {
                Some(error) => Err(error.clone()),
                None => Ok(StartUploadsAck { accepted: true }),
            }
        }

        fn resync_watcher(&self) {
            resync_watcher_from_graph(&self.state);
        }

        fn trace_watch(&self, message: &str) {
            self.state.tracer.trace(message);
        }
    }

    async fn run_one_watch_intake(
        access: &TestWatchAccess,
        path: &std::path::Path,
        opener: &(dyn Fn(&std::path::Path) -> WriteReady + Send + Sync),
        interval: std::time::Duration,
    ) -> WatchIntakeOutcome {
        let (_intake_tx, mut intake_rx) =
            tokio::sync::mpsc::unbounded_channel::<std::path::PathBuf>();
        let (_resync_tx, mut resync_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        process_watched_intake(
            access,
            path,
            opener,
            interval,
            &tokio_util::sync::CancellationToken::new(),
            &mut intake_rx,
            &mut resync_rx,
            &mut std::collections::VecDeque::new(),
            &mut std::collections::HashSet::new(),
        )
        .await
    }

    #[tokio::test]
    async fn phase6d_watch_retry_locked_then_ready_intakes() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, false);
        let access = TestWatchAccess::new(state.clone(), None);
        let calls = Arc::new(std::sync::Mutex::new(0usize));
        let opener = {
            let calls = calls.clone();
            move |_path: &std::path::Path| {
                let mut n = calls.lock().unwrap();
                *n += 1;
                if *n < 3 {
                    WriteReady::Locked
                } else {
                    WriteReady::Ready
                }
            }
        };
        let outcome = run_one_watch_intake(
            &access,
            &file,
            &opener,
            std::time::Duration::from_millis(1),
        )
        .await;
        assert_eq!(outcome, WatchIntakeOutcome::Consumed);
        assert_eq!(*calls.lock().unwrap(), 3);
        let graph = state.store.graph_snapshot();
        assert_eq!(graph.upload_list_order.len(), 1);
        let views = access.added_views.lock().unwrap();
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].guids, graph.upload_list_order);
        // No auto-upload requested: no session start.
        assert_eq!(*access.begin_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn phase6d_watch_retry_exhausted_skips() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, false);
        let access = TestWatchAccess::new(state.clone(), None);
        let calls = Arc::new(std::sync::Mutex::new(0usize));
        let opener = {
            let calls = calls.clone();
            move |_path: &std::path::Path| {
                *calls.lock().unwrap() += 1;
                WriteReady::Locked
            }
        };
        let outcome = run_one_watch_intake(
            &access,
            &file,
            &opener,
            std::time::Duration::from_millis(1),
        )
        .await;
        assert_eq!(outcome, WatchIntakeOutcome::Consumed);
        assert_eq!(
            *calls.lock().unwrap(),
            WATCH_WRITE_READY_ATTEMPTS,
            "locked file is probed exactly the attempt budget times"
        );
        assert!(state.store.graph_snapshot().upload_list_order.is_empty());
        assert!(access.added_views.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn phase6d_watch_vanished_skips() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, false);
        let access = TestWatchAccess::new(state.clone(), None);
        let calls = Arc::new(std::sync::Mutex::new(0usize));
        let opener = {
            let calls = calls.clone();
            move |_path: &std::path::Path| {
                *calls.lock().unwrap() += 1;
                WriteReady::Vanished
            }
        };
        let outcome = run_one_watch_intake(
            &access,
            &file,
            &opener,
            std::time::Duration::from_millis(1),
        )
        .await;
        assert_eq!(outcome, WatchIntakeOutcome::Consumed);
        assert_eq!(*calls.lock().unwrap(), 1, "vanished skips retrying");
        assert!(state.store.graph_snapshot().upload_list_order.is_empty());
        assert!(access.added_views.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn phase6d_watch_consumer_dedupes_repeated_path_events() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, false);
        let access = Arc::new(TestWatchAccess::new(state.clone(), None));
        let (intake_tx, intake_rx) =
            tokio::sync::mpsc::unbounded_channel::<std::path::PathBuf>();
        let (_resync_tx, resync_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let cancel = tokio_util::sync::CancellationToken::new();
        let calls = Arc::new(std::sync::Mutex::new(0usize));
        let opener: Arc<dyn Fn(&std::path::Path) -> WriteReady + Send + Sync> = {
            let calls = calls.clone();
            Arc::new(move |_path: &std::path::Path| {
                let mut n = calls.lock().unwrap();
                *n += 1;
                if *n == 1 {
                    WriteReady::Locked
                } else {
                    WriteReady::Ready
                }
            })
        };
        let loop_access = access.clone();
        let loop_cancel = cancel.clone();
        let handle = tokio::spawn(async move {
            run_watch_consumer_loop(
                &*loop_access,
                intake_rx,
                resync_rx,
                loop_cancel,
                &*opener,
                std::time::Duration::from_millis(50),
            )
            .await;
        });
        // Same path three times: the duplicates land while the
        // first intake is in its retry wait and must be deduped.
        intake_tx.send(file.clone()).unwrap();
        intake_tx.send(file.clone()).unwrap();
        intake_tx.send(file.clone()).unwrap();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if access.added_views.lock().unwrap().len() == 1 {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for the deduped intake"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("consumer loop exits on cancel")
            .unwrap();
        assert_eq!(*calls.lock().unwrap(), 2, "one locked probe + one ready probe");
        assert_eq!(access.added_views.lock().unwrap().len(), 1);
        assert_eq!(state.store.graph_snapshot().upload_list_order.len(), 1);
    }

    #[tokio::test]
    async fn phase6d_watch_consumer_dedupes_ready_first_duplicates() {
        // Regression (fix round 1): duplicates for an instantly-ready
        // file must collapse even though processing never enters the
        // retry-wait drain. Two duplicate sources: (1) events already
        // queued in the channel before the first intake runs
        // (co-emitted Create + Rename-To), and (2) a duplicate the
        // opener enqueues DURING intake, before `add_files` runs.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, false);
        let access = Arc::new(TestWatchAccess::new(state.clone(), None));
        let (intake_tx, intake_rx) =
            tokio::sync::mpsc::unbounded_channel::<std::path::PathBuf>();
        let (_resync_tx, resync_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let cancel = tokio_util::sync::CancellationToken::new();
        let calls = Arc::new(std::sync::Mutex::new(0usize));
        let opener: Arc<dyn Fn(&std::path::Path) -> WriteReady + Send + Sync> = {
            let calls = calls.clone();
            let dup_tx = intake_tx.clone();
            Arc::new(move |path: &std::path::Path| {
                let mut n = calls.lock().unwrap();
                *n += 1;
                if *n == 1 {
                    // Duplicate arriving during intake.
                    let _ = dup_tx.send(path.to_path_buf());
                }
                WriteReady::Ready
            })
        };
        let loop_access = access.clone();
        let loop_cancel = cancel.clone();
        let handle = tokio::spawn(async move {
            run_watch_consumer_loop(
                &*loop_access,
                intake_rx,
                resync_rx,
                loop_cancel,
                &*opener,
                std::time::Duration::from_millis(50),
            )
            .await;
        });
        // Duplicates queued before the consumer's first poll: these
        // sends run before the test task first awaits, so on this
        // runtime the loop cannot have processed anything yet.
        intake_tx.send(file.clone()).unwrap();
        intake_tx.send(file.clone()).unwrap();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if !access.added_views.lock().unwrap().is_empty() {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for the ready-first intake"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        // Settle window: a loop that re-intakes queued duplicates
        // does so immediately (ready opener, no waits), so this
        // gives any erroneous extra intake its chance to appear.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        cancel.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("consumer loop exits on cancel")
            .unwrap();
        assert_eq!(
            *calls.lock().unwrap(),
            1,
            "exactly one intake probe for co-emitted duplicates"
        );
        assert_eq!(access.added_views.lock().unwrap().len(), 1);
        assert_eq!(state.store.graph_snapshot().upload_list_order.len(), 1);
    }

    #[tokio::test]
    async fn phase6d_watch_no_account_skips() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), false, false);
        let access = TestWatchAccess::new(state.clone(), None);
        let calls = Arc::new(std::sync::Mutex::new(0usize));
        let opener = {
            let calls = calls.clone();
            move |_path: &std::path::Path| {
                *calls.lock().unwrap() += 1;
                WriteReady::Ready
            }
        };
        let outcome = run_one_watch_intake(
            &access,
            &file,
            &opener,
            std::time::Duration::from_millis(1),
        )
        .await;
        assert_eq!(outcome, WatchIntakeOutcome::Consumed);
        assert_eq!(*calls.lock().unwrap(), 1);
        assert!(state.store.graph_snapshot().upload_list_order.is_empty());
        assert!(access.added_views.lock().unwrap().is_empty());
        assert_eq!(*access.begin_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn phase6d_watch_auto_start_invoked_once() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, true);
        let access = TestWatchAccess::new(state.clone(), None);
        let opener = |_path: &std::path::Path| WriteReady::Ready;
        let outcome = run_one_watch_intake(
            &access,
            &file,
            &opener,
            std::time::Duration::from_millis(1),
        )
        .await;
        assert_eq!(outcome, WatchIntakeOutcome::Consumed);
        assert_eq!(*access.begin_calls.lock().unwrap(), 1);
        assert_eq!(state.store.graph_snapshot().upload_list_order.len(), 1);
        assert_eq!(access.added_views.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn phase6d_watch_auto_start_already_running_traced_and_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("clip.mkv");
        std::fs::write(&file, b"data").unwrap();
        let (state, _backend) = seed_watch_state(tmp.path(), true, true);
        let access = TestWatchAccess::new(state.clone(), Some(already_running_error()));
        let opener = |_path: &std::path::Path| WriteReady::Ready;
        let outcome = run_one_watch_intake(
            &access,
            &file,
            &opener,
            std::time::Duration::from_millis(1),
        )
        .await;
        // Already-running is traced and dropped: intake still
        // consumed, no error escapes, no retry.
        assert_eq!(outcome, WatchIntakeOutcome::Consumed);
        assert_eq!(*access.begin_calls.lock().unwrap(), 1);
        assert_eq!(state.store.graph_snapshot().upload_list_order.len(), 1);
        assert_eq!(access.added_views.lock().unwrap().len(), 1);
    }

    #[test]
    fn phase6d_template_mutations_resync_watcher_failure_trace_only() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let template = watch_template(tmp.path(), false);
        let backend = RecordingWatchBackend::default();
        let manager =
            crate::watcher::WatcherManager::new_with_backend(Box::new(backend.clone()));
        let mut graph = ContentGraph::default();
        graph.accounts = vec![YoutubeAccount {
            guid: Uuid::parse_str(ACCT).unwrap(),
            name: "Main".to_string(),
            refresh_token: None,
            refresh_token_custom_api_credentials: None,
        }];
        graph.templates = vec![template.clone()];
        state.store.replace_graph(graph);
        state.watcher = Some(Arc::new(manager));

        // Update succeeds and the post-mutation hook resyncs the
        // watcher: the deviating folder (non-recursive) is watched.
        let patch = TemplatePatch {
            name: Some("Renamed".to_string()),
            ..TemplatePatch::default()
        };
        update_template_impl(&state, template.guid, patch).unwrap();
        let folder = std::path::absolute(tmp.path()).unwrap();
        assert!(
            backend
                .calls()
                .contains(&format!("watch:{folder:?}:false")),
            "calls: {:?}",
            backend.calls()
        );

        // A failing backend must not fail the template command:
        // delete still succeeds (resync error is trace-only) and
        // the unwatch is attempted.
        backend.set_fail(true);
        delete_template_impl(&state, template.guid).unwrap();
        assert!(
            backend.calls().contains(&format!("unwatch:{folder:?}")),
            "calls: {:?}",
            backend.calls()
        );
    }

    #[test]
    fn phase6d_delete_account_resyncs_watcher_unwatch() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = test_state(tmp.path());
        let victim = Uuid::parse_str("aaaaaaaa-1111-4111-8111-111111111111").unwrap();
        let survivor = Uuid::parse_str("bbbbbbbb-2222-4222-8222-222222222222").unwrap();
        let mut template = watch_template(tmp.path(), false);
        template.youtube_account_id = victim;
        let backend = RecordingWatchBackend::default();
        let manager =
            crate::watcher::WatcherManager::new_with_backend(Box::new(backend.clone()));
        manager.resync(&[template.clone()]).unwrap();
        assert_eq!(
            manager.matching_subscribers(&tmp.path().join("clip.mkv")),
            vec![template.guid]
        );
        let mut graph = ContentGraph::default();
        graph.accounts = vec![
            YoutubeAccount {
                guid: victim,
                name: "Victim".to_string(),
                refresh_token: None,
                refresh_token_custom_api_credentials: None,
            },
            YoutubeAccount {
                guid: survivor,
                name: "Survivor".to_string(),
                refresh_token: None,
                refresh_token_custom_api_credentials: None,
            },
        ];
        graph.templates = vec![template.clone()];
        state.store.replace_graph(graph);
        state.watcher = Some(Arc::new(manager));

        let result = delete_account_impl(&state, victim).unwrap();
        assert_eq!(result.removed_templates, 1);

        let folder = std::path::absolute(tmp.path()).unwrap();
        assert!(
            backend.calls().contains(&format!("unwatch:{folder:?}")),
            "calls: {:?}",
            backend.calls()
        );
        let manager = state.watcher.as_ref().unwrap();
        assert!(
            manager
                .matching_subscribers(&tmp.path().join("clip.mkv"))
                .is_empty(),
            "deleted account's template must no longer match"
        );
    }
}

#[cfg(test)]
mod task3_tests {
    use super::*;
    use crate::LoadOutcomeSummary;
    use crate::domain::account::YoutubeAccount;
    use crate::domain::enums::{DayPosition, ScheduleFrequency, Weekday};
    use crate::domain::enums::{TemplateMode, UplStatus, Visibility};
    use crate::domain::schedule::Schedule;
    use crate::domain::schedule_time::{MonthRelativeCombination, ScheduleTime};
    use crate::domain::template::Template;
    use crate::domain::upload::Upload;
    use crate::persistence::load::ReserializeFlags;
    use crate::persistence::paths::StoragePaths;
    use crate::persistence::save::{ContentGraph, ContentStore};
    use crate::tracer::Tracer;
    use crate::youtube::token_cache::TokenService;
    use chrono::{NaiveDate, NaiveDateTime};
    use std::path::Path;
    use std::sync::Arc;
    use uuid::Uuid;

    const ACCOUNT_ID: Uuid = Uuid::from_u128(1);
    const TEMPLATE_ID: Uuid = Uuid::from_u128(2);

    struct NoopUploadEventSink;

    impl crate::youtube::UploadEventSink for NoopUploadEventSink {
        fn emit(&self, _event: crate::youtube::UploadEvent) {}
    }

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 11)
            .unwrap()
            .and_hms_opt(8, 0, 0)
            .unwrap()
    }

    fn test_state(dir: &Path) -> AppState {
        std::fs::create_dir_all(dir).unwrap();
        let store = ContentStore::new_arc(StoragePaths::from_dir(dir.to_path_buf()));
        let tracer = Arc::new(Tracer::new());
        tracer.init(&crate::domain::user_settings::UserSettings::default(), dir);
        let token_service = Arc::new(TokenService::new());
        let runner = Arc::new(crate::youtube::UploadRunner::new(
            store.clone(),
            token_service.clone(),
            Arc::new(crate::youtube::Throttle::new(Arc::new(
                std::sync::atomic::AtomicU64::new(0),
            ))),
            Arc::new(NoopUploadEventSink),
        ));
        AppState {
            store,
            tracer,
            load_outcome: LoadOutcomeSummary {
                reserialize: ReserializeFlags::default(),
                backup_recovered_files: Vec::new(),
            },
            token_service,
            image_cache: crate::image_render::new_image_cache(),
            auth: Arc::new(crate::youtube::AuthService::new()),
            runner,
            sign_in_cancel: std::sync::Mutex::new(std::collections::HashMap::new()),
            session_claim: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            auto_set_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            auto_set_notify: Arc::new(tokio::sync::Notify::new()),
            auto_set_cancel: tokio_util::sync::CancellationToken::new(),
            resume_uploads: std::sync::atomic::AtomicBool::new(true),
            post_upload_action: std::sync::Mutex::new(PostUploadAction::None),
            postpone_post_upload_action: std::sync::atomic::AtomicBool::new(false),
            pending_post_upload: std::sync::Mutex::new(None),
            session_generation: std::sync::atomic::AtomicU64::new(0),
            automation_executor: noop_automation_executor(),
            automation_session_state: Arc::new(AutomationSessionState::new()),
            watcher: None,
            watcher_cancel: tokio_util::sync::CancellationToken::new(),
        }
    }

    fn account() -> YoutubeAccount {
        YoutubeAccount {
            guid: ACCOUNT_ID,
            name: "Account".to_string(),
            refresh_token: None,
            refresh_token_custom_api_credentials: None,
        }
    }

    fn template(guid: Uuid, root: Option<&Path>) -> Template {
        Template {
            guid,
            created: now(),
            last_modified: now(),
            name: "Template".to_string(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids: Vec::new(),
            image_file_path: None,
            template_mode: TemplateMode::FolderBased,
            root_folder_path: root.map(|path| path.to_string_lossy().into_owned()),
            part_of_file_name: None,
            thumbnail_folder_path: None,
            thumbnail_fallback_file_path: None,
            is_default: false,
            placeholder_folder_path: None,
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: ACCOUNT_ID,
            enable_automation: false,
            automation_settings: None,
        }
    }

    fn upload(guid: Uuid, path: &Path, template_id: Option<Uuid>) -> Upload {
        Upload {
            guid,
            created: now(),
            last_modified: now(),
            upload_start: None,
            upload_end: None,
            file_path: path.to_string_lossy().into_owned(),
            thumbnail_file_path: None,
            playlist_id: None,
            template_id,
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "Original".to_string(),
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            resumable_session_uri: None,
            bytes_sent: 0,
            video_id: None,
            not_exists_on_youtube: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: ACCOUNT_ID,
        }
    }

    fn replace_graph(state: &AppState, templates: Vec<Template>, uploads: Vec<Upload>) {
        let upload_list_order = uploads.iter().map(|upload| upload.guid).collect();
        state.store.replace_graph(ContentGraph {
            accounts: vec![account()],
            playlists: Vec::new(),
            templates,
            uploads_all: uploads,
            upload_list_order,
        });
    }

    fn read_json(path: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn update_upload_applies_patch_saves_uploads_and_roundtrips_category_language() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video-bytes").unwrap();
        let guid = Uuid::from_u128(3);
        replace_graph(&state, Vec::new(), vec![upload(guid, &video, None)]);

        let view = update_upload_impl(
            &state,
            guid,
            UploadPatch {
                title: Some("Edited title".to_string()),
                description: Some(Some("Edited description".to_string())),
                tags: Some(vec!["tag".to_string()]),
                category_id: Some(Some(24)),
                video_language: Some(Some("en-US".to_string())),
                description_language: Some(Some("de-DE".to_string())),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(view.title, "Edited title");
        assert_eq!(view.category_id, Some(24));
        assert_eq!(view.video_language.as_deref(), Some("en-US"));
        assert_eq!(view.description_language.as_deref(), Some("de-DE"));
        let wire = serde_json::to_value(&view).unwrap();
        assert_eq!(wire["category_id"], 24);
        assert_eq!(wire["video_language"], "en-US");
        assert_eq!(wire["description_language"], "de-DE");

        // ContentStore::new_arc attaches the real debouncer; flush proves
        // the command scheduled a save, not merely mutated memory.
        state.store.flush_pending();
        let disk = read_json(&state.store.paths().uploads);
        let text = disk.to_string();
        assert!(text.contains("Edited title"), "{text}");
        assert!(text.contains("en-US"), "{text}");
        assert!(text.contains("de-DE"), "{text}");
    }

    #[test]
    fn apply_template_to_upload_substitutes_sibling_placeholder_txt_and_saves_template_and_uploads()
    {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let videos = tmp.path().join("videos");
        std::fs::create_dir_all(&videos).unwrap();
        let video = videos.join("clip.mkv");
        std::fs::write(&video, b"video").unwrap();
        let placeholder = videos.join("clip.txt");
        std::fs::write(&placeholder, "#alpha# and #beta#").unwrap();

        let mut template = template(TEMPLATE_ID, Some(tmp.path()));
        template.title = Some("Title #0#".to_string());
        template.description = Some("Description #1#".to_string());
        template.tags = vec!["#0#".to_string(), "fixed".to_string()];
        let upload_guid = Uuid::from_u128(3);
        replace_graph(
            &state,
            vec![template],
            vec![upload(upload_guid, &video, None)],
        );

        let view = apply_template_to_upload_impl(
            &state,
            upload_guid,
            TEMPLATE_ID,
            Some(placeholder.to_string_lossy().into_owned()),
        )
        .unwrap();

        assert_eq!(view.title, "Title alpha");
        assert_eq!(view.description.as_deref(), Some("Description beta"));
        assert_eq!(view.tags, vec!["alpha".to_string(), "fixed".to_string()]);
        assert_eq!(view.template_id, Some(TEMPLATE_ID));
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.template_by_id(&TEMPLATE_ID).unwrap().upload_ids,
            vec![upload_guid]
        );

        state.store.flush_pending();
        assert!(state.store.paths().uploads.exists());
        assert!(state.store.paths().template_list.exists());
    }

    #[test]
    fn add_files_matches_folder_reads_thumbnail_and_txt_slots_publish_at_and_sorts() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let root = tmp.path().join("root");
        let videos = root.join("videos");
        let thumbs = root.join("thumbs");
        std::fs::create_dir_all(&videos).unwrap();
        std::fs::create_dir_all(&thumbs).unwrap();

        let first = videos.join("a_first.mkv");
        let second = videos.join("b_second.mkv");
        std::fs::write(&first, b"first").unwrap();
        std::fs::write(&second, b"second").unwrap();
        std::fs::write(videos.join("a_first.png"), b"png").unwrap();
        std::fs::write(videos.join("a_first.txt"), "#alpha#").unwrap();

        let mut template = template(TEMPLATE_ID, Some(&root));
        template.title = Some("#0#".to_string());
        template.thumbnail_folder_path = Some(thumbs.to_string_lossy().into_owned());
        template.use_publish_at_schedule = true;
        let mut schedule = Schedule::new(now());
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = NaiveDate::from_ymd_opt(2026, 12, 11)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        schedule.daily_day_frequency = 1;
        schedule.daily_default_time = ScheduleTime::from_hms(10, 0, 0).unwrap();
        schedule.daily_has_advanced_schedule = false;
        template.publish_at_schedule = Some(schedule);
        replace_graph(&state, vec![template], Vec::new());

        let output = add_files_impl(
            &state,
            vec![
                second.to_string_lossy().into_owned(),
                first.to_string_lossy().into_owned(),
            ],
            ACCOUNT_ID,
            None,
        )
        .unwrap();

        assert_eq!(output.added.len(), 2);
        assert!(output.result.template_auto_added);
        let mut expected = vec![
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ];
        expected.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        let actual_paths: Vec<String> = output
            .added
            .iter()
            .map(|upload| upload.file_path.clone())
            .collect();
        assert_eq!(actual_paths, expected);

        let first_view = output
            .added
            .iter()
            .find(|upload| upload.file_path == first.to_string_lossy())
            .unwrap();
        assert_eq!(first_view.title, "alpha");
        assert_eq!(
            first_view.thumbnail_file_path.as_deref(),
            Some(first.with_extension("png").to_string_lossy().as_ref())
        );
        assert!(first_view.publish_at.is_some());
        assert_eq!(first_view.visibility, Visibility::Private);
        let publish_at: Vec<NaiveDateTime> = output
            .added
            .iter()
            .filter_map(|upload| upload.publish_at)
            .collect();
        assert_eq!(publish_at.len(), 2);
        assert!(publish_at[0] != publish_at[1]);

        let order_path = read_json(&state.store.paths().upload_list);
        let graph = state.store.graph_snapshot();
        let listed: Vec<String> = order_path["uploads"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|id| id.as_str())
            .map(|id| id.to_string())
            .collect();
        assert_eq!(listed.len(), 2);
        let listed_paths: Vec<String> = listed
            .iter()
            .filter_map(|id| Uuid::parse_str(id).ok())
            .filter_map(|id| {
                graph
                    .upload_by_id(&id)
                    .map(|upload| upload.file_path.clone())
            })
            .collect();
        // `ordered_paths` checks list ordering separately from DTO ordering.
        let ordered_paths: Vec<String> = order_path["uploads"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|id| id.as_str())
            .filter_map(|id| Uuid::parse_str(id).ok())
            .filter_map(|id| {
                graph
                    .upload_by_id(&id)
                    .map(|upload| upload.file_path.clone())
            })
            .collect();
        assert_eq!(ordered_paths, expected);
        assert_eq!(listed_paths, expected);
        assert!(state.store.paths().uploads.exists());
        assert!(state.store.paths().template_list.exists());
    }

    #[test]
    fn bulk_delete_keep_last_keeps_last_per_template_and_drops_template_less() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let video_root = tmp.path().join("videos");
        std::fs::create_dir_all(&video_root).unwrap();
        let t1 = TEMPLATE_ID;
        let t2 = Uuid::from_u128(99);
        let u1 = Uuid::from_u128(3);
        let u2 = Uuid::from_u128(4);
        let u3 = Uuid::from_u128(5);
        let u4 = Uuid::from_u128(6);
        let u5 = Uuid::from_u128(7);
        let mut templates = vec![template(t1, None), template(t2, None)];
        templates[0].upload_ids = vec![u1, u2, u3];
        templates[1].upload_ids = vec![u4];
        let uploads = vec![
            upload(u1, &video_root.join("1.mkv"), Some(t1)),
            upload(u2, &video_root.join("2.mkv"), Some(t1)),
            upload(u3, &video_root.join("3.mkv"), Some(t1)),
            upload(u4, &video_root.join("4.mkv"), Some(t2)),
            upload(u5, &video_root.join("5.mkv"), None),
        ];
        replace_graph(&state, templates, uploads);

        bulk_delete_uploads_impl(
            &state,
            BulkDeleteSpec {
                template: BulkTemplateSelector::All,
                status: BulkStatusFilter::All,
                keep_last: true,
                account_filter: None,
            },
        )
        .unwrap();

        let graph = state.store.graph_snapshot();
        let remaining: Vec<Uuid> = graph.upload_list_order.clone();
        assert_eq!(remaining, vec![u3, u4]);
        assert!(state.store.paths().uploads.exists());
        assert!(state.store.paths().upload_list.exists());
        assert!(state.store.paths().template_list.exists());
    }

    #[test]
    fn set_template_image_collision_rename_image1_to_image12() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let source_dir = tmp.path().join("source");
        std::fs::create_dir_all(&source_dir).unwrap();
        let source = source_dir.join("image1.png");
        std::fs::write(&source, b"new-image").unwrap();

        let template_image_dir = data.join("TemplateImages");
        std::fs::create_dir_all(&template_image_dir).unwrap();
        std::fs::write(template_image_dir.join("image1.png"), b"old-image").unwrap();
        let collision = template_image_dir.join("image12.png");
        let t1 = Uuid::from_u128(3);
        replace_graph(&state, vec![template(t1, None)], Vec::new());

        let view = set_template_image_impl(
            &state,
            t1,
            Some(source.to_string_lossy().into_owned()),
            TemplateImageKind::Banner,
        )
        .unwrap();
        assert_eq!(view.image_file_path.unwrap(), collision.to_string_lossy());
        assert!(collision.exists());
        assert!(!template_image_dir.join("image13.png").exists());
    }

    #[test]
    fn set_template_image_refcount_delete_banner() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let template_image_dir = data.join("TemplateImages");
        std::fs::create_dir_all(&template_image_dir).unwrap();
        let shared = template_image_dir.join("image1.png");
        std::fs::write(&shared, b"image").unwrap();
        let shared_string = shared.to_string_lossy().into_owned();
        let t1 = Uuid::from_u128(3);
        let t2 = Uuid::from_u128(4);
        let mut templates = vec![template(t1, None), template(t2, None)];
        templates[0].image_file_path = Some(shared_string.clone());
        templates[1].image_file_path = Some(shared_string.clone());
        replace_graph(&state, templates, Vec::new());

        set_template_image_impl(&state, t1, None, TemplateImageKind::Banner).unwrap();
        assert!(
            shared.exists(),
            "second template still references old image"
        );
        set_template_image_impl(&state, t2, None, TemplateImageKind::Banner).unwrap();
        assert!(
            !shared.exists(),
            "last reference removal deletes stored image"
        );
    }

    #[test]
    fn set_template_image_refcount_delete_fallback_checks_templates_and_uploads() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let fallback_dir = data.join("FallbackThumbnailImages");
        std::fs::create_dir_all(&fallback_dir).unwrap();
        let fallback = fallback_dir.join("fallback.png");
        std::fs::write(&fallback, b"fallback").unwrap();
        let fallback_string = fallback.to_string_lossy().into_owned();
        let t1 = Uuid::from_u128(3);
        let t2 = Uuid::from_u128(4);
        let mut templates = vec![template(t1, None), template(t2, None)];
        templates[0].thumbnail_fallback_file_path = Some(fallback_string.clone());
        let video = tmp.path().join("video.mkv");
        let mut referenced_upload = upload(Uuid::from_u128(50), &video, None);
        referenced_upload.thumbnail_file_path = Some(fallback_string.clone());
        replace_graph(&state, templates, vec![referenced_upload]);

        let upload_id = Uuid::from_u128(50);
        let _ = t2;
        set_template_image_impl(&state, t1, None, TemplateImageKind::FallbackThumbnail).unwrap();
        assert!(
            fallback.exists(),
            "upload thumbnail keeps fallback image alive"
        );
        update_upload_impl(
            &state,
            upload_id,
            UploadPatch {
                thumbnail_file_path: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !fallback.exists(),
            "removing final upload/template reference deletes stored image"
        );
    }

    #[test]
    fn set_upload_status_pause_verify_gate_and_reset_status_bytes_sent_rule() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let guid = Uuid::from_u128(3);
        let mut invalid = upload(guid, &video, None);
        invalid.title = "a".repeat(101);
        invalid.bytes_sent = 10;
        invalid.resumable_session_uri = Some("session".to_string());
        replace_graph(&state, Vec::new(), vec![invalid]);

        // Pause is always allowed; reset/status changes require verification.
        let paused = set_upload_status_impl(&state, guid, UplStatus::Paused).unwrap();
        assert_eq!(paused.status, UplStatus::Paused);
        let error = set_upload_status_impl(&state, guid, UplStatus::ReadyForUpload).unwrap_err();
        assert!(error.contains("upload does not verify"), "{error}");
    }

    #[test]
    fn reset_upload_status_target_verify_gate_and_bytes_sent() {
        let tmp = tempfile::tempdir().unwrap();
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let mut upload = upload(Uuid::from_u128(3), &video, None);
        upload.status = UplStatus::Paused;
        upload.bytes_sent = 0;
        let length = file_length(&video);
        assert_eq!(
            reset_upload_status_target(&upload, length),
            Some(UplStatus::ReadyForUpload)
        );
        upload.bytes_sent = 1;
        assert_eq!(
            reset_upload_status_target(&upload, length),
            Some(UplStatus::Stopped)
        );
        upload.status = UplStatus::Stopped;
        assert_eq!(
            reset_upload_status_target(&upload, length),
            Some(UplStatus::ReadyForUpload)
        );
        upload.status = UplStatus::Finished;
        assert_eq!(
            reset_upload_status_target(&upload, length),
            Some(UplStatus::ReadyForUpload)
        );
        upload.status = UplStatus::Paused;
        upload.title = "a".repeat(101);
        assert_eq!(reset_upload_status_target(&upload, length), None);
    }

    #[test]
    fn reset_upload_to_template_attribute_enum_and_individual_attribute() {
        let names = [
            "All",
            "Title",
            "Description",
            "Tags",
            "Visibility",
            "VideoLanguage",
            "DescriptionLanguage",
            "PublishAt",
            "Playlist",
            "Category",
        ];
        for name in names {
            let _attribute: UploadTemplateAttribute =
                serde_json::from_value(serde_json::json!(name)).unwrap();
            // Member accepted; this enum is input-only.
        }

        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let video = tmp.path().join("clip.mkv");
        std::fs::write(&video, b"video").unwrap();
        let upload_guid = Uuid::from_u128(3);
        let mut template = template(TEMPLATE_ID, None);
        template.title = Some("Template title".to_string());
        template.description = Some("Template description".to_string());
        template.tags = vec!["x".to_string()];
        template.visibility = Visibility::Unlisted;
        template.video_language = Some("fr-FR".to_string());
        template.description_language = Some("de-DE".to_string());
        template.category_id = Some(24);
        let mut original = upload(upload_guid, &video, Some(TEMPLATE_ID));
        original.title = "Original".to_string();
        original.description = Some("Original description".to_string());
        original.tags = vec!["original".to_string()];
        replace_graph(&state, vec![template], vec![original]);

        let view =
            reset_upload_to_template_impl(&state, upload_guid, UploadTemplateAttribute::Title)
                .unwrap();
        assert_eq!(view.title, "Template title");
        assert_eq!(view.description.as_deref(), Some("Original description"));
        let view =
            reset_upload_to_template_impl(&state, upload_guid, UploadTemplateAttribute::Category)
                .unwrap();
        assert_eq!(view.category_id, Some(24));
    }

    #[test]
    fn template_crud_copy_account_delete_and_finished_uploads() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let second_account = Uuid::from_u128(100);
        let mut graph = state.store.graph_snapshot();
        graph.accounts.push(account());
        graph.accounts.push(YoutubeAccount {
            guid: second_account,
            name: "Second".to_string(),
            refresh_token: None,
            refresh_token_custom_api_credentials: None,
        });
        state.store.replace_graph(graph);

        let created = create_template_impl(
            &state,
            CreateTemplateInput {
                name: "New".to_string(),
                image_file_path: None,
                template_mode: TemplateMode::FolderBased,
                root_folder_path: None,
                part_of_file_name: None,
                youtube_account_id: ACCOUNT_ID,
            },
        )
        .unwrap();
        let guid = created.guid;
        let updated = update_template_impl(
            &state,
            guid,
            TemplatePatch {
                title: Some(Some("Title".to_string())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(updated.title.as_deref(), Some("Title"));
        let copied = copy_template_impl(&state, guid, None).unwrap();
        assert_eq!(copied.name, "Copy of New");
        assert_eq!(copied.title.as_deref(), Some("Title"));
        assert_ne!(copied.guid, guid);

        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let upload_guid = Uuid::from_u128(3);
        let mut finished = upload(upload_guid, &video, Some(guid));
        finished.status = UplStatus::Finished;
        finished.video_id = Some("video-id".to_string());
        finished.not_exists_on_youtube = true;
        let mut not_finished = upload(Uuid::from_u128(4), &video, Some(guid));
        not_finished.status = UplStatus::ReadyForUpload;
        let mut graph = state.store.graph_snapshot();
        graph
            .templates
            .iter_mut()
            .find(|t| t.guid == guid)
            .unwrap()
            .upload_ids = vec![upload_guid, Uuid::from_u128(4)];
        graph.uploads_all.push(finished);
        graph.uploads_all.push(not_finished);
        graph.upload_list_order.push(upload_guid);
        graph.upload_list_order.push(Uuid::from_u128(4));
        state.store.replace_graph(graph);

        let finished = get_template_finished_uploads_impl(&state, guid).unwrap();
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].video_id.as_deref(), Some("video-id"));
        assert_eq!(finished[0].title, "Original");
        assert!(!finished[0].exists_on_youtube);

        set_template_account_impl(&state, guid, second_account).unwrap();
        let graph = state.store.graph_snapshot();
        let template = graph.template_by_id(&guid).unwrap();
        assert_eq!(template.youtube_account_id, second_account);
        assert!(template.upload_ids.is_empty());
        assert!(
            graph
                .uploads_all
                .iter()
                .all(|upload| upload.template_id != Some(guid))
        );

        delete_template_impl(&state, guid).unwrap();
        assert!(state.store.graph_snapshot().template_by_id(&guid).is_none());
    }

    #[test]
    fn copy_template_name_parameter_defaults_applies_and_rejects_blank() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut original = template(TEMPLATE_ID, None);
        original.name = "Original".to_string();
        replace_graph(&state, vec![original], Vec::new());

        // (a) No name: the C# default naming is kept.
        let default_copy = copy_template_impl(&state, TEMPLATE_ID, None).unwrap();
        assert_eq!(default_copy.name, "Copy of Original");

        // (b) A given name is used.
        let named_copy =
            copy_template_impl(&state, TEMPLATE_ID, Some("Renamed".to_string())).unwrap();
        assert_eq!(named_copy.name, "Renamed");

        // (c) Whitespace-only names fail and leave the graph untouched.
        let template_count = state.store.graph_snapshot().templates.len();
        let error = copy_template_impl(&state, TEMPLATE_ID, Some(" \t ".to_string())).unwrap_err();
        assert_eq!(error, "Template name must not be null or empty.");
        assert_eq!(state.store.graph_snapshot().templates.len(), template_count);

        // (d) Duplicate names are allowed (C# has no uniqueness constraint).
        let duplicate_copy =
            copy_template_impl(&state, TEMPLATE_ID, Some("Original".to_string())).unwrap();
        assert_eq!(duplicate_copy.name, "Original");
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.templates.iter().filter(|t| t.name == "Original").count(),
            2
        );
    }

    #[test]
    fn copy_template_clones_schedule_automation_and_copies_banner() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let source_dir = tmp.path().join("source");
        std::fs::create_dir_all(&source_dir).unwrap();
        let source_image = source_dir.join("image1.png");
        std::fs::write(&source_image, b"image").unwrap();

        let mut original = template(TEMPLATE_ID, None);
        original.image_file_path = Some(source_image.to_string_lossy().into_owned());
        original.is_default = true;
        original.upload_ids = vec![Uuid::from_u128(9)];
        original.use_publish_at_schedule = true;
        original.publish_at_schedule = Some(Schedule::new(now()));
        original.enable_automation = true;
        original.automation_settings = Some(crate::domain::automation_settings::AutomationSettings {
            file_filter: Some("*.mkv".to_string()),
            ..Default::default()
        });
        replace_graph(&state, vec![original.clone()], Vec::new());

        let copied = copy_template_impl(&state, TEMPLATE_ID, None).unwrap();
        assert!(!copied.is_default, "a copy is never the default template");
        assert!(copied.upload_ids.is_empty(), "upload links are not cloned");
        assert!(copied.use_publish_at_schedule);
        assert_eq!(copied.publish_at_schedule, original.publish_at_schedule);
        assert!(copied.enable_automation);
        assert_eq!(
            copied
                .automation_settings
                .as_ref()
                .and_then(|settings| settings.file_filter.as_deref()),
            Some("*.mkv")
        );
        let copied_image = copied.image_file_path.clone().unwrap();
        assert!(std::path::Path::new(&copied_image).exists());
        assert_eq!(
            std::path::Path::new(&copied_image).parent().unwrap(),
            data.join("TemplateImages").as_path()
        );

        // A second copy collides and is renamed instead of overwritten.
        let second = copy_template_impl(&state, TEMPLATE_ID, None).unwrap();
        let second_image = second.image_file_path.unwrap();
        assert_ne!(second_image, copied_image);
        assert!(std::path::Path::new(&second_image).exists());
    }

    #[test]
    fn template_schedule_interlocks() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let mut graph = state.store.graph_snapshot();
        graph.accounts.push(account());
        state.store.replace_graph(graph);
        let created = create_template_impl(
            &state,
            CreateTemplateInput {
                name: "Schedule".to_string(),
                image_file_path: None,
                template_mode: TemplateMode::FolderBased,
                root_folder_path: None,
                part_of_file_name: None,
                youtube_account_id: ACCOUNT_ID,
            },
        )
        .unwrap();

        let enabled = update_template_impl(
            &state,
            created.guid,
            TemplatePatch {
                use_publish_at_schedule: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(enabled.use_publish_at_schedule);
        assert!(enabled.publish_at_schedule.is_some());
        assert_eq!(enabled.visibility, Visibility::Private);

        let disabled = update_template_impl(
            &state,
            created.guid,
            TemplatePatch {
                visibility: Some(Visibility::Public),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!disabled.use_publish_at_schedule);
        assert_eq!(disabled.visibility, Visibility::Public);
        assert!(
            disabled.publish_at_schedule.is_some(),
            "schedule value itself is retained"
        );
    }

    fn schedule_slot(hour: u8, minute: u8) -> [Option<ScheduleTime>; 3] {
        [
            Some(ScheduleTime::from_hms(hour, minute, 0).unwrap()),
            None,
            None,
        ]
    }

    fn schedule_time(hour: u8, minute: u8) -> ScheduleTime {
        ScheduleTime::from_hms(hour, minute, 0).unwrap()
    }

    /// Fully populated valid schedule for the update_template round-trip:
    /// every section internally consistent, dormant entries included.
    fn valid_schedule() -> Schedule {
        let mut schedule = Schedule::new(now());
        schedule.schedule_frequency = ScheduleFrequency::Weekly;
        // Daily: advanced, days 1-2 active, day 3 inactive (dormant entry).
        schedule.daily_day_frequency = 2;
        schedule.daily_days = [true, true, false];
        schedule.daily_has_advanced_schedule = true;
        schedule.daily_day_times = std::collections::BTreeMap::from([
            (
                0,
                [
                    Some(schedule_time(8, 0)),
                    Some(schedule_time(9, 0)),
                    Some(schedule_time(10, 0)),
                ],
            ),
            (1, schedule_slot(7, 0)),
            (2, schedule_slot(6, 0)),
        ]);
        // Weekly (active frequency): advanced, Monday + Wednesday active,
        // Friday dormant entry.
        schedule.weekly_week_frequency = 2;
        schedule.weekly_days = [true, false, true, false, false, false, false];
        schedule.weekly_has_advanced_schedule = true;
        schedule.weekly_day_times = std::collections::BTreeMap::from([
            (
                Weekday::Monday,
                [Some(schedule_time(8, 0)), Some(schedule_time(9, 0)), None],
            ),
            (Weekday::Wednesday, schedule_slot(7, 0)),
            (
                Weekday::Friday,
                [
                    Some(schedule_time(6, 0)),
                    Some(schedule_time(7, 0)),
                    Some(schedule_time(8, 0)),
                ],
            ),
        ]);
        // Monthly: relative mode selected, advanced; one active combination
        // plus a dormant combination/entry, plus dormant date-based data.
        schedule.monthly_month_frequency = 3;
        schedule.monthly_month_date_based = false;
        schedule.monthly_month_date_based_dates[4] = true; // day 5
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_date_based_day_times =
            std::collections::BTreeMap::from([
                (0, schedule_slot(9, 0)),
                (
                    4,
                    [Some(schedule_time(10, 0)), Some(schedule_time(11, 0)), None],
                ),
            ]);
        let second_friday = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let first_monday = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        schedule.monthly_month_relative_based_combinations = vec![second_friday];
        schedule.monthly_month_relative_based_day_times = Some(vec![
            (second_friday, schedule_slot(8, 30)),
            (first_monday, schedule_slot(7, 15)), // dormant
        ]);
        schedule
    }

    #[test]
    fn update_template_schedule_round_trip_and_past_specific_pass() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let valid = valid_schedule();
        let mut original = template(TEMPLATE_ID, None);
        original.publish_at_schedule = Some(valid.clone());
        replace_graph(&state, vec![original], Vec::new());

        // (a) Unchanged resend of a fully populated valid schedule passes
        // and is stored unchanged (no legacy lockout).
        let view = update_template_impl(
            &state,
            TEMPLATE_ID,
            TemplatePatch {
                publish_at_schedule: Some(Some(valid.clone())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(view.publish_at_schedule, Some(valid.clone()));
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.template_by_id(&TEMPLATE_ID).unwrap().publish_at_schedule,
            Some(valid.clone())
        );

        // (g) A past SpecificDate is legitimate server-side.
        let mut past_specific = valid.clone();
        past_specific.schedule_frequency = ScheduleFrequency::SpecificDate;
        past_specific.specific_date_date_time = NaiveDate::from_ymd_opt(2020, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let view = update_template_impl(
            &state,
            TEMPLATE_ID,
            TemplatePatch {
                publish_at_schedule: Some(Some(past_specific.clone())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(view.publish_at_schedule, Some(past_specific.clone()));
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.template_by_id(&TEMPLATE_ID).unwrap().publish_at_schedule,
            Some(past_specific)
        );

        // Null clear (Some(None)) skips validation and remains allowed.
        let view = update_template_impl(
            &state,
            TEMPLATE_ID,
            TemplatePatch {
                publish_at_schedule: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(view.publish_at_schedule, None);
    }

    #[test]
    fn update_template_rejects_invalid_schedule_and_leaves_graph_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let valid = valid_schedule();
        let mut original = template(TEMPLATE_ID, None);
        original.publish_at_schedule = Some(valid.clone());
        let before = original.clone();
        replace_graph(&state, vec![original], Vec::new());

        let stored = |state: &AppState| {
            state
                .store
                .graph_snapshot()
                .template_by_id(&TEMPLATE_ID)
                .unwrap()
                .clone()
        };
        let attempt = |invalid: Schedule| {
            update_template_impl(
                &state,
                TEMPLATE_ID,
                TemplatePatch {
                    publish_at_schedule: Some(Some(invalid)),
                    ..Default::default()
                },
            )
        };

        // (b) Slot-order violation (active weekly Monday).
        let mut invalid = valid.clone();
        invalid.weekly_day_times.insert(
            Weekday::Monday,
            [
                Some(schedule_time(10, 0)),
                Some(schedule_time(9, 0)),
                None,
            ],
        );
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: Monday Time 1 must be smaller than Monday Time 2."
        );
        assert_eq!(stored(&state), before);

        // (c) Active frequency (Weekly) of 0.
        let mut invalid = valid.clone();
        invalid.weekly_week_frequency = 0;
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: Only numbers > 0 allowed."
        );
        assert_eq!(stored(&state), before);

        // (d) Advanced on + active Monday with its entry removed.
        let mut invalid = valid.clone();
        invalid.weekly_day_times.remove(&Weekday::Monday);
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: Missing day-times entry for an active advanced-schedule day."
        );
        assert_eq!(stored(&state), before);

        // (e) Weekly with no active days.
        let mut invalid = valid.clone();
        invalid.weekly_days = [false; 7];
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: No day of the week is active in this schedule."
        );
        assert_eq!(stored(&state), before);

        // (e) Monthly relative mode selected with empty combinations.
        let mut invalid = valid.clone();
        invalid.monthly_month_relative_based_combinations.clear();
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: No month relative day combinations in this schedule."
        );
        assert_eq!(stored(&state), before);

        // (f) Out-of-range daily day-times key.
        let mut invalid = valid.clone();
        invalid.daily_day_times.insert(3, schedule_slot(8, 0));
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: dayIndex must be between 0 and 2."
        );
        assert_eq!(stored(&state), before);

        // (f) Duplicate monthly-relative combination.
        let mut invalid = valid.clone();
        let duplicate = invalid.monthly_month_relative_based_combinations[0];
        invalid
            .monthly_month_relative_based_combinations
            .push(duplicate);
        assert_eq!(
            attempt(invalid).unwrap_err(),
            "invalid schedule: Unexpected MonthRelativeCombination count."
        );
        assert_eq!(stored(&state), before);
    }

    #[test]
    fn playlist_title_delete_and_add_from_fetched() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let playlist_id = "playlist-1".to_string();
        let mut templates = vec![template(TEMPLATE_ID, None)];
        templates[0].playlist_id = Some(playlist_id.clone());
        let upload_guid = Uuid::from_u128(3);
        let mut uploads = vec![upload(
            upload_guid,
            &tmp.path().join("v.mkv"),
            Some(TEMPLATE_ID),
        )];
        uploads[0].playlist_id = Some(playlist_id.clone());
        replace_graph(&state, templates, uploads);
        let mut graph = state.store.graph_snapshot();
        graph.playlists.push(crate::domain::playlist::Playlist {
            playlist_id: playlist_id.clone(),
            title: "Old".to_string(),
            created: now(),
            last_modified: now(),
            not_exists_on_youtube: false,
            youtube_account_id: ACCOUNT_ID,
        });
        state.store.replace_graph(graph);

        let renamed =
            update_playlist_title_impl(&state, playlist_id.clone(), "New title".to_string())
                .unwrap();
        assert_eq!(renamed.title, "New title");
        let disk = read_json(&state.store.paths().playlist_list);
        assert!(disk.to_string().contains("New title"), "{disk}");

        delete_playlist_impl(&state, playlist_id.clone()).unwrap();
        let graph = state.store.graph_snapshot();
        assert!(graph.playlist_by_id(&playlist_id).is_none());
        assert!(graph.templates[0].playlist_id.is_none());
        assert!(graph.uploads_all[0].playlist_id.is_none());

        let added = add_playlists_from_fetched_impl(
            &state,
            ACCOUNT_ID,
            vec!["fetched-1".to_string(), "fetched-1".to_string()],
            vec![PlaylistView {
                id: "fetched-1".to_string(),
                title: "Fetched title".to_string(),
                account_id: ACCOUNT_ID,
            }],
            now(),
        )
        .unwrap();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].title, "Fetched title");
    }

    #[test]
    fn no_secret_sentinels_in_new_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let upload_guid = Uuid::from_u128(3);
        let mut uploads = vec![upload(upload_guid, &video, None)];
        uploads[0].resumable_session_uri = Some("SENTINEL_RESUMABLE_SESSION".to_string());
        replace_graph(&state, Vec::new(), uploads);
        let outputs = vec![
            serde_json::to_string(
                &set_upload_status_impl(&state, upload_guid, UplStatus::Paused).unwrap(),
            )
            .unwrap(),
            serde_json::to_string(&get_initial_state_impl(&state)).unwrap(),
        ];
        for output in outputs {
            assert!(!output.contains("SENTINEL_RESUMABLE_SESSION"), "{output}");
            assert!(!output.contains("resumable_session_uri"), "{output}");
        }
    }

    #[test]
    fn bulk_reset_status_filters_and_stopped_requires_non_empty_session() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let template_id = TEMPLATE_ID;
        let mut templated = template(template_id, None);
        let uploads = vec![
            upload(
                Uuid::from_u128(3),
                &tmp.path().join("1.mkv"),
                Some(template_id),
            ),
            upload(Uuid::from_u128(4), &tmp.path().join("2.mkv"), None),
            upload(
                Uuid::from_u128(5),
                &tmp.path().join("3.mkv"),
                Some(template_id),
            ),
        ];
        let mut uploads = uploads;
        uploads[0].status = UplStatus::Paused;
        uploads[1].status = UplStatus::Paused;
        uploads[2].status = UplStatus::Finished;
        templated.upload_ids = vec![uploads[0].guid, uploads[2].guid];
        replace_graph(&state, vec![templated], uploads);

        let changed = bulk_reset_status_impl(
            &state,
            BulkResetStatusSpec {
                template: BulkTemplateSelector::All,
                status: BulkStatusFilter::UplStatus(UplStatus::Paused),
                account_filter: None,
                reset_to_status: UplStatus::ReadyForUpload,
            },
        )
        .unwrap();
        assert_eq!(changed, vec![Uuid::from_u128(3), Uuid::from_u128(4)]);

        let state = test_state(tmp.path());
        let ids = [Uuid::from_u128(3), Uuid::from_u128(4), Uuid::from_u128(5)];
        let mut uploads = ids
            .iter()
            .map(|id| upload(*id, &tmp.path().join(format!("{id}.mkv")), None))
            .collect::<Vec<_>>();
        for item in &mut uploads {
            item.status = UplStatus::Paused;
            item.bytes_sent = 10;
        }
        uploads[1].resumable_session_uri = Some("session".to_string());
        uploads[2].resumable_session_uri = Some("   ".to_string());
        replace_graph(&state, Vec::new(), uploads);

        let changed = bulk_reset_status_impl(
            &state,
            BulkResetStatusSpec {
                template: BulkTemplateSelector::All,
                status: BulkStatusFilter::All,
                account_filter: None,
                reset_to_status: UplStatus::Stopped,
            },
        )
        .unwrap();
        assert_eq!(changed, vec![ids[1]]);
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.upload_by_id(&ids[0]).unwrap().status,
            UplStatus::Paused
        );
        assert_eq!(
            graph.upload_by_id(&ids[1]).unwrap().status,
            UplStatus::Stopped
        );
        assert_eq!(
            graph.upload_by_id(&ids[2]).unwrap().status,
            UplStatus::Paused
        );
    }

    #[test]
    fn bulk_reset_attributes_all_selector_includes_template_less_without_failing() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let template_id = TEMPLATE_ID;
        let mut templated_template = template(template_id, None);
        templated_template.title = Some("Template title".to_string());
        let templated_guid = Uuid::from_u128(3);
        let untemplated_guid = Uuid::from_u128(4);
        templated_template.upload_ids = vec![templated_guid];
        let mut templated = upload(templated_guid, &tmp.path().join("a.mkv"), Some(template_id));
        templated.title = "Original templated".to_string();
        templated.publish_at = Some(now());
        let mut untemplated = upload(untemplated_guid, &tmp.path().join("b.mkv"), None);
        untemplated.title = "Original untemplated".to_string();
        untemplated.publish_at = Some(now());
        replace_graph(
            &state,
            vec![templated_template],
            vec![templated, untemplated],
        );

        let changed = bulk_reset_attributes_impl(
            &state,
            BulkResetAttributesSpec {
                template: BulkTemplateSelector::All,
                attribute: UploadTemplateAttribute::All,
                account_filter: None,
            },
        )
        .unwrap();

        assert_eq!(changed, vec![templated_guid]);
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.upload_by_id(&templated_guid).unwrap().title,
            "Template title"
        );
        assert_eq!(
            graph.upload_by_id(&untemplated_guid).unwrap().title,
            "Original untemplated"
        );
        assert_eq!(
            graph.upload_by_id(&templated_guid).unwrap().publish_at,
            None
        );
        assert_eq!(
            graph.upload_by_id(&untemplated_guid).unwrap().publish_at,
            None
        );
    }

    #[test]
    fn bulk_reset_attributes_none_selector_keeps_template_less_and_skips_templated() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let template_id = TEMPLATE_ID;
        let mut templated_template = template(template_id, None);
        templated_template.title = Some("Template title".to_string());
        let templated_guid = Uuid::from_u128(3);
        let untemplated_guid = Uuid::from_u128(4);
        templated_template.upload_ids = vec![templated_guid];
        let mut templated = upload(templated_guid, &tmp.path().join("a.mkv"), Some(template_id));
        templated.title = "Original templated".to_string();
        let mut untemplated = upload(untemplated_guid, &tmp.path().join("b.mkv"), None);
        untemplated.title = "Original untemplated".to_string();
        replace_graph(
            &state,
            vec![templated_template],
            vec![templated, untemplated],
        );

        let changed = bulk_reset_attributes_impl(
            &state,
            BulkResetAttributesSpec {
                template: BulkTemplateSelector::None,
                attribute: UploadTemplateAttribute::Title,
                account_filter: None,
            },
        )
        .unwrap();

        assert_eq!(changed, Vec::<Uuid>::new());
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.upload_by_id(&templated_guid).unwrap().title,
            "Original templated"
        );
        assert_eq!(
            graph.upload_by_id(&untemplated_guid).unwrap().title,
            "Original untemplated"
        );
    }

    fn scheduled_template(guid: Uuid, account_id: Uuid) -> crate::domain::template::Template {
        let mut schedule = Schedule::new(now());
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = now();
        schedule.daily_day_frequency = 1;
        schedule.daily_default_time = ScheduleTime::from_hms(10, 0, 0).unwrap();
        let mut template = template(guid, None);
        template.use_publish_at_schedule = true;
        template.publish_at_schedule = Some(schedule);
        template.youtube_account_id = account_id;
        template
    }

    #[test]
    fn recalculate_publish_at_all_honors_start_date_and_account_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let account_id = ACCOUNT_ID;
        let other_account = Uuid::from_u128(100);
        let t1 = Uuid::from_u128(11);
        let t2 = Uuid::from_u128(12);
        let t3 = Uuid::from_u128(13);
        let u1 = Uuid::from_u128(3);
        let u2 = Uuid::from_u128(4);
        let u3 = Uuid::from_u128(5);
        let mut templates = vec![
            scheduled_template(t1, account_id),
            scheduled_template(t2, account_id),
            scheduled_template(t3, other_account),
        ];
        templates[0].upload_ids = vec![u1];
        templates[1].upload_ids = vec![u2];
        templates[2].upload_ids = vec![u3];
        let original_t3_start = templates[2]
            .publish_at_schedule
            .as_ref()
            .unwrap()
            .start_date;
        let mut uploads = vec![
            upload(u1, &tmp.path().join("1.mkv"), Some(t1)),
            upload(u2, &tmp.path().join("2.mkv"), Some(t2)),
            upload(u3, &tmp.path().join("3.mkv"), Some(t3)),
        ];
        for item in &mut uploads {
            item.publish_at = Some(now());
        }
        let mut graph = ContentGraph {
            accounts: vec![
                account(),
                YoutubeAccount {
                    guid: other_account,
                    name: "Other".to_string(),
                    refresh_token: None,
                    refresh_token_custom_api_credentials: None,
                },
            ],
            playlists: Vec::new(),
            templates,
            uploads_all: uploads,
            upload_list_order: vec![u1, u2, u3],
        };
        graph.accounts.shrink_to_fit();
        state.store.replace_graph(graph);

        let start_date = NaiveDate::from_ymd_opt(2027, 1, 2)
            .unwrap()
            .and_hms_opt(3, 4, 5)
            .unwrap();
        recalculate_publish_at_impl(
            &state,
            BulkTemplateSelector::All,
            Some(start_date),
            Some(account_id),
        )
        .unwrap();

        let graph = state.store.graph_snapshot();
        let schedule1 = graph
            .template_by_id(&t1)
            .unwrap()
            .publish_at_schedule
            .as_ref()
            .unwrap();
        let schedule2 = graph
            .template_by_id(&t2)
            .unwrap()
            .publish_at_schedule
            .as_ref()
            .unwrap();
        let schedule3 = graph
            .template_by_id(&t3)
            .unwrap()
            .publish_at_schedule
            .as_ref()
            .unwrap();
        assert_eq!(schedule1.start_date, start_date);
        assert_eq!(schedule2.start_date, start_date);
        assert!(schedule1.ignore_uploads_before.is_some());
        assert_eq!(schedule3.start_date, original_t3_start);
        assert_eq!(schedule3.ignore_uploads_before, None);
        assert_eq!(graph.upload_by_id(&u3).unwrap().publish_at, Some(now()));
    }

    #[test]
    fn recalculate_publish_at_guid_honors_start_date_and_account_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let template_id = TEMPLATE_ID;
        let upload_guid = Uuid::from_u128(3);
        let mut selected = scheduled_template(template_id, ACCOUNT_ID);
        selected.upload_ids = vec![upload_guid];
        let original_start = selected.publish_at_schedule.as_ref().unwrap().start_date;
        let mut item = upload(upload_guid, &tmp.path().join("v.mkv"), Some(template_id));
        item.publish_at = Some(now());
        replace_graph(&state, vec![selected], vec![item]);
        let start_date = NaiveDate::from_ymd_opt(2027, 2, 3)
            .unwrap()
            .and_hms_opt(4, 5, 6)
            .unwrap();

        recalculate_publish_at_impl(
            &state,
            BulkTemplateSelector::Guid(template_id),
            Some(start_date),
            Some(Uuid::from_u128(999)), // concrete template selection ignores account filter (C#)
        )
        .unwrap();

        let graph = state.store.graph_snapshot();
        let schedule = graph
            .template_by_id(&template_id)
            .unwrap()
            .publish_at_schedule
            .as_ref()
            .unwrap();
        assert_ne!(schedule.start_date, original_start);
        assert_eq!(schedule.start_date, start_date);
        assert!(schedule.ignore_uploads_before.is_some());
        assert!(
            graph
                .upload_by_id(&upload_guid)
                .unwrap()
                .publish_at
                .is_some()
        );
    }

    #[test]
    fn reset_upload_status_applies_verified_reset_choice_and_verify_failure_contract() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();

        let reset_ready_guid = Uuid::from_u128(3);
        let mut reset_ready = upload(reset_ready_guid, &video, None);
        reset_ready.status = UplStatus::Paused;
        reset_ready.bytes_sent = 0;
        let reset_stopped_guid = Uuid::from_u128(4);
        let mut reset_stopped = upload(reset_stopped_guid, &video, None);
        reset_stopped.status = UplStatus::Paused;
        reset_stopped.bytes_sent = 1;
        reset_stopped.resumable_session_uri = Some("session".to_string());
        replace_graph(&state, Vec::new(), vec![reset_ready, reset_stopped]);

        let ready = reset_upload_status_impl(&state, reset_ready_guid).unwrap();
        assert_eq!(ready.status, UplStatus::ReadyForUpload);
        let stopped = reset_upload_status_impl(&state, reset_stopped_guid).unwrap();
        assert_eq!(stopped.status, UplStatus::Stopped);

        let invalid_guid = Uuid::from_u128(5);
        let mut invalid = upload(invalid_guid, &video, None);
        invalid.title = "a".repeat(101);
        let mut graph = state.store.graph_snapshot();
        let invalid_original = invalid.clone();
        graph.uploads_all.push(invalid);
        graph.upload_list_order.push(invalid_guid);
        state.store.replace_graph(graph);
        let error = reset_upload_status_impl(&state, invalid_guid).unwrap_err();
        assert!(
            error.contains("Upload can only be in paused state"),
            "{error}"
        );
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.upload_by_id(&invalid_guid).unwrap(),
            &invalid_original
        );

        let no_session_guid = Uuid::from_u128(6);
        let mut no_session = upload(no_session_guid, &video, None);
        no_session.status = UplStatus::Paused;
        no_session.bytes_sent = 1;
        no_session.resumable_session_uri = None;
        let mut graph = state.store.graph_snapshot();
        graph.uploads_all.push(no_session);
        graph.upload_list_order.push(no_session_guid);
        state.store.replace_graph(graph);
        // Final-review #11: the SINGLE reset has no session guard —
        // C# `UploadViewModel.cs:1021-1025` sets `Stopped` directly
        // (the bulk ribbon reset keeps its guard, pinned separately).
        let stopped_no_session = reset_upload_status_impl(&state, no_session_guid).unwrap();
        assert_eq!(stopped_no_session.status, UplStatus::Stopped);
        let graph = state.store.graph_snapshot();
        assert_eq!(
            graph.upload_by_id(&no_session_guid).unwrap().status,
            UplStatus::Stopped
        );
    }

    // Combined-patch precedence checks pinned against C#/domain interlocks.
    #[test]
    fn update_upload_visibility_and_publish_at_combined_patch_precedence() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let video = tmp.path().join("v.mkv");
        std::fs::write(&video, b"video").unwrap();
        let id = Uuid::from_u128(3);
        replace_graph(&state, Vec::new(), vec![upload(id, &video, None)]);
        let scheduled_at = NaiveDate::from_ymd_opt(2026, 12, 12)
            .unwrap()
            .and_hms_opt(10, 1, 0)
            .unwrap();

        let public_clear = update_upload_impl(
            &state,
            id,
            UploadPatch {
                visibility: Some(Visibility::Public),
                publish_at: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(public_clear.visibility, Visibility::Public);
        assert_eq!(public_clear.publish_at, None);

        let publish_wins = update_upload_impl(
            &state,
            id,
            UploadPatch {
                visibility: Some(Visibility::Public),
                publish_at: Some(Some(scheduled_at)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(publish_wins.visibility, Visibility::Private);
        assert!(publish_wins.publish_at.is_some());
        // publish_at=Some wins over non-Private visibility because set_publish_at runs last.
    }

    #[test]
    fn update_template_visibility_and_schedule_combined_patch_precedence() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let created_template = template(TEMPLATE_ID, None);
        replace_graph(&state, Vec::new(), Vec::new());
        let mut graph = state.store.graph_snapshot();
        graph.templates.push(created_template);
        state.store.replace_graph(graph);

        let enabled = update_template_impl(
            &state,
            TEMPLATE_ID,
            TemplatePatch {
                visibility: Some(Visibility::Public),
                use_publish_at_schedule: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(enabled.use_publish_at_schedule);
        assert_eq!(enabled.visibility, Visibility::Private);
        // enabling schedule runs after visibility + forces Private + creates schedule.

        let disabled = update_template_impl(
            &state,
            TEMPLATE_ID,
            TemplatePatch {
                visibility: Some(Visibility::Public),
                use_publish_at_schedule: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!disabled.use_publish_at_schedule);
        assert_eq!(disabled.visibility, Visibility::Public);
    }

    #[test]
    fn get_render_image_impl_resolves_template_banner_through_app_state() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let image_path = tmp.path().join("banner.png");
        let buffer = image::RgbImage::from_fn(2000, 1000, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 241) as u8, 10])
        });
        image::DynamicImage::ImageRgb8(buffer)
            .save_with_format(&image_path, image::ImageFormat::Png)
            .unwrap();
        let template_guid = Uuid::new_v4();
        let mut graph = state.store.graph_snapshot();
        let mut banner_template = template(template_guid, None);
        banner_template.image_file_path = Some(image_path.to_string_lossy().into_owned());
        graph.templates.push(banner_template);
        state.store.replace_graph(graph);

        let rendered = get_render_image_impl(
            &state,
            crate::image_render::ImageTarget::Entity(crate::image_render::EntityTarget {
                kind: crate::image_render::EntityKind::Template,
                guid: template_guid,
            }),
        )
        .unwrap();
        assert_eq!(rendered.mime, crate::image_render::PNG_MIME);
        assert_eq!(
            image::guess_format(&rendered.bytes).unwrap(),
            image::ImageFormat::Png
        );
        assert_eq!(
            image::load_from_memory(&rendered.bytes).unwrap().width(),
            crate::image_render::RENDER_WIDTH
        );
    }

    // --- Final-review fix wave (Item 1 thumbnails, Item 2 exit flush) ---

    fn stored_fallback_file(data: &Path, name: &str) -> (std::path::PathBuf, String) {
        let dir = data.join("FallbackThumbnailImages");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, b"fallback").unwrap();
        let text = path.to_string_lossy().into_owned();
        (path, text)
    }

    #[test]
    fn delete_upload_deletes_stored_fallback_thumbnail_when_last_reference_removed() {
        // TH-17 (single): last referencing upload deleted -> file gone.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let (fallback, fallback_string) = stored_fallback_file(&data, "fallback.png");
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let guid = Uuid::from_u128(3);
        let mut item = upload(guid, &video, None);
        item.thumbnail_file_path = Some(fallback_string);
        replace_graph(&state, vec![template(TEMPLATE_ID, None)], vec![item]);

        delete_upload_impl(&state, guid).unwrap();

        assert!(state.store.graph_snapshot().upload_by_id(&guid).is_none());
        assert!(
            !fallback.exists(),
            "TH-17: deleting last referencing upload removes stored fallback file"
        );
    }

    #[test]
    fn delete_upload_keeps_stored_fallback_thumbnail_when_template_still_references() {
        // TH-19 (single): template still references -> file survives.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let (fallback, fallback_string) = stored_fallback_file(&data, "fallback.png");
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let guid = Uuid::from_u128(3);
        let mut item = upload(guid, &video, Some(TEMPLATE_ID));
        item.thumbnail_file_path = Some(fallback_string.clone());
        let mut tmpl = template(TEMPLATE_ID, None);
        tmpl.thumbnail_fallback_file_path = Some(fallback_string);
        tmpl.upload_ids = vec![guid];
        replace_graph(&state, vec![tmpl], vec![item]);

        delete_upload_impl(&state, guid).unwrap();

        assert!(
            fallback.exists(),
            "TH-19: template reference keeps stored fallback file alive"
        );
    }

    #[test]
    fn bulk_delete_uploads_deletes_stored_fallback_thumbnail_when_last_reference_removed() {
        // TH-17 (bulk): both sharing uploads deleted (keep_last off) -> gone.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let (fallback, fallback_string) = stored_fallback_file(&data, "fallback.png");
        let video = tmp.path().join("video.mkv");
        let u1 = Uuid::from_u128(3);
        let u2 = Uuid::from_u128(4);
        let mut first = upload(u1, &video, None);
        first.thumbnail_file_path = Some(fallback_string.clone());
        let mut second = upload(u2, &video, None);
        second.thumbnail_file_path = Some(fallback_string);
        replace_graph(&state, vec![template(TEMPLATE_ID, None)], vec![first, second]);

        let removed = bulk_delete_uploads_impl(
            &state,
            BulkDeleteSpec {
                template: BulkTemplateSelector::All,
                status: BulkStatusFilter::All,
                keep_last: false,
                account_filter: None,
            },
        )
        .unwrap();

        assert_eq!(removed.len(), 2);
        assert!(
            !fallback.exists(),
            "TH-17 bulk: deleting last referencing uploads removes stored fallback file"
        );
    }

    #[test]
    fn bulk_delete_uploads_keeps_stored_fallback_thumbnail_when_another_upload_references() {
        // TH-19 (bulk): a surviving upload still references -> survives.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let (fallback, fallback_string) = stored_fallback_file(&data, "fallback.png");
        let video = tmp.path().join("video.mkv");
        let u_ready = Uuid::from_u128(3);
        let u_paused = Uuid::from_u128(4);
        let mut ready = upload(u_ready, &video, None);
        ready.thumbnail_file_path = Some(fallback_string.clone());
        let mut paused = upload(u_paused, &video, None);
        paused.status = UplStatus::Paused;
        paused.thumbnail_file_path = Some(fallback_string);
        replace_graph(&state, vec![template(TEMPLATE_ID, None)], vec![ready, paused]);

        let removed = bulk_delete_uploads_impl(
            &state,
            BulkDeleteSpec {
                template: BulkTemplateSelector::All,
                status: BulkStatusFilter::UplStatus(UplStatus::ReadyForUpload),
                keep_last: false,
                account_filter: None,
            },
        )
        .unwrap();

        assert_eq!(removed, vec![u_ready]);
        assert!(
            fallback.exists(),
            "TH-19 bulk: surviving upload reference keeps stored fallback file alive"
        );
    }

    #[test]
    fn apply_template_auto_set_thumbnail_replacement_cleans_old_only_when_unreferenced() {
        // auto_set_thumbnail replacement (via apply_template): the old
        // stored thumbnail is removed when nothing references it, kept
        // when the template's fallback field still references it.
        for referenced in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let data = tmp.path().join("data");
            let state = test_state(&data);
            let (old, old_string) = stored_fallback_file(&data, "old.png");
            let videos = tmp.path().join("videos");
            std::fs::create_dir_all(&videos).unwrap();
            let video = videos.join("clip.mkv");
            std::fs::write(&video, b"video").unwrap();
            let sibling = videos.join("clip.png");
            std::fs::write(&sibling, b"sibling").unwrap();

            let mut tmpl = template(TEMPLATE_ID, None);
            if referenced {
                tmpl.thumbnail_fallback_file_path = Some(old_string.clone());
            }
            let guid = Uuid::from_u128(3);
            let mut item = upload(guid, &video, None);
            item.thumbnail_file_path = Some(old_string);
            replace_graph(&state, vec![tmpl], vec![item]);

            let view = apply_template_to_upload_impl(&state, guid, TEMPLATE_ID, None).unwrap();

            assert_eq!(
                view.thumbnail_file_path.as_deref(),
                Some(sibling.to_string_lossy().as_ref()),
                "auto-set replaces thumbnail with the sibling candidate (referenced={referenced})"
            );
            if referenced {
                assert!(
                    old.exists(),
                    "replaced stored thumbnail kept while template fallback references it"
                );
            } else {
                assert!(
                    !old.exists(),
                    "replaced stored thumbnail removed when unreferenced"
                );
            }
        }
    }

    #[test]
    fn delete_account_deletes_its_uploads_stored_fallback_thumbnails() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let (fallback, fallback_string) = stored_fallback_file(&data, "acct-fallback.png");
        let survivor_id = Uuid::from_u128(100);
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();

        let victim_guid = Uuid::from_u128(3);
        let mut victim = upload(victim_guid, &video, None);
        victim.thumbnail_file_path = Some(fallback_string);
        let survivor_guid = Uuid::from_u128(4);
        let mut survivor_upload = upload(survivor_guid, &video, None);
        survivor_upload.youtube_account_id = survivor_id;
        let graph = ContentGraph {
            accounts: vec![
                account(),
                YoutubeAccount {
                    guid: survivor_id,
                    name: "Survivor".to_string(),
                    refresh_token: None,
                    refresh_token_custom_api_credentials: None,
                },
            ],
            playlists: Vec::new(),
            // Victim template has no image fields: only the new
            // upload-thumbnail collection can remove the fallback file.
            templates: vec![template(TEMPLATE_ID, None)],
            uploads_all: vec![victim, survivor_upload],
            upload_list_order: vec![victim_guid, survivor_guid],
        };
        state.store.replace_graph(graph);

        let result = delete_account_impl(&state, ACCOUNT_ID).unwrap();

        assert_eq!(result.removed_uploads, 1);
        assert!(
            !fallback.exists(),
            "delete_account removes its uploads' stored fallback thumbnails"
        );
        let graph = state.store.graph_snapshot();
        assert!(graph.upload_by_id(&survivor_guid).is_some());
        assert!(graph.account_by_id(&survivor_id).is_some());
    }

    #[test]
    fn flush_pending_saves_writes_scheduled_uploads_edit_without_debounce_wait() {
        // Item 2: an edit that only *scheduled* a debounced save must be
        // on disk after the exit flush, with no debounce wait.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let state = test_state(&data);
        let video = tmp.path().join("video.mkv");
        std::fs::write(&video, b"video").unwrap();
        let guid = Uuid::from_u128(3);
        replace_graph(&state, Vec::new(), vec![upload(guid, &video, None)]);

        update_upload_impl(
            &state,
            guid,
            UploadPatch {
                title: Some("Exit flush title".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        crate::flush_pending_saves(&state);

        let disk = read_json(&state.store.paths().uploads);
        assert!(
            disk.to_string().contains("Exit flush title"),
            "exit flush persisted the scheduled edit: {disk}"
        );
        assert!(
            !state.store.is_enabled(),
            "flush goes through store.stop() (drains and disables)"
        );
        // Idempotent: a second exit-flush call is a safe no-op.
        crate::flush_pending_saves(&state);
        let disk = read_json(&state.store.paths().uploads);
        assert!(disk.to_string().contains("Exit flush title"), "{disk}");
    }

    // --- Schedule overview projection (Phase 5a Task 2) ---

    use crate::dto::{ScheduleDayView, ScheduleOverviewView};

    fn ov_at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    fn ov_daily_schedule(start: NaiveDateTime, hour: u8, minute: u8) -> Schedule {
        let mut schedule = Schedule::new(ov_at(2026, 5, 1, 0, 0));
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = start;
        schedule.daily_day_frequency = 1;
        schedule.daily_default_time = ScheduleTime::from_hms(hour, minute, 0).unwrap();
        schedule.daily_has_advanced_schedule = false;
        schedule
    }

    fn ov_specific_schedule(date_time: NaiveDateTime) -> Schedule {
        let mut schedule = Schedule::new(ov_at(2026, 5, 1, 0, 0));
        schedule.schedule_frequency = ScheduleFrequency::SpecificDate;
        schedule.specific_date_date_time = date_time;
        schedule.start_date = ov_at(2026, 5, 1, 0, 0);
        schedule
    }

    fn ov_template(guid: Uuid, name: &str, account: Uuid, schedule: Option<Schedule>) -> Template {
        let mut template = template(guid, None);
        template.name = name.to_string();
        template.youtube_account_id = account;
        template.use_publish_at_schedule = schedule.is_some();
        template.publish_at_schedule = schedule;
        template
    }

    fn ov_day(overview: &ScheduleOverviewView, day: i32) -> &ScheduleDayView {
        overview
            .weeks
            .iter()
            .flat_map(|week| week.days.iter())
            .find(|cell| cell.day == Some(day))
            .expect("day cell exists")
    }

    fn ov_total_entries(overview: &ScheduleOverviewView) -> usize {
        overview
            .weeks
            .iter()
            .flat_map(|week| week.days.iter())
            .map(|cell| cell.entries.len())
            .sum()
    }

    #[test]
    fn schedule_overview_specific_date_in_month_yields_one_entry_out_of_month_none() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        replace_graph(
            &state,
            vec![
                ov_template(
                    Uuid::from_u128(101),
                    "In Month",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, 20, 14, 30))),
                ),
                ov_template(
                    Uuid::from_u128(102),
                    "Out Month",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 7, 5, 9, 0))),
                ),
            ],
            Vec::new(),
        );

        let overview = get_schedule_overview_impl(&state, None, ov_at(2026, 6, 15, 8, 0)).expect("schedule overview succeeds");

        assert_eq!(overview.month_label, "June 2026");
        let day20 = ov_day(&overview, 20);
        assert_eq!(day20.entries.len(), 1);
        assert_eq!(day20.entries[0].time, "14:30");
        assert_eq!(day20.entries[0].template_name, "In Month");
        assert_eq!(day20.entries[0].color, "#E6194B");
        // SpecificDate is taken at most once (repeated engine calls return
        // the same date), and the out-of-month template never appears.
        assert_eq!(ov_total_entries(&overview), 1);
        assert_eq!(overview.legend.len(), 1);
        assert_eq!(overview.legend[0].template_name, "In Month");
        assert_eq!(overview.legend[0].color, "#E6194B");
    }

    #[test]
    fn schedule_overview_daily_spans_month_without_gaps_or_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        replace_graph(
            &state,
            vec![
                ov_template(
                    Uuid::from_u128(201),
                    "May Daily",
                    ACCOUNT_ID,
                    Some(ov_daily_schedule(ov_at(2026, 5, 1, 0, 0), 9, 30)),
                ),
                ov_template(
                    Uuid::from_u128(202),
                    "Last Day",
                    ACCOUNT_ID,
                    Some(ov_daily_schedule(ov_at(2026, 6, 30, 0, 0), 9, 30)),
                ),
                ov_template(
                    Uuid::from_u128(203),
                    "July Daily",
                    ACCOUNT_ID,
                    Some(ov_daily_schedule(ov_at(2026, 7, 1, 0, 0), 9, 30)),
                ),
            ],
            Vec::new(),
        );

        let overview = get_schedule_overview_impl(&state, None, ov_at(2026, 6, 15, 8, 0)).expect("schedule overview succeeds");

        // May Daily covers every June day exactly once (first and last
        // included); Last Day adds only June 30; July Daily adds nothing.
        for day in 1..=29 {
            let cell = ov_day(&overview, day);
            assert_eq!(cell.entries.len(), 1, "day {day}");
            assert_eq!(cell.entries[0].template_name, "May Daily", "day {day}");
            assert_eq!(cell.entries[0].time, "09:30", "day {day}");
        }
        let day30 = ov_day(&overview, 30);
        assert_eq!(day30.entries.len(), 2);
        assert_eq!(ov_total_entries(&overview), 31);
        assert_eq!(overview.legend.len(), 2);
        assert_eq!(overview.legend[0].template_name, "May Daily");
        assert_eq!(overview.legend[0].color, "#E6194B");
        assert_eq!(overview.legend[1].template_name, "Last Day");
        assert_eq!(overview.legend[1].color, "#3CB44B");
    }

    #[test]
    fn schedule_overview_excludes_unused_or_missing_schedule_and_is_read_only() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());

        let mut disabled = ov_template(
            Uuid::from_u128(301),
            "Disabled",
            ACCOUNT_ID,
            Some(ov_daily_schedule(ov_at(2026, 5, 1, 0, 0), 9, 30)),
        );
        disabled.use_publish_at_schedule = false;
        let mut missing = ov_template(Uuid::from_u128(302), "Missing", ACCOUNT_ID, None);
        missing.use_publish_at_schedule = true;
        replace_graph(
            &state,
            vec![
                disabled,
                missing,
                ov_template(
                    Uuid::from_u128(303),
                    "Control",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, 20, 10, 0))),
                ),
            ],
            Vec::new(),
        );

        fn files_under(dir: &Path) -> Vec<std::path::PathBuf> {
            let mut out = Vec::new();
            let mut stack = vec![dir.to_path_buf()];
            while let Some(current) = stack.pop() {
                for entry in std::fs::read_dir(&current).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        out.push(path);
                    }
                }
            }
            out.sort();
            out
        }

        let graph_before = state.store.graph_snapshot();
        let files_before = files_under(tmp.path());

        let overview = get_schedule_overview_impl(&state, None, ov_at(2026, 6, 15, 8, 0)).expect("schedule overview succeeds");

        assert_eq!(ov_total_entries(&overview), 1);
        assert_eq!(overview.legend.len(), 1);
        assert_eq!(overview.legend[0].template_name, "Control");
        // Read-only: graph untouched and no file written.
        assert_eq!(state.store.graph_snapshot(), graph_before);
        assert_eq!(files_under(tmp.path()), files_before);
    }

    #[test]
    fn schedule_overview_account_filter_scopes_templates() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let other_account = Uuid::from_u128(900);
        replace_graph(
            &state,
            vec![
                ov_template(
                    Uuid::from_u128(401),
                    "Alpha",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, 20, 10, 0))),
                ),
                ov_template(
                    Uuid::from_u128(402),
                    "Beta",
                    other_account,
                    Some(ov_specific_schedule(ov_at(2026, 6, 21, 11, 0))),
                ),
            ],
            Vec::new(),
        );
        let now = ov_at(2026, 6, 15, 8, 0);

        let only_alpha = get_schedule_overview_impl(&state, Some(ACCOUNT_ID), now).expect("schedule overview succeeds");
        assert_eq!(ov_total_entries(&only_alpha), 1);
        assert_eq!(only_alpha.legend.len(), 1);
        assert_eq!(only_alpha.legend[0].template_name, "Alpha");

        let only_beta = get_schedule_overview_impl(&state, Some(other_account), now).expect("schedule overview succeeds");
        assert_eq!(ov_total_entries(&only_beta), 1);
        assert_eq!(only_beta.legend.len(), 1);
        assert_eq!(only_beta.legend[0].template_name, "Beta");
        // Palette assignment restarts per projection.
        assert_eq!(only_beta.legend[0].color, "#E6194B");

        let all = get_schedule_overview_impl(&state, None, now).expect("schedule overview succeeds");
        assert_eq!(ov_total_entries(&all), 2);
        assert_eq!(all.legend.len(), 2);
        assert_eq!(all.legend[1].template_name, "Beta");
        assert_eq!(all.legend[1].color, "#3CB44B");

        let none = get_schedule_overview_impl(&state, Some(Uuid::from_u128(999)), now).expect("schedule overview succeeds");
        assert_eq!(ov_total_entries(&none), 0);
        assert!(none.legend.is_empty());
    }

    #[test]
    fn schedule_overview_week_shape_monday_first_with_dummy_cells() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        replace_graph(&state, Vec::new(), Vec::new());

        // June 2026 starts on a Monday and has 30 days.
        let june = get_schedule_overview_impl(&state, None, ov_at(2026, 6, 15, 8, 0)).expect("schedule overview succeeds");
        assert_eq!(june.month_label, "June 2026");
        assert_eq!(june.weeks.len(), 5);
        for week in &june.weeks {
            assert_eq!(week.days.len(), 7);
        }
        let first_week_days: Vec<Option<i32>> =
            june.weeks[0].days.iter().map(|cell| cell.day).collect();
        assert_eq!(
            first_week_days,
            vec![
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                Some(6),
                Some(7)
            ]
        );
        let last_week_days: Vec<Option<i32>> =
            june.weeks[4].days.iter().map(|cell| cell.day).collect();
        assert_eq!(
            last_week_days,
            vec![Some(29), Some(30), None, None, None, None, None]
        );
        let in_month_days: Vec<i32> = june
            .weeks
            .iter()
            .flat_map(|week| week.days.iter())
            .filter_map(|cell| cell.day)
            .collect();
        assert_eq!(in_month_days, (1..=30).collect::<Vec<i32>>());

        // February 2026 starts on a Sunday (6 leading dummies) and has 28 days.
        let february = get_schedule_overview_impl(&state, None, ov_at(2026, 2, 15, 8, 0)).expect("schedule overview succeeds");
        assert_eq!(february.month_label, "February 2026");
        assert_eq!(february.weeks.len(), 5);
        let feb_first: Vec<Option<i32>> =
            february.weeks[0].days.iter().map(|cell| cell.day).collect();
        assert_eq!(feb_first, vec![None, None, None, None, None, None, Some(1)]);
        let feb_last: Vec<Option<i32>> =
            february.weeks[4].days.iter().map(|cell| cell.day).collect();
        assert_eq!(
            feb_last,
            vec![
                Some(23),
                Some(24),
                Some(25),
                Some(26),
                Some(27),
                Some(28),
                None
            ]
        );
    }

    #[test]
    fn schedule_overview_legend_only_templates_with_events_and_colors_match_chips() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        replace_graph(
            &state,
            vec![
                ov_template(
                    Uuid::from_u128(501),
                    "Zeta Daily",
                    ACCOUNT_ID,
                    Some(ov_daily_schedule(ov_at(2026, 5, 1, 0, 0), 9, 30)),
                ),
                ov_template(
                    Uuid::from_u128(502),
                    "Out Only",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 7, 5, 9, 0))),
                ),
                ov_template(
                    Uuid::from_u128(503),
                    "Alpha Specific",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, 10, 9, 30))),
                ),
                ov_template(
                    Uuid::from_u128(504),
                    "Early Specific",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, 10, 8, 15))),
                ),
            ],
            Vec::new(),
        );

        let overview = get_schedule_overview_impl(&state, None, ov_at(2026, 6, 1, 8, 0)).expect("schedule overview succeeds");

        // Legend: only templates with in-month events, in palette-assignment
        // (graph iteration) order; "Out Only" consumes no palette slot.
        let legend: Vec<(&str, &str)> = overview
            .legend
            .iter()
            .map(|entry| (entry.template_name.as_str(), entry.color.as_str()))
            .collect();
        assert_eq!(
            legend,
            vec![
                ("Zeta Daily", "#E6194B"),
                ("Alpha Specific", "#3CB44B"),
                ("Early Specific", "#FFE119"),
            ]
        );

        // Day 10 chips sorted by time, then template name on ties, with the
        // same colors as the legend.
        let day10 = ov_day(&overview, 10);
        let chips: Vec<(&str, &str, &str)> = day10
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.time.as_str(),
                    entry.template_name.as_str(),
                    entry.color.as_str(),
                )
            })
            .collect();
        assert_eq!(
            chips,
            vec![
                ("08:15", "Early Specific", "#FFE119"),
                ("09:30", "Alpha Specific", "#3CB44B"),
                ("09:30", "Zeta Daily", "#E6194B"),
            ]
        );
    }

    #[test]
    fn schedule_overview_overflow_color_is_deterministic_beyond_palette() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        let templates: Vec<Template> = (1..=23u128)
            .map(|index| {
                let day = 1 + u32::try_from(index).unwrap();
                ov_template(
                    Uuid::from_u128(index),
                    &format!("T{index:02}"),
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, day, 10, 0))),
                )
            })
            .collect();
        replace_graph(&state, templates, Vec::new());
        let now = ov_at(2026, 6, 1, 0, 0);

        let overview = get_schedule_overview_impl(&state, None, now).expect("schedule overview succeeds");

        assert_eq!(overview.legend.len(), 23);
        assert_eq!(overview.legend[0].color, "#E6194B");
        assert_eq!(overview.legend[21].color, "#000000");
        // 23rd template: deterministic FNV-1a overflow color derived from
        // its GUID (Uuid::from_u128(23)); pinned literal.
        assert_eq!(overview.legend[22].template_name, "T23");
        assert_eq!(overview.legend[22].color, "#302769");
        let day24 = ov_day(&overview, 24);
        assert_eq!(day24.entries.len(), 1);
        assert_eq!(day24.entries[0].color, "#302769");

        // Same projection again: identical result, overflow color included.
        let again = get_schedule_overview_impl(&state, None, now).expect("schedule overview succeeds");
        assert_eq!(again, overview);
    }

    #[test]
    fn schedule_overview_invalid_schedule_mid_walk_returns_error_not_partial() {
        let tmp = tempfile::tempdir().unwrap();
        let state = test_state(tmp.path());
        // Advanced daily schedule with two active day indexes, but only
        // day index 0 has a day-times entry: the June 1 slot (index 0)
        // computes, then the June 2 slot (index 1) fails mid-walk.
        let mut invalid = ov_daily_schedule(ov_at(2026, 6, 1, 0, 0), 9, 30);
        invalid.daily_has_advanced_schedule = true;
        invalid.daily_days = [true, true, false];
        invalid.daily_day_times.insert(
            0,
            [
                Some(ScheduleTime::from_hms(9, 30, 0).unwrap()),
                None,
                None,
            ],
        );
        replace_graph(
            &state,
            vec![
                ov_template(
                    Uuid::from_u128(601),
                    "Control",
                    ACCOUNT_ID,
                    Some(ov_specific_schedule(ov_at(2026, 6, 20, 10, 0))),
                ),
                ov_template(Uuid::from_u128(602), "Invalid", ACCOUNT_ID, Some(invalid)),
            ],
            Vec::new(),
        );

        let result = get_schedule_overview_impl(&state, None, ov_at(2026, 6, 15, 8, 0));

        let error = result.expect_err("invalid schedule must propagate, not render a partial month");
        assert!(
            error.contains("No daily day times found for day index 1"),
            "unexpected error: {error}"
        );
    }
}
