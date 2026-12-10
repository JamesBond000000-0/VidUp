//! ContentStore: the shared in-memory graph plus the synchronous,
//! locked, atomic save path (mirrors C# `JsonSerializationContent`
//! and `JsonSerializationSettings`), with the Task 8 debounced
//! saves attached via [`ContentStore::new_arc`].

use crate::domain::account::YoutubeAccount;
use crate::domain::lists::AddFilesResult;
use crate::domain::playlist::Playlist;
use crate::domain::template::Template;
use crate::domain::upload::Upload;
use crate::domain::user_settings::UserSettings;
use crate::persistence::PersistenceError;
use crate::persistence::atomic::write_text_atomic;
use crate::persistence::backup::ensure_first_write_backup;
use crate::persistence::convert::{
    playlist_to_raw, settings_to_raw, template_to_raw, upload_to_raw, youtube_account_to_raw,
};
use crate::persistence::debounce::Debouncer;
use crate::persistence::load::{load_content, load_settings};
use crate::persistence::paths::StoragePaths;
use crate::persistence::raw::account::AccountListRaw;
use crate::persistence::raw::automation::UploadResultAutomationInfo;
use crate::persistence::raw::playlist::PlaylistListRaw;
use crate::persistence::raw::progress::UploadProgressRaw;
use crate::persistence::raw::template::TemplateListRaw;
use crate::persistence::raw::upload_list::UploadListRaw;
use chrono::NaiveDateTime;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The shared in-memory content graph filled by the Task 8 loader:
/// entity pools plus the upload list's GUID order. Settings live
/// separately on [`ContentStore`] (mirroring the C# split between
/// content and settings serializers).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ContentGraph {
    pub accounts: Vec<YoutubeAccount>,
    pub playlists: Vec<Playlist>,
    pub templates: Vec<Template>,
    /// Every upload known to the graph; `uploads.json` writes the
    /// dedup-merged subset (see [`snapshot_all_uploads`]).
    pub uploads_all: Vec<Upload>,
    /// GUIDs of the upload list, in list order (`uploadlist.json`).
    pub upload_list_order: Vec<Uuid>,
}

/// Manual `Debug`: summarizes the pools and delegates to the
/// per-entity `Debug` impls, which redact tokens and session URIs,
/// so secrets never appear in a formatted graph.
impl std::fmt::Debug for ContentGraph {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentGraph")
            .field("accounts", &self.accounts)
            .field("playlists", &self.playlists)
            .field("templates", &self.templates)
            .field("uploads_all", &self.uploads_all)
            .field("upload_list_order", &self.upload_list_order)
            .finish()
    }
}

impl ContentGraph {
    pub fn account_by_id(&self, guid: &Uuid) -> Option<&YoutubeAccount> {
        self.accounts.iter().find(|account| account.guid == *guid)
    }

    pub fn playlist_by_id(&self, playlist_id: &str) -> Option<&Playlist> {
        self.playlists
            .iter()
            .find(|playlist| playlist.playlist_id == playlist_id)
    }

    pub fn template_by_id(&self, guid: &Uuid) -> Option<&Template> {
        self.templates
            .iter()
            .find(|template| template.guid == *guid)
    }

    pub fn upload_by_id(&self, guid: &Uuid) -> Option<&Upload> {
        self.uploads_all.iter().find(|upload| upload.guid == *guid)
    }

    /// The upload list as domain uploads, in upload-list order
    /// (GUIDs with no pool entry are skipped; the loader guarantees
    /// none). The domain list operations (`add_files` /
    /// `delete_uploads`) work on this list view, not on the pool.
    pub fn upload_list_uploads(&self) -> Vec<Upload> {
        self.upload_list_order
            .iter()
            .filter_map(|guid| self.upload_by_id(guid))
            .cloned()
            .collect()
    }

    /// Rebuilds the pool and the upload-list order from a mutated
    /// list view: the pool becomes the list uploads plus any pooled
    /// upload still referenced by a template (a removed Finished
    /// upload stays reachable that way, matching the C# object
    /// graph where the template keeps referencing it). Unreferenced
    /// pooled uploads are dropped, as `snapshot_all_uploads` would
    /// exclude them anyway.
    fn resync_upload_pool(&mut self, list_uploads: Vec<Upload>) {
        self.upload_list_order = list_uploads.iter().map(|upload| upload.guid).collect();
        let list_guids: HashSet<Uuid> = self.upload_list_order.iter().copied().collect();
        let referenced: HashSet<Uuid> = self
            .templates
            .iter()
            .flat_map(|template| template.upload_ids.iter().copied())
            .collect();
        let mut pool = list_uploads;
        for upload in std::mem::take(&mut self.uploads_all) {
            if referenced.contains(&upload.guid) && !list_guids.contains(&upload.guid) {
                pool.push(upload);
            }
        }
        self.uploads_all = pool;
    }

    /// Adds uploads for `files` to this graph, delegating to
    /// [`crate::domain::lists::add_files`] on the upload-list view
    /// and resyncing the pool/order afterwards. `files` are added
    /// in the given order (the caller sorts, as in C# — see the
    /// domain function's docs); `resolve_file_length` injects the
    /// on-disk lengths (no filesystem access happens here).
    pub fn add_files(
        &mut self,
        files: &[PathBuf],
        fallback_account_id: Uuid,
        resolve_file_length: &dyn Fn(&Path) -> Option<u64>,
        consider_automation_dir: bool,
        now: NaiveDateTime,
    ) -> AddFilesResult {
        let mut list = self.upload_list_uploads();
        let result = crate::domain::lists::add_files(
            &mut self.templates,
            &mut list,
            files,
            fallback_account_id,
            resolve_file_length,
            consider_automation_dir,
            now,
        );
        self.resync_upload_pool(list);
        result
    }

