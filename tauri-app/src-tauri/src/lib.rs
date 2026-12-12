pub mod automation;
pub mod commands;
pub mod cultures;
pub mod domain;
pub mod dto;
pub mod image_render;
pub mod os_windows;
pub mod persistence;
pub mod tracer;
pub mod watcher;
pub mod youtube;

use crate::persistence::load::{ReserializeFlags, load_content, load_settings};
use crate::persistence::paths::{StoragePaths, documents_data_dir, resolve_folder_suffix};
use crate::persistence::save::ContentStore;
use crate::tracer::Tracer;
use crate::youtube::{AuthService, TokenService, UploadRunner};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use tauri::Manager;
use uuid::Uuid;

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
/// instance. `auth` + `runner` are single-instance Task 5 services.
pub struct AppState {
    pub store: Arc<ContentStore>,
    pub tracer: Arc<Tracer>,
    pub load_outcome: LoadOutcomeSummary,
    pub token_service: Arc<TokenService>,
    /// Rendered banner cache shared by `get_render_image` calls.
    pub image_cache: crate::image_render::ImageCache,
    /// Single shared interactive OAuth service.
    pub auth: Arc<AuthService>,
    /// Single shared sequential upload runner.
    pub runner: Arc<UploadRunner>,
    /// Single shared automation-hook executor (Phase 6b):
    /// production `CommandSpawner`, serialized and spaced. Tests
    /// substitute a recording/no-op spawner at construction sites.
    pub automation_executor: Arc<crate::automation::AutomationExecutor>,
    /// Session finished-upload records shared by the upload
    /// decorator sink, the session sink and the final-hook callback.
    pub automation_session_state: Arc<commands::AutomationSessionState>,
    /// Per-account cancellation tokens for pending `sign_in` flows.
    pub sign_in_cancel: Mutex<HashMap<Uuid, tokio_util::sync::CancellationToken>>,
    /// Command-layer upload-session claim; acquired synchronously by
    /// `start_uploads`, released exactly once when the spawned session
    /// ends or unwinds. Independent backstop remains in `UploadRunner`.
    pub session_claim: Arc<AtomicBool>,
    /// Re-entry guard for the manual `run_auto_set_playlists` command
    /// (C# `autoSettingPlaylists` flag): held for the whole run.
    pub auto_set_running: Arc<AtomicBool>,
    /// Wakeup signal for the auto-playlist scheduler: fired by
    /// `update_settings` when the effective `auto_set_playlists` value
    /// changes, and by `AutoSetRunGuard` drop when a run completes.
    pub auto_set_notify: Arc<tokio::sync::Notify>,
    /// Cancellation token for the scheduler task (wired to window
    /// close in Phase 6a Task 4).
    pub auto_set_cancel: tokio_util::sync::CancellationToken,
    /// Non-persistent session default for the frontend resume toggle.
    /// `start_uploads(resume_uploads)` overrides it per run. Seeded
    /// from C# `UploadRibbonViewModel.resumeUploads = true`.
    pub resume_uploads: AtomicBool,
    /// Session-only post-upload action selection (C# parity: never
    /// persisted). Set by `set_post_upload_action`; defaults to
    /// `None`, mirroring the frontend's initial state.
    pub post_upload_action: Mutex<crate::dto::PostUploadAction>,
    /// Session-only postpone toggle for the post-upload action
    /// (default `false`, mirroring the frontend).
    pub postpone_post_upload_action: AtomicBool,
    /// Slot holding the pending post-upload task's cancellation token
    /// (Task 3 registers it while the session claim is held).
    /// Toggling postpone off cancels the token and clears the slot.
    pub pending_post_upload: Mutex<Option<tokio_util::sync::CancellationToken>>,
    /// Folder-watcher manager (Phase 6d): `None` when the platform
    /// watcher could not be created at startup (traced in setup) or
    /// in tests; template commands resync it after successful
    /// mutations and the consumer loop matches intake paths
    /// against it. Owned here so teardown can stop it.
    pub watcher: Option<Arc<crate::watcher::WatcherManager>>,
    /// Cancellation token for the folder-watch consumer task;
    /// cancelled at window close after the watcher stops.
    pub watcher_cancel: tokio_util::sync::CancellationToken,
    /// Monotonic upload-session generation counter: bumped by the
    /// command layer at each new-session start, captured at
    /// post-upload registration, compared in tail reset / cleanup.
    pub session_generation: AtomicU64,
}

