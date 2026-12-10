pub mod commands;
pub mod cultures;
pub mod domain;
pub mod dto;
pub mod image_render;
pub mod os_windows;
pub mod persistence;
pub mod tracer;
pub mod youtube;

use crate::persistence::load::{ReserializeFlags, load_content, load_settings};
use crate::persistence::paths::{StoragePaths, documents_data_dir, resolve_folder_suffix};
use crate::persistence::save::ContentStore;
use crate::tracer::Tracer;
use crate::youtube::TokenService;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Manager;

/// Retained outcome of the startup content load, surfaced to the
/// frontend by `get_initial_state` (Task 2): which files the
/// loader repaired (already re-serialized during setup, mirroring
/// `MainWindowViewModel.reSerialize`) and which files were
/// recovered from their `.bak` copies (the frontend shows a
/// "restored from backup" notice, as the C# app does).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LoadOutcomeSummary {
    pub reserialize: ReserializeFlags,
    pub backup_recovered_files: Vec<String>,
}

/// Managed application state. Exactly one `ContentStore` exists;
/// the debouncer is attached once by `ContentStore::new_arc`.
/// `token_service`: the single shared `TokenService`
/// (`youtube::token_cache`); `update_settings` clears its cache on
/// credential changes; Task 5 reuses this `Arc`, never a second
/// instance. `AuthService`/`UploadRunner` singletons arrive in
/// Task 5.
pub struct AppState {
    pub store: Arc<ContentStore>,
    pub tracer: Arc<Tracer>,
    pub load_outcome: LoadOutcomeSummary,
    pub token_service: Arc<TokenService>,
    /// Rendered banner cache shared by `get_render_image` calls.
    pub image_cache: crate::image_render::ImageCache,
}

/// Resolves the data directory the C# way: `appsettings.json`
/// folder suffix next to the executable (or the env override),
/// then `Documents\VidUp{suffix}`.
fn resolve_data_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|parent| parent.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    documents_data_dir(&resolve_folder_suffix(&exe_dir))
}

/// Writes back the files the loader flagged for repair, in the
/// exact order of `MainWindowViewModel.reSerialize` (C#):
/// all uploads, upload list, template list, playlist list,
/// YouTube account list. Failures are traced and swallowed —
/// startup must not fail because a repair write did.
fn reserialize_repaired_files(store: &ContentStore, flags: &ReserializeFlags, tracer: &Tracer) {
    let write = |label: &str, result: Result<(), crate::persistence::PersistenceError>| {
        if let Err(error) = result {
            tracer.trace(&format!("startup re-serialize of {label} failed: {error}"));
        }
    };
    if flags.all_uploads {
        write("uploads.json", store.serialize_all_uploads());
    }
    if flags.upload_list {
        write("uploadlist.json", store.serialize_upload_list());
    }
    if flags.template_list {
        write("templatelist.json", store.serialize_template_list());
    }
    if flags.playlist_list {
        write("playlistlist.json", store.serialize_playlist_list());
    }
    if flags.youtube_account_list {
        write("accountlist.json", store.serialize_youtube_account_list());
    }
}

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
// Scaffold demo kept registered (and still called by the template
// App.tsx) until Task 6 replaces the frontend shell.
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = resolve_data_dir();
            let _ = std::fs::create_dir_all(&dir);

            // Retain the load outcome (ContentStore::open would
            // discard it): the graph goes into the single store,
            // and the summary is kept for `get_initial_state`.
            let outcome = load_content(&dir);
            let settings = load_settings(&dir);
            let summary = LoadOutcomeSummary {
                reserialize: outcome.reserialize,
                backup_recovered_files: outcome.backup_recovered_files.clone(),
            };

            // new_arc attaches the debouncer exactly once.
            let store = ContentStore::new_arc(StoragePaths::from_dir(dir.clone()));
            store.replace_graph(outcome.graph);
            store.set_settings(settings);

            let tracer = Arc::new(Tracer::new());
            tracer.init(&store.settings_snapshot(), &dir);

            reserialize_repaired_files(&store, &summary.reserialize, &tracer);

            app.manage(AppState {
                store,
                tracer,
                load_outcome: summary,
                token_service: Arc::new(TokenService::new()),
                image_cache: crate::image_render::new_image_cache(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            commands::get_initial_state,
            commands::get_settings,
            commands::update_settings,
            commands::get_categories,
            commands::get_cultures,
            commands::update_upload,
            commands::apply_template_to_upload,
            commands::reset_upload_to_template,
            commands::set_upload_status,
            commands::reset_upload_status,
            commands::delete_upload,
            commands::reorder_uploads,
            commands::add_files,
            commands::bulk_delete_uploads,
            commands::bulk_reset_status,
            commands::bulk_reset_attributes,
            commands::recalculate_publish_at,
            commands::create_template,
            commands::update_template,
            commands::copy_template,
            commands::delete_template,
            commands::set_template_account,
            commands::set_template_image,
            commands::get_template_finished_uploads,
            commands::update_playlist_title,
            commands::delete_playlist,
            commands::fetch_youtube_playlists,
            commands::add_playlists,
            commands::get_render_image,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