    /// Deletes uploads from this graph's upload list, delegating to
    /// [`crate::domain::lists::delete_uploads`] on the list view and
    /// resyncing the pool/order afterwards: removed non-Finished
    /// uploads detach from their templates and leave the pool,
    /// while removed Finished uploads stay in the pool via their
    /// template's reference (and hence in `uploads.json`).
    pub fn delete_uploads<F>(&mut self, predicate: F, keep_last_per_template: bool) -> Vec<Uuid>
    where
        F: FnMut(&Upload) -> bool,
    {
        let mut list = self.upload_list_uploads();
        let removed = crate::domain::lists::delete_uploads(
            &mut list,
            &mut self.templates,
            predicate,
            keep_last_per_template,
        );
        self.resync_upload_pool(list);
        removed
    }
}

/// The `uploads.json` snapshot: upload-list order first, then
/// template-only uploads in template order, deduplicated by GUID
/// (C# `snapshotAllUploadsWithRetry`). Pool uploads referenced by
/// neither are excluded, exactly as in C#.
pub fn snapshot_all_uploads(graph: &ContentGraph) -> Vec<Upload> {
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut merged: Vec<Upload> = Vec::new();
    let mut push = |guid: &Uuid, merged: &mut Vec<Upload>| {
        if seen.insert(*guid) {
            if let Some(upload) = graph.upload_by_id(guid) {
                merged.push(upload.clone());
            }
        }
    };
    for guid in &graph.upload_list_order {
        push(guid, &mut merged);
    }
    for template in &graph.templates {
        for guid in &template.upload_ids {
            push(guid, &mut merged);
        }
    }
    merged
}

struct WriteState {
    open_writes: usize,
}

/// Completion state of the once-per-store first-write backup.
/// Losing callers wait on the store's `first_write_backup_done`
/// condvar while the state is `InProgress`, so no write can
/// overwrite a data file before the winner's backup copy of it
/// has finished.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstWriteBackupState {
    NotStarted,
    InProgress,
    Done,
}

/// RAII completion guard for the backup winner: marks the state
/// `Done` on drop (normal completion or panic unwind), so waiters
/// are always released and never hang on a failed backup thread.
struct FirstWriteBackupGuard<'a> {
    store: &'a ContentStore,
}

impl Drop for FirstWriteBackupGuard<'_> {
    fn drop(&mut self) {
        let mut state = lock_unpoisoned(&self.store.first_write_backup);
        if *state == FirstWriteBackupState::InProgress {
            *state = FirstWriteBackupState::Done;
            self.store.first_write_backup_done.notify_all();
        }
    }
}

/// RAII write counter guard: dropping it ends the write (the Rust
/// equivalent of C#'s `finally { EndWrite(); }`, BUG-01).
pub struct WriteGuard<'a> {
    store: &'a ContentStore,
}

impl Drop for WriteGuard<'_> {
    fn drop(&mut self) {
        self.store.end_write();
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Builds one debouncer callback: upgrades the weak store reference
/// and runs the synchronous serialize, ignoring its result
/// (mirrors the C# debounced-save catch-and-trace swallow; errors
/// surface only to direct synchronous callers).
fn debounce_callback(
    target: Arc<Mutex<Option<Weak<ContentStore>>>>,
    all_uploads: bool,
) -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(move || {
        let weak = lock_unpoisoned(&target).clone();
        if let Some(store) = weak.and_then(|weak| weak.upgrade()) {
            let _ = if all_uploads {
                store.serialize_all_uploads()
            } else {
                store.serialize_template_list()
            };
        }
    })
}

/// Owns the storage paths, the in-memory graph and settings, one
/// lock per persisted file, and the enabled/open-write counters
/// that mirror `JsonSerializationContent`/`JsonSerializationSettings`.
///
/// Dropping the store does **not** flush pending debounced saves
/// (the debouncer's `Drop` shuts its worker down without flushing);
/// call [`stop`](Self::stop) to flush before shutdown.
pub struct ContentStore {
    paths: StoragePaths,
    graph: Mutex<ContentGraph>,
    settings: Mutex<UserSettings>,
    all_uploads_lock: Mutex<()>,
    upload_list_lock: Mutex<()>,
    template_list_lock: Mutex<()>,
    playlist_list_lock: Mutex<()>,
    account_list_lock: Mutex<()>,
    upload_progress_lock: Mutex<()>,
    settings_lock: Mutex<()>,
    upload_result_lock: Mutex<()>,
    enabled: AtomicBool,
    write_state: Mutex<WriteState>,
    write_done: Condvar,
    debouncer: Mutex<Option<Arc<Debouncer>>>,
    debouncer_target: Arc<Mutex<Option<Weak<ContentStore>>>>,
    first_write_backup: Mutex<FirstWriteBackupState>,
    first_write_backup_done: Condvar,
}