impl AppState {
    /// Flushes pending debounced saves and stops the store
    /// (final-review Important 2: the 250 ms trailing window must
    /// not lose edits on exit). `ContentStore::stop` flushes the
    /// debouncer first, then drains open writes; both the debouncer
    /// and the store stop are idempotent, so a second call (close
    /// handler plus any exit hook) is a safe no-op.
    pub fn flush_pending_saves(&self) {
        let _ = self.store.stop();
    }
}

/// Flushes pending debounced saves on `state` (see
/// [`AppState::flush_pending_saves`]); used by the window-close
/// handler in [`run`].
pub fn flush_pending_saves(state: &AppState) {
    state.flush_pending_saves();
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

            // Phase 6b startup cleanup (C# parity): stale automation
            // payload files from a previous run. Best-effort inside;
            // never blocks startup.
            crate::automation::delete_automation_info_files(&dir);

            let tracer = Arc::new(Tracer::new());
            tracer.init(&store.settings_snapshot(), &dir);

            reserialize_repaired_files(&store, &summary.reserialize, &tracer);

            // Task 5 single instances. Throttle starts UNLIMITED (0),
            // independently of persisted settings; session speed changes
            // are applied live and never written back to settings.
            let token_service = Arc::new(TokenService::new());
            let auth = Arc::new(AuthService::new());
            // Phase 6b: one shared executor (production spawner) and
            // one shared session-record state; the runner's sink is
            // the automation decorator over the Tauri emit sink.
            let automation_executor = Arc::new(crate::automation::AutomationExecutor::new(
                Arc::new(crate::automation::CommandSpawner),
            ));
            let automation_session_state = Arc::new(commands::AutomationSessionState::new());
            let upload_sink: Arc<dyn crate::youtube::UploadEventSink> =
                Arc::new(commands::AutomationHookSink::new(
                    Arc::new(commands::TauriUploadEventSink(app.handle().clone())),
                    store.clone(),
                    tracer.clone(),
                    automation_executor.clone(),
                    automation_session_state.clone(),
                ));
            let throttle = Arc::new(crate::youtube::Throttle::new(Arc::new(AtomicU64::new(0))));
            let runner = Arc::new(UploadRunner::new(
                store.clone(),
                token_service.clone(),
                throttle,
                upload_sink,
            ));

            // Phase 6d folder watcher: channels -> manager ->
            // managed state -> consumer task. A manager creation
            // failure is traced and leaves `watcher: None` (the app
            // still starts; no consumer is spawned). The backend
            // owns the senders; the receivers move to the consumer.
            let (intake_tx, intake_rx) =
                tokio::sync::mpsc::unbounded_channel::<PathBuf>();
            let (resync_tx, resync_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
            let watcher_cancel = tokio_util::sync::CancellationToken::new();
            let watcher_manager: Option<Arc<crate::watcher::WatcherManager>> =
                match crate::watcher::WatcherManager::new(intake_tx, resync_tx) {
                    Ok(manager) => Some(Arc::new(manager)),
                    Err(error) => {
                        tracer.trace(&format!("folder watcher unavailable: {error}"));
                        None
                    }
                };

            let auto_set_running = Arc::new(AtomicBool::new(false));
            let auto_set_notify = Arc::new(tokio::sync::Notify::new());
            let auto_set_cancel = tokio_util::sync::CancellationToken::new();
            app.manage(AppState {
                store: store.clone(),
                tracer: tracer.clone(),
                load_outcome: summary.clone(),
                token_service: token_service.clone(),
                image_cache: crate::image_render::new_image_cache(),
                auth: auth.clone(),
                runner: runner.clone(),
                automation_executor: automation_executor.clone(),
                automation_session_state: automation_session_state.clone(),
                sign_in_cancel: Mutex::new(HashMap::new()),
                session_claim: Arc::new(AtomicBool::new(false)),
                auto_set_running: auto_set_running.clone(),
                resume_uploads: AtomicBool::new(true),
                post_upload_action: Mutex::new(crate::dto::PostUploadAction::None),
                postpone_post_upload_action: AtomicBool::new(false),
                pending_post_upload: Mutex::new(None),
                session_generation: AtomicU64::new(0),
                auto_set_notify: auto_set_notify.clone(),
                auto_set_cancel: auto_set_cancel.clone(),
                watcher: watcher_manager.clone(),
                watcher_cancel: watcher_cancel.clone(),
            });

            // Phase 6a auto-playlist scheduler (12h timer, design §4.3):
            // spawned non-blocking after manage. It owns a second
            // `AppState` view sharing the live Arcs (`store`,
            // `token_service`, `auto_set_running`, notify/cancel) — the
            // auto-set path reads only those; the remaining fields are
            // inert stand-ins never touched by a run. The shared
            // `auto_set_running` flag keeps scheduler/manual exclusion.
            let scheduler_state = Arc::new(AppState {
                store,
                tracer,
                load_outcome: summary,
                token_service,
                image_cache: crate::image_render::new_image_cache(),
                auth,
                runner,
                automation_executor,
                automation_session_state,
                sign_in_cancel: Mutex::new(HashMap::new()),
                session_claim: Arc::new(AtomicBool::new(false)),
                auto_set_running,
                resume_uploads: AtomicBool::new(true),
                post_upload_action: Mutex::new(crate::dto::PostUploadAction::None),
                postpone_post_upload_action: AtomicBool::new(false),
                pending_post_upload: Mutex::new(None),
                session_generation: AtomicU64::new(0),
                auto_set_notify,
                auto_set_cancel,
                watcher: None,
                watcher_cancel: tokio_util::sync::CancellationToken::new(),
            });
            tauri::async_runtime::spawn(commands::run_auto_set_playlist_scheduler(
                app.handle().clone(),
                scheduler_state,
            ));

            // Folder-watch consumer (Phase 6d): spawned with an
            // AppHandle clone and reads the managed state on every
            // operation (never a shadow copy). The initial resync
            // builds the watch set from the loaded graph templates;
            // its failure is traced only.
            if watcher_manager.is_some() {
                tauri::async_runtime::spawn(commands::run_watch_consumer(
                    app.handle().clone(),
                    intake_rx,
                    resync_rx,
                    watcher_cancel.clone(),
                ));
                let state = app.state::<AppState>();
                commands::resync_watcher_from_graph(state.inner());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                if let Some(state) = window.app_handle().try_state::<AppState>() {
                    // Phase 6a teardown order (design §4.4): stop the
                    // auto-playlist scheduler timer first, then flush
                    // pending debounced saves synchronously BEFORE exit
                    // proceeds. The sleep-inhibition owner is
                    // session-scoped RAII; process exit reclaims its
                    // thread, so it needs no addition here.
                    state.inner().auto_set_cancel.cancel();
                    // Phase 6d: stop the folder watcher and cancel
                    // the consumer task before the flush (design
                    // §4.3 order: timer -> watcher -> flush).
                    if let Some(manager) = state.inner().watcher.as_ref() {
                        manager.stop();
                    }
                    state.inner().watcher_cancel.cancel();
                    flush_pending_saves(state.inner());
                }
                // Deliberately no `prevent_default()`: the close
                // continues right after the flush.
            }
        })
        .invoke_handler(tauri::generate_handler![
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
            commands::get_schedule_overview,
            commands::update_playlist_title,
            commands::delete_playlist,
            commands::fetch_youtube_playlists,
            commands::add_playlists,
            commands::create_youtube_playlist,
            commands::get_render_image,
            commands::sign_in,
            commands::cancel_sign_in,
            commands::sign_out,
            commands::create_account,
            commands::update_account_name,
            commands::delete_account,
            commands::run_auto_set_playlists,
            commands::start_uploads,
            commands::stop_uploads,
            commands::set_max_upload_kbps,
            commands::set_resume_uploads,
            commands::set_post_upload_action,
            commands::set_postpone_post_upload_action,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
