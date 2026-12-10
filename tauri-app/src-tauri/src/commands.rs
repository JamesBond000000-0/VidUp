//! Tauri command layer over the single shared `ContentStore`.
//!
//! All frontend-facing payloads are secret-free DTOs (`dto.rs`).
//! No refresh tokens, client secrets, or session URIs cross to the
//! frontend; `client_secret` on [`SettingsPatch`] is write-only.

use crate::AppState;
use crate::domain::enums::TraceLevel;
use crate::dto::{
    AccountView, CategoryView, CultureView, InitialState, PlaylistView, SettingsView, TemplateView,
    UploadView,
};
use chrono::NaiveDateTime;
use serde::Deserialize;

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

    // immediate serialize (C# `JsonSerializationSettings.SerializeSettings`)
    state
        .store
        .serialize_settings()
        .map_err(|error| error.to_string())?;

    // re-init tracer from the new effective settings snapshot
    let effective = state.store.settings_snapshot();
    let data_dir = state.store.paths().dir.clone();
    state.tracer.init(&effective, &data_dir);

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
        AppState {
            store,
            tracer,
            load_outcome: LoadOutcomeSummary {
                reserialize: ReserializeFlags::default(),
                backup_recovered_files: Vec::new(),
            },
            token_service: Arc::new(TokenService::new()),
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
}