impl ContentStore {
    /// Creates an empty store (default graph/settings) without a
    /// debouncer attached. This is safe but synchronous:
    /// [`schedule_all_uploads`](Self::schedule_all_uploads) /
    /// [`schedule_template_list`](Self::schedule_template_list) fall
    /// back to the synchronous serializers (see their docs), so no
    /// save is ever silently lost. Use [`new_arc`](Self::new_arc) /
    /// [`attach_debouncer`](Self::attach_debouncer) for the
    /// coalesced, debounced path.
    ///
    /// Production wiring must use [`open`](Self::open), or
    /// explicitly load then [`replace_graph`](Self::replace_graph) /
    /// [`set_settings`](Self::set_settings) before the first write.
    /// The first write of any kind automatically runs the
    /// first-write backup of existing data files (see
    /// `ensure_first_write_backup_once`).
    pub fn new(paths: StoragePaths) -> Self {
        Self {
            paths,
            graph: Mutex::new(ContentGraph::default()),
            settings: Mutex::new(UserSettings::default()),
            all_uploads_lock: Mutex::new(()),
            upload_list_lock: Mutex::new(()),
            template_list_lock: Mutex::new(()),
            playlist_list_lock: Mutex::new(()),
            account_list_lock: Mutex::new(()),
            upload_progress_lock: Mutex::new(()),
            settings_lock: Mutex::new(()),
            upload_result_lock: Mutex::new(()),
            enabled: AtomicBool::new(true),
            write_state: Mutex::new(WriteState { open_writes: 0 }),
            write_done: Condvar::new(),
            debouncer: Mutex::new(None),
            debouncer_target: Arc::new(Mutex::new(None)),
            first_write_backup: Mutex::new(FirstWriteBackupState::NotStarted),
            first_write_backup_done: Condvar::new(),
        }
    }

    /// Bundled production wiring: loads content and settings from
    /// `dir` via the Task 8 loaders, installs them, and enables the
    /// store. Equivalent to `new` + load + `replace_graph` +
    /// `set_settings` + enable. The returned store has no debouncer
    /// attached (wrap in `Arc` and call
    /// [`attach_debouncer`](Self::attach_debouncer), or use
    /// [`new_arc`](Self::new_arc) after loading, for debounced
    /// saves); unattached `schedule_*` calls still save
    /// synchronously. The first write auto-backs-up existing files.
    pub fn open(dir: &Path) -> Self {
        let store = Self::new(StoragePaths::from_dir(dir.to_path_buf()));
        let outcome = load_content(dir);
        store.replace_graph(outcome.graph);
        store.set_settings(load_settings(dir));
        store.enabled.store(true, Ordering::SeqCst);
        store
    }

    /// Runs the first-write backup of existing data files lazily,
    /// exactly once per store, before the first write of any kind.
    /// Concurrent first writers synchronize on completion: exactly
    /// one (the winner) runs the backup copy while the others wait
    /// until it finishes, so no caller can overwrite a data file
    /// before its pre-write content has been copied. This function
    /// is called before any per-file/graph lock is taken (see the
    /// `serialize_*` paths), and the backup mutex is never held
    /// across the copy, so waiting here cannot invert lock order
    /// with the graph locks.
    ///
    /// A failure of the backup itself never blocks the save: the
    /// attempt is recorded as done (including on winner panic, via
    /// [`FirstWriteBackupGuard`]) and every write proceeds
    /// (documented tradeoff — a lost backup must not lose the
    /// user's edit).
    fn ensure_first_write_backup_once(&self) {
        let mut state = lock_unpoisoned(&self.first_write_backup);
        loop {
            match *state {
                FirstWriteBackupState::Done => return,
                FirstWriteBackupState::InProgress => {
                    state = self
                        .first_write_backup_done
                        .wait(state)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                FirstWriteBackupState::NotStarted => {
                    *state = FirstWriteBackupState::InProgress;
                    break;
                }
            }
        }
        drop(state);

        // Winner: run the copy without holding the mutex so losers
        // can reach the condvar wait (they release it while
        // waiting). The guard marks Done on drop, including panic.
        let _guard = FirstWriteBackupGuard { store: self };
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let _ = ensure_first_write_backup(&self.paths.dir, &stamp);
    }

    /// Clones the attached debouncer `Arc`, if any. The store lock
    /// is dropped before any call into the debouncer (deadlock
    /// fix: a flush callback waits for the graph lock, while an
    /// edit thread holding the graph may call `schedule_*`).
    fn debouncer_arc(&self) -> Option<Arc<Debouncer>> {
        lock_unpoisoned(&self.debouncer).clone()
    }

    /// Creates the store inside an `Arc` with the debouncer attached
    /// (the debouncer callbacks hold only a `Weak` back-reference,
    /// so the store can still be dropped normally). This is the
    /// debounced path; a plain [`new`](Self::new) store falls back
    /// to synchronous saves from its `schedule_*` methods.
    /// Production wiring must still load state explicitly (see
    /// [`open`](Self::open) / [`new`](Self::new) docs) — this
    /// constructor only attaches the debouncer to an empty store;
    /// the first write auto-backs-up existing files.
    pub fn new_arc(paths: StoragePaths) -> Arc<Self> {
        let store = Arc::new(Self::new(paths));
        store.attach_debouncer();
        store
    }

    /// Attaches the trailing debouncer (all-uploads/template-list)
    /// whose callbacks run this store's synchronous saves. Safe to
    /// call repeatedly; only the first call creates the debouncer.
    pub fn attach_debouncer(self: &Arc<Self>) {
        *lock_unpoisoned(&self.debouncer_target) = Some(Arc::downgrade(self));
        let mut debouncer = lock_unpoisoned(&self.debouncer);
        if debouncer.is_none() {
            let on_all = debounce_callback(self.debouncer_target.clone(), true);
            let on_templates = debounce_callback(self.debouncer_target.clone(), false);
            *debouncer = Some(Arc::new(Debouncer::new(on_all, on_templates)));
        }
    }

    /// Schedules a trailing (250 ms) all-uploads save. No-op when
    /// serialization is disabled. When no debouncer is attached
    /// (a plain [`new`](Self::new) store), falls back to the
    /// synchronous [`serialize_all_uploads`](Self::serialize_all_uploads)
    /// instead of silently dropping the save; like the debounced
    /// callback, the fallback discards the result (this method
    /// returns `()`, matching the C# debounced-save swallow —
    /// errors surface only to direct synchronous callers).
    pub fn schedule_all_uploads(&self) {
        if !self.is_enabled() {
            return;
        }
        // Clone the Arc and drop the store lock before calling in.
        if let Some(debouncer) = self.debouncer_arc() {
            debouncer.schedule_all_uploads();
            return;
        }
        let _ = self.serialize_all_uploads();
    }

    /// Schedules a trailing (250 ms) template-list save. No-op when
    /// serialization is disabled. Unattached fallback and error
    /// handling match [`schedule_all_uploads`](Self::schedule_all_uploads):
    /// the synchronous [`serialize_template_list`](Self::serialize_template_list)
    /// runs immediately and its result is discarded.
    pub fn schedule_template_list(&self) {
        if !self.is_enabled() {
            return;
        }
        if let Some(debouncer) = self.debouncer_arc() {
            debouncer.schedule_template_list();
            return;
        }
        let _ = self.serialize_template_list();
    }

    /// Runs any pending debounced saves synchronously. Called from
    /// [`stop`](Self::stop) so a scheduled save is never lost.
    /// When no debouncer is attached this is a no-op, which is
    /// safe: in that state `schedule_*` already wrote synchronously,
    /// so nothing is ever pending.
    pub fn flush_pending(&self) {
        if let Some(debouncer) = self.debouncer_arc() {
            debouncer.flush_pending();
        }
    }

    /// Alias using the C# flush name.
    pub fn flush_pending_serializations(&self) {
        self.flush_pending();
    }

    pub fn paths(&self) -> &StoragePaths {
        &self.paths
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Registers an open write so [`stop`](Self::stop) can wait for
    /// it. Returns `None` when serialization is disabled (callers
    /// then skip the write silently, as in C#).
    pub fn begin_write(&self) -> Option<WriteGuard<'_>> {
        if !self.enabled.load(Ordering::SeqCst) {
            return None;
        }
        let mut state = lock_unpoisoned(&self.write_state);
        if !self.enabled.load(Ordering::SeqCst) {
            return None;
        }
        state.open_writes += 1;
        drop(state);
        Some(WriteGuard { store: self })
    }

    fn end_write(&self) {
        let mut state = lock_unpoisoned(&self.write_state);
        state.open_writes = state.open_writes.saturating_sub(1);
        self.write_done.notify_all();
    }

    /// Disables serialization and waits up to 10 seconds for open
    /// writes to finish (the `CountdownEvent` equivalent). Returns
    /// `true` when drained. Idempotent.
    pub fn stop(&self) -> bool {
        // Flush pending debounced saves while serialization is
        // still enabled (C# StopSerialization order): the
        // debouncer's stop flushes, then disables its thread.
        if let Some(debouncer) = self.debouncer_arc() {
            debouncer.stop();
        }
        self.enabled.store(false, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut state = lock_unpoisoned(&self.write_state);
        while state.open_writes > 0 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let (guard, _timeout) = self
                .write_done
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = guard;
        }
        true
    }

    /// Replaces the whole graph (Task 8 loader installs its result).
    pub fn replace_graph(&self, graph: ContentGraph) {
        *lock_unpoisoned(&self.graph) = graph;
    }

    /// Clones the current graph snapshot.
    pub fn graph_snapshot(&self) -> ContentGraph {
        lock_unpoisoned(&self.graph).clone()
    }

    /// Runs `f` with the graph locked.
    ///
    /// The closure must only mutate and return: never call
    /// `serialize_*` or `schedule_*` inside it (those need the
    /// graph lock themselves). Mutate, return, then save.
    pub fn with_graph_mut<R>(&self, f: impl FnOnce(&mut ContentGraph) -> R) -> R {
        f(&mut lock_unpoisoned(&self.graph))
    }

    pub fn set_settings(&self, settings: UserSettings) {
        *lock_unpoisoned(&self.settings) = settings;
    }

    pub fn settings_snapshot(&self) -> UserSettings {
        lock_unpoisoned(&self.settings).clone()
    }

    /// Serialize to a pretty JSON string, retrying up to 5 times at
    /// 20 ms intervals **only** on serialize errors (C# H-3; with
    /// cloned snapshots this is belt-and-braces).
    fn serialize_with_retry<T: serde::Serialize>(value: &T) -> Result<String, PersistenceError> {
        let mut last_error: Option<serde_json::Error> = None;
        for attempt in 0..5 {
            match serde_json::to_string_pretty(value) {
                Ok(text) => return Ok(text),
                Err(error) => {
                    last_error = Some(error);
                    if attempt < 4 {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            }
        }
        Err(last_error.expect("retry loop runs at least once").into())
    }

    /// Writes `uploads.json`: snapshot (dedup merge), serialize and
    /// write all inside the per-file lock (BUG-13 ordering).
    pub fn serialize_all_uploads(&self) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.all_uploads_lock);
        let graph = self.graph_snapshot();
        let raw: Vec<_> = snapshot_all_uploads(&graph)
            .iter()
            .map(upload_to_raw)
            .collect();
        let content = Self::serialize_with_retry(&raw)?;
        write_text_atomic(&self.paths.uploads, &content)
    }

    pub fn serialize_upload_list(&self) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.upload_list_lock);
        let order = lock_unpoisoned(&self.graph).upload_list_order.clone();
        let raw = UploadListRaw {
            uploads: Some(order),
        };
        let content = Self::serialize_with_retry(&raw)?;
        write_text_atomic(&self.paths.upload_list, &content)
    }

    pub fn serialize_template_list(&self) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.template_list_lock);
        let templates = lock_unpoisoned(&self.graph).templates.clone();
        let raw = TemplateListRaw {
            templates: Some(templates.iter().map(template_to_raw).collect()),
        };
        let content = Self::serialize_with_retry(&raw)?;
        write_text_atomic(&self.paths.template_list, &content)
    }

    pub fn serialize_playlist_list(&self) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.playlist_list_lock);
        let playlists = lock_unpoisoned(&self.graph).playlists.clone();
        let raw = PlaylistListRaw {
            playlists: Some(playlists.iter().map(playlist_to_raw).collect()),
        };
        let content = Self::serialize_with_retry(&raw)?;
        write_text_atomic(&self.paths.playlist_list, &content)
    }

    pub fn serialize_youtube_account_list(&self) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.account_list_lock);
        let accounts = lock_unpoisoned(&self.graph).accounts.clone();
        let raw = AccountListRaw {
            youtube_accounts: Some(accounts.iter().map(youtube_account_to_raw).collect()),
        };
        let content = Self::serialize_with_retry(&raw)?;
        write_text_atomic(&self.paths.account_list, &content)
    }

    pub fn serialize_upload_progress(
        &self,
        progress: &UploadProgressRaw,
    ) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.upload_progress_lock);
        let content = Self::serialize_with_retry(progress)?;
        write_text_atomic(&self.paths.upload_progress, &content)
    }

    pub fn serialize_settings(&self) -> Result<(), PersistenceError> {
        let Some(_guard) = self.begin_write() else {
            return Ok(());
        };
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.settings_lock);
        let raw = settings_to_raw(&self.settings_snapshot());
        let content = Self::serialize_with_retry(&raw)?;
        write_text_atomic(&self.paths.settings, &content)
    }

    /// Writes an upload-result automation file under the data dir
    /// (C# `JsonSerializationUploadResultAutomationInfo`): a
    /// dedicated lock and one atomic write; like the C# class it
    /// has no enabled/counter gate.
    pub fn write_upload_result(
        &self,
        file_name: &str,
        info: &UploadResultAutomationInfo,
    ) -> Result<(), PersistenceError> {
        // Single normal path component only: no separators, `..`,
        // absolute/rooted, or empty names may escape the data dir.
        let path = Path::new(file_name);
        let mut components = path.components();
        let valid = matches!(components.next(), Some(std::path::Component::Normal(_)))
            && components.next().is_none()
            && !file_name.contains('/')
            && !file_name.contains('\\');
        if !valid {
            return Err(PersistenceError::InvalidInput(format!(
                "upload result file name {file_name:?} must be a single file name"
            )));
        }
        self.ensure_first_write_backup_once();
        let _lock = lock_unpoisoned(&self.upload_result_lock);
        let content = Self::serialize_with_retry(info)?;
        write_text_atomic(&self.paths.dir.join(file_name), &content)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{UplStatus, Visibility};
    use crate::persistence::raw::automation::UploadResultAutomationInfo;
    use crate::persistence::raw::playlist::PlaylistListRaw;
    use crate::persistence::raw::progress::UploadProgressRaw;
    use crate::persistence::raw::settings::SettingsRaw;
    use crate::persistence::raw::template::TemplateListRaw;
    use crate::persistence::raw::upload::AllUploadsRaw;
    use crate::persistence::raw::upload_list::UploadListRaw;
    use chrono::NaiveDate;
    use std::collections::BTreeMap;
    use uuid::Uuid;

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }
    fn stamp() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }
    const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const T1: &str = "61ed37cf-2e7c-4f98-8348-9b469a76fc66";
    const U1: &str = "11111111-2222-3333-4444-555555555555";
    const U2: &str = "22222222-3333-4444-5555-666666666666";
    const U3: &str = "33333333-4444-5555-6666-777777777777";
    const U4: &str = "44444444-5555-6666-7777-888888888888";

    fn upload(guid: &str) -> Upload {
        Upload {
            guid: uid(guid),
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: format!(r"C:\Videos\{guid}.mkv"),
            thumbnail_file_path: None,
            playlist_id: None,
            template_id: None,
            status: UplStatus::ReadyForUpload,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title: "t".to_string(),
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
            youtube_account_id: uid(ACCT),
        }
    }

    fn template(guid: &str, upload_ids: Vec<Uuid>) -> Template {
        Template {
            guid: uid(guid),
            created: stamp(),
            last_modified: stamp(),
            name: "T".to_string(),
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
            playlist_id: None,
            use_publish_at_schedule: false,
            publish_at_schedule: None,
            set_playlist_after_publication: false,
            video_language: None,
            description_language: None,
            category_id: None,
            youtube_account_id: uid(ACCT),
            enable_automation: false,
            automation_settings: None,
        }
    }

    fn fixture_graph() -> ContentGraph {
        ContentGraph {
            accounts: vec![crate::domain::YoutubeAccount {
                guid: uid(ACCT),
                name: "DefaultAccount".to_string(),
                refresh_token: None,
                refresh_token_custom_api_credentials: None,
            }],
            playlists: vec![crate::domain::Playlist {
                playlist_id: "FirstPlaylistId".to_string(),
                title: "First Playlist".to_string(),
                created: stamp(),
                last_modified: stamp(),
                not_exists_on_youtube: false,
                youtube_account_id: uid(ACCT),
            }],
            // Pool order deliberately differs from output order.
            uploads_all: vec![upload(U1), upload(U2), upload(U3), upload(U4)],
            templates: vec![template(T1, vec![uid(U3), uid(U1)])],
            upload_list_order: vec![uid(U2), uid(U1)],
        }
    }

    fn store_with(graph: ContentGraph) -> (tempfile::TempDir, ContentStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ContentStore::new(StoragePaths::from_dir(dir.path().to_path_buf()));
        store.replace_graph(graph);
        (dir, store)
    }

    #[test]
    fn dedup_merge_order_is_upload_list_first_then_template_only() {
        let graph = fixture_graph();
        let merged = snapshot_all_uploads(&graph)
            .iter()
            .map(|upload| upload.guid)
            .collect::<Vec<_>>();
        assert_eq!(merged, vec![uid(U2), uid(U1), uid(U3)]);
        // U4 is in neither the upload list nor any template: excluded.

        // Lookup helpers by id.
        assert_eq!(graph.template_by_id(&uid(T1)).unwrap().name, "T");
        assert_eq!(graph.upload_by_id(&uid(U4)).unwrap().guid, uid(U4));
        assert_eq!(
            graph.account_by_id(&uid(ACCT)).unwrap().name,
            "DefaultAccount"
        );
        assert_eq!(
            graph.playlist_by_id("FirstPlaylistId").unwrap().title,
            "First Playlist"
        );
        assert!(
            graph
                .upload_by_id(&uid("99999999-8888-7777-6666-555555555555"))
                .is_none()
        );
    }

    #[test]
    fn serialize_all_uploads_and_upload_list_write_merged_order() {
        let (_dir, store) = store_with(fixture_graph());
        store.serialize_all_uploads().unwrap();
        store.serialize_upload_list().unwrap();

        let uploads_text = std::fs::read_to_string(&store.paths().uploads).unwrap();
        let uploads: AllUploadsRaw = serde_json::from_str(&uploads_text).unwrap();
        let guids: Vec<String> = uploads
            .iter()
            .map(|upload| upload.guid.to_string())
            .collect();
        assert_eq!(guids, vec![U2, U1, U3]);

        let list_text = std::fs::read_to_string(&store.paths().upload_list).unwrap();
        let list: UploadListRaw = serde_json::from_str(&list_text).unwrap();
        assert_eq!(list.uploads, Some(vec![uid(U2), uid(U1)]));

        // Template references in the written uploads point at T1 for
        // the template-owned entries and stay as stored in the graph.
        let value: serde_json::Value = serde_json::from_str(&uploads_text).unwrap();
        assert_eq!(value[1]["guid"], U1);
    }

    #[test]
    fn serialize_template_playlist_account_settings_and_progress() {
        let (dir, store) = store_with(fixture_graph());
        store.serialize_template_list().unwrap();
        store.serialize_playlist_list().unwrap();
        store.serialize_youtube_account_list().unwrap();

        let templates: TemplateListRaw = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("templatelist.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(templates.templates.unwrap().len(), 1);

        let playlists: PlaylistListRaw = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("playlistlist.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            playlists.playlists.unwrap()[0].playlist_id,
            "FirstPlaylistId"
        );

        let accounts: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("accountlist.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(accounts["youtubeAccounts"][0]["guid"], ACCT);

        let mut settings = UserSettings::default();
        settings.client_id = Some("cid".to_string());
        store.set_settings(settings);
        store.serialize_settings().unwrap();
        let written: SettingsRaw = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("settings.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(written.client_id.as_deref(), Some("cid"));

        store
            .serialize_upload_progress(&UploadProgressRaw {
                upload_guid: uid(U1),
                bytes_sent: 99,
            })
            .unwrap();
        let progress: UploadProgressRaw = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("uploadprogress.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(progress.upload_guid, uid(U1));
        assert_eq!(progress.bytes_sent, 99);
    }

    #[test]
    fn write_upload_result_writes_file_and_omits_null_template_name() {
        let (dir, store) = store_with(ContentGraph::default());
        let info = UploadResultAutomationInfo {
            template_name: None,
            uploaded_files: BTreeMap::from([("a.mkv".to_string(), "id1".to_string())]),
        };
        store
            .write_upload_result("after-upload.json", &info)
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("after-upload.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({"uploadedFiles": {"a.mkv": "id1"}})
        );
    }

    #[test]
    fn unattached_store_schedule_falls_back_to_synchronous_serialize() {
        // Regression (Task 8 fix round 1): a plain `new()` store has
        // no debouncer attached; `schedule_*` must write immediately
        // via the synchronous serializers instead of silently
        // dropping the save (no sleep, no flush involved).
        let (_dir, store) = store_with(fixture_graph());
        assert!(!store.paths().uploads.exists());

        store.schedule_all_uploads();
        let uploads_text = std::fs::read_to_string(&store.paths().uploads)
            .expect("schedule_all_uploads writes synchronously when unattached");
        let uploads: AllUploadsRaw = serde_json::from_str(&uploads_text).unwrap();
        let guids: Vec<String> = uploads
            .iter()
            .map(|upload| upload.guid.to_string())
            .collect();
        assert_eq!(guids, vec![U2, U1, U3]);

        store.schedule_template_list();
        let templates: TemplateListRaw =
            serde_json::from_str(&std::fs::read_to_string(&store.paths().template_list).unwrap())
                .unwrap();
        assert_eq!(templates.templates.unwrap().len(), 1);
    }

    #[test]
    fn stopped_store_skips_serializes_as_ok_noop() {
        let (_dir, store) = store_with(fixture_graph());
        assert!(store.is_enabled());
        assert!(store.stop());
        assert!(!store.is_enabled());
        // Idempotent second stop drains immediately.
        assert!(store.stop());

        store.serialize_all_uploads().unwrap();
        store.serialize_template_list().unwrap();
        assert!(!store.paths().uploads.exists());
        assert!(!store.paths().template_list.exists());
    }

    #[test]
    fn stop_waits_for_open_write_then_drains() {
        let (_dir, store) = store_with(fixture_graph());
        let store = std::sync::Arc::new(store);
        let guard = store.begin_write().expect("enabled store begins a write");

        let (tx, rx) = std::sync::mpsc::channel();
        let stopper = {
            let store = store.clone();
            std::thread::spawn(move || {
                let drained = store.stop();
                let _ = tx.send(drained);
            })
        };
        // stop() must block while the write is open (10s timeout in
        // the implementation; we release the guard well before).
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300))
                .is_err()
        );
        drop(guard);
        assert!(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap());
        stopper.join().unwrap();
        assert!(store.begin_write().is_none());
    }

    #[test]
    fn stop_flush_under_held_graph_with_schedule_inside_graph_does_not_deadlock() {
        // Regression: stop()'s flush runs serialize_* (waits for the
        // graph lock) while an edit thread holding the graph via
        // with_graph_mut calls schedule_*. Pre-fix both waited on
        // each other's locks (store debouncer lock vs graph lock).
        let (_dir, store) = store_with(fixture_graph());
        let store = std::sync::Arc::new(store);
        store.attach_debouncer();
        store.schedule_all_uploads(); // pending, so stop flushes it

        let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
        let (proceed_tx, proceed_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let (scheduled_tx, scheduled_rx) = std::sync::mpsc::channel::<()>();
        let holder = {
            let store = store.clone();
            std::thread::spawn(move || {
                store.with_graph_mut(|_| {
                    let _ = held_tx.send(());
                    let _ = proceed_rx.recv();
                    store.schedule_all_uploads();
                    let _ = scheduled_tx.send(());
                    let _ = release_rx.recv();
                });
            })
        };
        held_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("holder acquired the graph");

        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<bool>();
        let stopper = {
            let store = store.clone();
            std::thread::spawn(move || {
                let _ = stop_tx.send(store.stop());
            })
        };
        assert!(
            stop_rx.recv_timeout(Duration::from_millis(500)).is_err(),
            "stop blocks flushing while the graph is held"
        );
        let _ = proceed_tx.send(());
        scheduled_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("schedule_* inside the graph lock must not deadlock with stop");
        let _ = release_tx.send(());
        assert!(
            stop_rx.recv_timeout(Duration::from_secs(10)).unwrap(),
            "stop completes after the graph is released"
        );
        holder.join().unwrap();
        stopper.join().unwrap();
    }

    #[test]
    fn open_loads_content_and_settings_and_first_write_auto_backs_up() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("VidUp");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(
            data.join("accountlist.json"),
            format!(r#"{{"youtubeAccounts":[{{"guid":"{ACCT}","name":"OLD"}}]}}"#),
        )
        .unwrap();
        std::fs::write(
            data.join("settings.json"),
            r#"{"networkPackageSizeInBytes": 123}"#,
        )
        .unwrap();

        let store = ContentStore::open(&data);
        assert!(store.is_enabled());
        assert_eq!(store.graph_snapshot().accounts[0].name, "OLD");
        assert_eq!(store.settings_snapshot().network_package_size_in_bytes, 123);

        store.serialize_youtube_account_list().unwrap();
        assert!(data.join(".vidup-tauri-backup-done").exists());
        let backups: Vec<PathBuf> = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("VidUp.backup-"))
            })
            .collect();
        assert_eq!(backups.len(), 1, "exactly one backup dir: {backups:?}");
        assert!(
            std::fs::read_to_string(backups[0].join("accountlist.json"))
                .unwrap()
                .contains("OLD"),
            "backup captured the pre-existing file before overwrite"
        );
        // A second write does not back up again.
        store.serialize_youtube_account_list().unwrap();
        let backups_after: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("VidUp.backup-")
            })
            .collect();
        assert_eq!(backups_after.len(), 1);
    }

    #[test]
    fn concurrent_first_writes_backup_captures_pre_write_content() {
        // Regression (Phase 1 final-review residual): the loser of
        // the first-write backup race must not overwrite its target
        // file until the winner's backup copy has finished, or the
        // backup captures post-write content and the pre-write data
        // is lost.
        //
        // Construction (stress, not a forced-interleaving hook):
        // `uploadprogress.json` is the last of the seven known files
        // in backup copy order, so making the six files copied
        // before it large widens the winner's copy window to tens of
        // milliseconds, while a loser's atomic write of the small
        // progress JSON takes ~1 ms. Four threads released at one
        // barrier all call `serialize_upload_progress` on a fresh
        // store; pre-fix the losers proceed straight to the write
        // and at least one lands inside that window, so the backup
        // copy of `uploadprogress.json` holds post-write JSON
        // instead of `PRE_WRITE`. The invariant is asserted on
        // every iteration; post-fix it holds by construction
        // because losers wait for backup completion.
        const ITERATIONS: usize = 20;
        const EARLY_FILE_BYTES: usize = 8 * 1024 * 1024;
        const PRE_WRITE: &str = "PRE-WRITE-SENTINEL-upload-progress";
        const EARLY_FILES: [&str; 6] = [
            "settings.json",
            "accountlist.json",
            "playlistlist.json",
            "templatelist.json",
            "uploads.json",
            "uploadlist.json",
        ];
        for iteration in 0..ITERATIONS {
            let tmp = tempfile::tempdir().unwrap();
            let data = tmp.path().join("VidUp");
            std::fs::create_dir(&data).unwrap();
            for (index, name) in EARLY_FILES.iter().enumerate() {
                let filler = vec![b'A' + index as u8; EARLY_FILE_BYTES];
                std::fs::write(data.join(name), filler).unwrap();
            }
            std::fs::write(data.join("uploadprogress.json"), PRE_WRITE).unwrap();

            let store =
                std::sync::Arc::new(ContentStore::new(StoragePaths::from_dir(data.clone())));
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
            let mut handles = Vec::new();
            for thread_index in 0..4i64 {
                let store = store.clone();
                let barrier = barrier.clone();
                handles.push(std::thread::spawn(move || {
                    barrier.wait();
                    store
                        .serialize_upload_progress(&UploadProgressRaw {
                            upload_guid: uid(U1),
                            bytes_sent: 100 + thread_index,
                        })
                        .unwrap();
                }));
            }
            for handle in handles {
                handle.join().unwrap();
            }

            let backups: Vec<PathBuf> = std::fs::read_dir(tmp.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("VidUp.backup-"))
                })
                .collect();
            assert_eq!(
                backups.len(),
                1,
                "iteration {iteration}: exactly one backup dir: {backups:?}"
            );
            let backed_up =
                std::fs::read_to_string(backups[0].join("uploadprogress.json")).unwrap();
            assert_eq!(
                backed_up, PRE_WRITE,
                "iteration {iteration}: backup must capture pre-write content, \
                 not a loser's post-write content"
            );
        }
    }

    #[test]
    fn write_upload_result_rejects_non_single_component_names() {
        let (dir, store) = store_with(ContentGraph::default());
        let info = UploadResultAutomationInfo {
            template_name: None,
            uploaded_files: BTreeMap::new(),
        };
        let absolute = std::env::temp_dir()
            .join("evil.json")
            .to_string_lossy()
            .into_owned();
        for bad in [
            "../evil.json",
            "a/b.json",
            "a\\b.json",
            absolute.as_str(),
            "",
        ] {
            let result = store.write_upload_result(bad, &info);
            assert!(
                matches!(result, Err(PersistenceError::InvalidInput(_))),
                "{bad:?} must be rejected, got {result:?}"
            );
        }
        store.write_upload_result("ok-result.json", &info).unwrap();
        assert!(dir.path().join("ok-result.json").exists());
    }

    #[test]
    fn content_graph_debug_redacts_account_and_upload_secrets() {
        let mut graph = fixture_graph();
        graph.accounts[0].refresh_token = Some("SENTINEL_GRAPH_TOKEN".to_string());
        graph.uploads_all[0].resumable_session_uri =
            Some("https://example.invalid/SENTINEL_GRAPH_URI".to_string());
        let debug = format!("{graph:?}");
        assert!(!debug.contains("SENTINEL_GRAPH_TOKEN"), "{debug}");
        assert!(!debug.contains("SENTINEL_GRAPH_URI"), "{debug}");
    }

    #[test]
    fn graph_add_files_appends_to_list_order_pool_and_template() {
        use std::path::PathBuf;

        let mut graph = ContentGraph::default();
        let mut tmpl = template(T1, Vec::new());
        tmpl.root_folder_path = Some(r"C:\Root".to_string());
        graph.templates = vec![tmpl];

        let result = graph.add_files(
            &[PathBuf::from(r"C:\Root\clip.mkv")],
            uid("99999999-8888-7777-6666-555555555555"),
            &|_| None,
            false,
            stamp(),
        );
        assert!(result.template_auto_added);
        assert_eq!(graph.upload_list_order.len(), 1);
        assert_eq!(graph.uploads_all.len(), 1);
        assert_eq!(graph.upload_list_order, vec![graph.uploads_all[0].guid]);
        assert_eq!(graph.templates[0].upload_ids, graph.upload_list_order);
        assert_eq!(graph.uploads_all[0].template_id, Some(uid(T1)));
        assert_eq!(graph.upload_list_uploads(), graph.uploads_all);
    }

    #[test]
    fn graph_delete_finished_retains_pool_via_template_ready_drops() {
        // Consistent graph: finished + ready uploads of T1, plus a
        // template-less ready upload; all three in the upload list.
        let mut finished = upload(U1);
        finished.status = UplStatus::Finished;
        finished.template_id = Some(uid(T1));
        let mut ready_templated = upload(U2);
        ready_templated.template_id = Some(uid(T1));
        let plain = upload(U3);
        let mut graph = ContentGraph {
            templates: vec![template(T1, vec![uid(U1), uid(U2)])],
            uploads_all: vec![finished, ready_templated, plain],
            upload_list_order: vec![uid(U1), uid(U2), uid(U3)],
            ..ContentGraph::default()
        };

        // Removing the Finished upload: it leaves the list/order but
        // stays in the pool (and template) so uploads.json keeps it.
        let removed = graph.delete_uploads(|u| u.status == UplStatus::Finished, false);
        assert_eq!(removed, vec![uid(U1)]);
        assert_eq!(graph.upload_list_order, vec![uid(U2), uid(U3)]);
        assert_eq!(
            graph.templates[0].upload_ids,
            vec![uid(U1), uid(U2)],
            "finished upload retained in its template"
        );
        let pool_guids: Vec<Uuid> = graph.uploads_all.iter().map(|u| u.guid).collect();
        assert_eq!(pool_guids, vec![uid(U2), uid(U3), uid(U1)]);
        assert_eq!(
            snapshot_all_uploads(&graph)
                .iter()
                .map(|u| u.guid)
                .collect::<Vec<_>>(),
            vec![uid(U2), uid(U3), uid(U1)]
        );

        // Removing the Ready upload: it detaches from the template
        // and leaves the pool entirely.
        let removed = graph.delete_uploads(|u| u.guid == uid(U2), false);
        assert_eq!(removed, vec![uid(U2)]);
        assert_eq!(graph.upload_list_order, vec![uid(U3)]);
        assert_eq!(graph.templates[0].upload_ids, vec![uid(U1)]);
        let pool_guids: Vec<Uuid> = graph.uploads_all.iter().map(|u| u.guid).collect();
        assert_eq!(pool_guids, vec![uid(U3), uid(U1)]);
    }
}
