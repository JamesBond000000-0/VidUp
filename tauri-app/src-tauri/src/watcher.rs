//! Folder-watcher manager and pure matching logic (Phase 6d, design
//! §§4.1–4.2). Derives the desired watch set from templates (mirroring
//! C# `MainWindowViewModel.setFileSystemWatchersForAutomation`),
//! diffs it against the live entry table on `resync`, and maps
//! `notify` events to intake paths. The consumer loop that drains
//! the intake queue is Task 2; this module only produces the queue
//! entries and the resync signal.

use crate::domain::enums::TemplateMode;
use crate::domain::template::Template;
use notify::event::{CreateKind, ModifyKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

/// One template's subscription to a watched folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSubscriber {
    pub template_guid: Uuid,
    /// Raw `AutomationSettings.file_filter` string (may be empty);
    /// evaluated per file by [`file_filter_matches`].
    pub file_filter: String,
}

/// One watched folder with the templates subscribed to it. `folder`
/// is absolutize-normalized (see [`absolutize`]); never canonicalized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEntry {
    pub folder: PathBuf,
    pub recursive: bool,
    pub subscribers: Vec<WatchSubscriber>,
}

/// Absolutize-only path normalization (`std::path::absolute`): makes
/// the path absolute against the current directory without resolving
/// symlinks/junctions or touching the filesystem. Deliberately no
/// canonicalize (design §4.1: `\\?\` prefixes and junction spellings
/// would diverge from the stored path strings that `lists.rs`
/// matching compares case-sensitively). Falls back to the input path
/// unchanged if absolutization fails.
fn absolutize(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// Derives the desired watch entries from `templates` (C#
/// `setFileSystemWatchersForAutomation` gate and folder selection):
///
/// - gate: `enable_automation` and a present automation settings
///   object with `add_new_files_automatically`;
/// - a non-blank deviating folder is watched **non-recursively**
///   (any template mode), but only when `exists` holds for it;
/// - otherwise a FolderBased template watches its root folder
///   **recursively**, again only when `exists` holds;
/// - FileNameBased templates without a deviating folder watch
///   nothing.
///
/// Folder keys are absolutize-normalized and the `exists` predicate
/// receives the normalized path. Templates landing on the same
/// folder merge into one entry (subscribers in template order;
/// `recursive` is the OR of the merged contributions — recursive
/// wins). Entry order follows first occurrence in `templates`.
pub fn desired_watch_entries(
    templates: &[Template],
    exists: impl Fn(&Path) -> bool,
) -> Vec<WatchEntry> {
    let mut entries: Vec<WatchEntry> = Vec::new();
    for template in templates {
        if !template.enable_automation {
            continue;
        }
        let Some(settings) = template.automation_settings.as_ref() else {
            continue;
        };
        if !settings.add_new_files_automatically {
            continue;
        }
        let deviating = settings
            .deviating_folder_path
            .as_deref()
            .filter(|folder| !is_blank(folder));
        let (raw_folder, recursive) = match deviating {
            Some(folder) => (folder, false),
            None => {
                if template.template_mode != TemplateMode::FolderBased {
                    continue;
                }
                match template
                    .root_folder_path
                    .as_deref()
                    .filter(|root| !is_blank(root))
                {
                    Some(root) => (root, true),
                    None => continue,
                }
            }
        };
        let folder = absolutize(Path::new(raw_folder));
        if !exists(&folder) {
            continue;
        }
        let subscriber = WatchSubscriber {
            template_guid: template.guid,
            file_filter: settings.file_filter.clone().unwrap_or_default(),
        };
        match entries.iter_mut().find(|entry| entry.folder == folder) {
            Some(entry) => {
                entry.recursive |= recursive;
                entry.subscribers.push(subscriber);
            }
            None => entries.push(WatchEntry {
                folder,
                recursive,
                subscribers: vec![subscriber],
            }),
        }
    }
    entries
}

/// Whether `path` is covered by `entry`: recursively watched entries
/// cover any proper descendant (direct children included);
/// non-recursive entries cover direct children only. Both sides are
/// absolutize-normalized before comparison (component-wise,
/// case-sensitive, like `lists.rs` `paths_equal`); `entry.folder` is
/// expected to already be normalized (see [`desired_watch_entries`])
/// but is normalized here again for safety.
pub fn entry_matches(entry: &WatchEntry, path: &Path) -> bool {
    let folder = absolutize(&entry.folder);
    let candidate = absolutize(path);
    if entry.recursive {
        candidate != folder && candidate.starts_with(&folder)
    } else {
        candidate.parent() == Some(folder.as_path())
    }
}

/// C# `FileSystemWatcher.Filter` replacement (design §4.1): split
/// `filter` on `,`, trim each segment, drop empty segments; if no
/// segment remains (empty filter) everything matches. Otherwise a
/// segment matches when it wildcard-matches `file_name`: `*` matches
/// any sequence (including empty), `?` exactly one character, all
/// other characters are literal. Comparison lowercases both sides
/// with Unicode `to_lowercase` (documented choice; ASCII case is
/// the practical input space).
pub fn file_filter_matches(filter: &str, file_name: &str) -> bool {
    let patterns: Vec<String> = filter
        .split(',')
        .map(|segment| segment.trim().to_lowercase())
        .filter(|segment| !segment.is_empty())
        .collect();
    if patterns.is_empty() {
        return true;
    }
    let name: Vec<char> = file_name.to_lowercase().chars().collect();
    patterns
        .iter()
        .any(|pattern| wildcard_match(&pattern.chars().collect::<Vec<_>>(), &name))
}

/// Wildcard match over characters: `*` matches any sequence
/// (including empty), `?` exactly one character, everything else is
/// literal. Classic greedy scan with single-star backtracking.
fn wildcard_match(pattern: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (usize::MAX, 0usize);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star_p = p;
            star_t = t;
            p += 1;
        } else if star_p != usize::MAX {
            p = star_p + 1;
            star_t += 1;
            t = star_t;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Maps a `notify` event to intake paths (design §4.2): file
/// creations and rename destinations entering a watched folder are
/// intake; everything else is ignored. Precisely:
///
/// - `Create(File)` and `Create(Any)` → all event paths. `Any` is
///   required on Windows: notify's Windows backend maps
///   `FILE_ACTION_ADDED` to `Create(CreateKind::Any)` for files and
///   folders alike (it cannot distinguish them; `CreateKind::File`
///   is only emitted by the inotify/kqueue/fsevent backends), so
///   accepting only `File` would drop every direct file creation
///   there. Folder creations therefore also pass this mapping —
///   dropping non-files is the consumer's job (Task 2);
/// - `Modify(Name(To))` and `Modify(Name(Any))` → all event paths
///   (the destination side);
/// - everything else → empty, including `Create(Folder/Other)`,
///   `Modify(Data/Metadata/Any/Other)`, `Modify(Name(From/Both/Other))`
///   (`Both` never occurs on the Windows backend, which emits
///   separate From/To events), `Remove(_)`, `Access(_)`,
///   `EventKind::Any` and `EventKind::Other`.
pub fn intake_paths(event: &Event) -> Vec<PathBuf> {
    match event.kind {
        EventKind::Create(CreateKind::File | CreateKind::Any) => event.paths.clone(),
        EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Any)) => {
            event.paths.clone()
        }
        _ => Vec::new(),
    }
}

/// Backend seam between the manager and a concrete watcher
/// implementation. `watch`/`unwatch` errors are plain strings: the
/// manager reports the first error of a resync and never records a
/// folder as watched when `watch` failed (see [`WatcherManager::resync`]).
pub trait WatchBackend: Send {
    fn watch(&mut self, path: &Path, recursive: bool) -> Result<(), String>;
    fn unwatch(&mut self, path: &Path) -> Result<(), String>;
}

/// Production [`WatchBackend`] over a single
/// `notify::RecommendedWatcher` (design §4.1 subscription model).
///
/// The event callback forwards intake paths (see
/// [`intake_paths`]) into the intake queue; backend error events and
/// rescan-flagged events additionally signal the resync channel so
/// the consumer (Task 2) can rebuild the watch set. Both sends are
/// non-blocking: the channels are unbounded, so `send` returns
/// immediately (it only fails when the receiver is gone, which is
/// deliberately ignored).
pub struct NotifyBackend {
    watcher: RecommendedWatcher,
}

impl NotifyBackend {
    pub fn new(
        intake_tx: UnboundedSender<PathBuf>,
        resync_tx: UnboundedSender<()>,
    ) -> Result<Self, String> {
        let watcher =
            notify::recommended_watcher(move |result: Result<Event, notify::Error>| match result {
                Ok(event) => {
                    if event.need_rescan() {
                        let _ = resync_tx.send(());
                    }
                    for path in intake_paths(&event) {
                        let _ = intake_tx.send(path);
                    }
                }
                Err(_error) => {
                    let _ = resync_tx.send(());
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self { watcher })
    }
}

impl WatchBackend for NotifyBackend {
    fn watch(&mut self, path: &Path, recursive: bool) -> Result<(), String> {
        let mode = if recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        self.watcher.watch(path, mode).map_err(|e| e.to_string())
    }

    fn unwatch(&mut self, path: &Path) -> Result<(), String> {
        self.watcher.unwatch(path).map_err(|e| e.to_string())
    }
}

/// Poison-recovering lock (codebase idiom, cf. `commands.rs`
/// `lock_unpoisoned`): a panic while holding the manager lock must
/// not poison it forever — backend calls run under the lock, so an
/// `unwrap()` here would make every later resync/match panic,
/// breaking the trace-only resync contract. On the unpoisoned path
/// this is exactly `lock().unwrap()`.
fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Owns the live watch entry table plus the backend, behind a
/// `Mutex` (Send + Sync). The backend callback (production:
/// [`NotifyBackend`]) writes intake paths into the channel given to
/// [`WatcherManager::new`]; the resync channel carries `()` signals
/// for backend errors. This manager itself only consumes those
/// channels indirectly: the consumer loop (Task 2) receives intake
/// paths and resync signals and calls [`WatcherManager::resync`].
pub struct WatcherManager {
    state: Mutex<ManagerState>,
}

struct ManagerState {
    /// `None` after [`WatcherManager::stop`] (backend dropped).
    backend: Option<Box<dyn WatchBackend>>,
    entries: Vec<WatchEntry>,
    stopped: bool,
}

impl WatcherManager {
    /// Production constructor: creates a [`NotifyBackend`] whose
    /// callback forwards intake paths to `intake_tx` and resync
    /// signals to `resync_tx`. Fails only when the platform watcher
    /// cannot be created.
    pub fn new(
        intake_tx: UnboundedSender<PathBuf>,
        resync_tx: UnboundedSender<()>,
    ) -> Result<Self, String> {
        let backend = NotifyBackend::new(intake_tx, resync_tx)?;
        Ok(Self::new_with_backend(Box::new(backend)))
    }

    /// Test constructor: injects a [`WatchBackend`] (e.g. a recording
    /// fake). The manager state starts empty and not stopped.
    pub fn new_with_backend(backend: Box<dyn WatchBackend>) -> Self {
        Self {
            state: Mutex::new(ManagerState {
                backend: Some(backend),
                entries: Vec::new(),
                stopped: false,
            }),
        }
    }

    /// Rebuilds the watch set so the backend watches exactly the
    /// folders desired by `templates`, using `Path::exists` for the
    /// existence gate. See [`WatcherManager::resync_with_exists`]
    /// for the diff/error semantics.
    pub fn resync(&self, templates: &[Template]) -> Result<(), String> {
        self.resync_with_exists(templates, |path| path.exists())
    }

    /// Core resync with an injectable existence predicate (the
    /// production path is [`WatcherManager::resync`]).
    ///
    /// Diffs the desired entries (see [`desired_watch_entries`])
    /// against the current table): folders only in the table are
    /// unwatched, folders only in the desired set are watched,
    /// folders present in both with a changed `recursive` flag are
    /// unwatched and re-watched, and folders present in both with
    /// only subscriber changes update the table without any
    /// backend call. Removals run first, then recursive changes,
    /// then additions; processing continues past individual backend
    /// errors and the first error encountered is returned.
    ///
    /// Partial-failure semantics (pinned by tests): the table never
    /// claims a watch the backend did not confirm — a failed
    /// `watch` leaves the folder out of the table (retried as an
    /// addition by the next resync), and a failed recursive-change
    /// re-watch drops the folder from the table. The one exception
    /// is a failed *removal*: the entry is retained with empty
    /// subscribers (nothing matches it any more) purely so the next
    /// resync retries the `unwatch`.
    ///
    /// After [`WatcherManager::stop`] this is a no-op returning
    /// `Ok(())` (documented choice: teardown races with template
    /// edits during shutdown must not surface as errors).
    pub fn resync_with_exists(
        &self,
        templates: &[Template],
        exists: impl Fn(&Path) -> bool,
    ) -> Result<(), String> {
        let desired = desired_watch_entries(templates, &exists);
        let mut state = lock_unpoisoned(&self.state);
        if state.stopped {
            return Ok(());
        }
        let ManagerState {
            backend, entries, ..
        } = &mut *state;
        let backend: &mut dyn WatchBackend = backend
            .as_mut()
            .expect("backend present unless stopped")
            .as_mut();

        let mut first_error: Option<String> = None;
        let mut note_error = |error: String| {
            if first_error.is_none() {
                first_error = Some(error);
            }
        };

        // Pass 1 — removals: folders no longer desired. A failed
        // unwatch retains the entry with empty subscribers so the
        // next resync retries it; nothing matches through it.
        let mut retained: Vec<WatchEntry> = Vec::new();
        for current in entries.iter() {
            if desired.iter().any(|d| d.folder == current.folder) {
                continue;
            }
            match backend.unwatch(&current.folder) {
                Ok(()) => {}
                Err(error) => {
                    note_error(error);
                    retained.push(WatchEntry {
                        subscribers: Vec::new(),
                        ..current.clone()
                    });
                }
            }
        }

        // Pass 2 — folders in both: identical/subscriber-only
        // changes take the desired entry without backend calls; a
        // recursive-flag change unwatches and re-watches, and any
        // failure drops the folder from the table (see doc comment).
        let mut kept: Vec<WatchEntry> = Vec::new();
        for current in entries.iter() {
            let Some(desired_entry) = desired.iter().find(|d| d.folder == current.folder) else {
                continue;
            };
            if desired_entry.recursive == current.recursive {
                kept.push(desired_entry.clone());
            } else {
                match backend.unwatch(&current.folder) {
                    Ok(()) => match backend.watch(&desired_entry.folder, desired_entry.recursive) {
                        Ok(()) => kept.push(desired_entry.clone()),
                        Err(error) => note_error(error),
                    },
                    Err(error) => note_error(error),
                }
            }
        }

        // Pass 3 — additions: desired folders not currently
        // watched. A failed watch is not recorded (retried next
        // resync as an addition).
        for desired_entry in desired.iter() {
            if entries.iter().any(|c| c.folder == desired_entry.folder) {
                continue;
            }
            match backend.watch(&desired_entry.folder, desired_entry.recursive) {
                Ok(()) => kept.push(desired_entry.clone()),
                Err(error) => note_error(error),
            }
        }

        retained.extend(kept);
        *entries = retained;
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Template GUIDs subscribed to `path`: entries covering `path`
    /// (see [`entry_matches`]; the candidate is absolutized first)
    /// whose subscriber filter matches the file name. GUIDs are
    /// deduplicated, first occurrence wins. Returns empty after
    /// [`WatcherManager::stop`].
    pub fn matching_subscribers(&self, path: &Path) -> Vec<Uuid> {
        let state = lock_unpoisoned(&self.state);
        if state.stopped {
            return Vec::new();
        }
        let candidate = absolutize(path);
        let Some(file_name) = candidate
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            return Vec::new();
        };
        let mut result: Vec<Uuid> = Vec::new();
        for entry in &state.entries {
            if !entry_matches(entry, &candidate) {
                continue;
            }
            for subscriber in &entry.subscribers {
                if file_filter_matches(&subscriber.file_filter, &file_name)
                    && !result.contains(&subscriber.template_guid)
                {
                    result.push(subscriber.template_guid);
                }
            }
        }
        result
    }

    /// Drops the backend (removing all OS watches) and clears the
    /// entry table. Idempotent; afterwards `resync` is a no-op `Ok`
    /// and `matching_subscribers` returns empty.
    pub fn stop(&self) {
        let mut state = lock_unpoisoned(&self.state);
        if state.backend.is_some() {
            state.backend = None;
            state.entries.clear();
            state.stopped = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::automation_settings::AutomationSettings;
    use crate::domain::enums::{TemplateMode, Visibility};
    use chrono::NaiveDate;
    use notify::event::{
        AccessKind, AccessMode, CreateKind, DataChange, MetadataKind, ModifyKind, RemoveKind,
        RenameMode,
    };
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const T1: &str = "11111111-1111-4111-8111-111111111111";
    const T2: &str = "22222222-2222-4222-8222-222222222222";

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }

    fn stamp() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn abs(path: &str) -> PathBuf {
        absolutize(Path::new(path))
    }

    /// Bare template: FolderBased, no automation. Tests opt in via
    /// [`automation`] / field writes.
    fn template(guid: &str) -> Template {
        Template {
            guid: uid(guid),
            created: stamp(),
            last_modified: stamp(),
            name: "T".to_string(),
            title: None,
            description: None,
            tags: Vec::new(),
            visibility: Visibility::Private,
            upload_ids: Vec::new(),
            image_file_path: None,
            template_mode: TemplateMode::FolderBased,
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

    /// Enables automation with intake on and the given filter /
    /// deviating folder.
    fn automation(
        mut template: Template,
        file_filter: Option<&str>,
        deviating_folder: Option<&str>,
    ) -> Template {
        template.enable_automation = true;
        template.automation_settings = Some(AutomationSettings {
            add_new_files_automatically: true,
            file_filter: file_filter.map(str::to_string),
            deviating_folder_path: deviating_folder.map(str::to_string),
            ..AutomationSettings::default()
        });
        template
    }

    fn folder_template(guid: &str, root: &str, filter: Option<&str>) -> Template {
        let mut template = template(guid);
        template.root_folder_path = Some(root.to_string());
        automation(template, filter, None)
    }

    fn deviating_template(guid: &str, folder: &str, filter: Option<&str>) -> Template {
        automation(template(guid), filter, Some(folder))
    }

    // --- (a) derivation gates ---

    #[test]
    fn desired_gates_automation_off() {
        // enable_automation = false: no entry even with intake on.
        let mut tmpl = deviating_template(T1, r"C:\Watch", Some("*.mkv"));
        tmpl.enable_automation = false;
        assert!(desired_watch_entries(&[tmpl], |_| true).is_empty());
    }

    #[test]
    fn desired_gates_settings_missing_or_intake_off() {
        let mut tmpl = template(T1);
        tmpl.enable_automation = true;
        tmpl.root_folder_path = Some(r"C:\Root".to_string());
        // No automation settings object at all.
        assert!(desired_watch_entries(&[tmpl.clone()], |_| true).is_empty());
        // Settings present but add_new_files_automatically = false.
        tmpl.automation_settings = Some(AutomationSettings::default());
        assert!(desired_watch_entries(&[tmpl], |_| true).is_empty());
    }

    #[test]
    fn desired_gates_filename_based_without_deviating() {
        let mut tmpl = template(T1);
        tmpl.template_mode = TemplateMode::FileNameBased;
        tmpl.root_folder_path = Some(r"C:\Root".to_string());
        let tmpl = automation(tmpl, None, None);
        assert!(desired_watch_entries(&[tmpl], |_| true).is_empty());
    }

    #[test]
    fn desired_gates_nonexistent_folders() {
        let folder = folder_template(T1, r"C:\Root", None);
        assert!(desired_watch_entries(&[folder], |_| false).is_empty());
        let deviating = deviating_template(T2, r"C:\Watch", None);
        assert!(desired_watch_entries(&[deviating], |_| false).is_empty());
    }

    #[test]
    fn desired_blank_deviating_falls_through_to_root() {
        let mut tmpl = folder_template(T1, r"C:\Root", None);
        tmpl.automation_settings
            .as_mut()
            .unwrap()
            .deviating_folder_path = Some("  ".to_string());
        let entries = desired_watch_entries(&[tmpl], |_| true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].folder, abs(r"C:\Root"));
        assert!(entries[0].recursive);
    }

    #[test]
    fn desired_blank_root_yields_no_entry() {
        let tmpl = folder_template(T1, " ", None);
        assert!(desired_watch_entries(&[tmpl], |_| true).is_empty());
    }

    // --- (b) folder selection and same-folder merging ---

    #[test]
    fn desired_deviating_folder_non_recursive_wins_over_root() {
        let mut tmpl = deviating_template(T1, r"C:\Watch", Some("*.mkv"));
        tmpl.root_folder_path = Some(r"C:\Root".to_string());
        let entries = desired_watch_entries(&[tmpl], |_| true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].folder, abs(r"C:\Watch"));
        assert!(!entries[0].recursive);
        assert_eq!(
            entries[0].subscribers,
            vec![WatchSubscriber {
                template_guid: uid(T1),
                file_filter: "*.mkv".to_string(),
            }]
        );
    }

    #[test]
    fn desired_folder_based_root_recursive() {
        let tmpl = folder_template(T1, r"C:\Root", None);
        let entries = desired_watch_entries(&[tmpl], |_| true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].folder, abs(r"C:\Root"));
        assert!(entries[0].recursive);
        // No filter configured: subscriber carries the empty filter.
        assert_eq!(entries[0].subscribers[0].file_filter, "");
    }

    #[test]
    fn desired_same_folder_merges_subscribers_recursive_wins() {
        let deviating = deviating_template(T1, r"C:\Shared", Some("*.mkv"));
        let root = folder_template(T2, r"C:\Shared", Some("*.avi"));
        let entries = desired_watch_entries(&[deviating, root], |_| true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].folder, abs(r"C:\Shared"));
        assert!(entries[0].recursive);
        assert_eq!(
            entries[0].subscribers,
            vec![
                WatchSubscriber {
                    template_guid: uid(T1),
                    file_filter: "*.mkv".to_string(),
                },
                WatchSubscriber {
                    template_guid: uid(T2),
                    file_filter: "*.avi".to_string(),
                },
            ]
        );
    }

    #[test]
    fn desired_same_deviating_folder_merges_non_recursive() {
        let a = deviating_template(T1, r"C:\Watch", None);
        let b = deviating_template(T2, r"C:\Watch", Some("*.mkv"));
        let entries = desired_watch_entries(&[a, b], |_| true);
        assert_eq!(entries.len(), 1);
        assert!(!entries[0].recursive);
        assert_eq!(entries[0].subscribers.len(), 2);
    }

    #[test]
    fn desired_distinct_folders_keep_template_order() {
        let a = folder_template(T1, r"C:\B", None);
        let b = folder_template(T2, r"C:\A", None);
        let entries = desired_watch_entries(&[a, b], |_| true);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].folder, abs(r"C:\B"));
        assert_eq!(entries[1].folder, abs(r"C:\A"));
    }

    // --- recording fake backend for (c) ---

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum BackendCall {
        Watch(PathBuf, bool),
        Unwatch(PathBuf),
    }

    #[derive(Clone, Default)]
    struct FakeBackend {
        calls: Arc<Mutex<Vec<BackendCall>>>,
        fail_watch: Arc<Mutex<HashSet<PathBuf>>>,
        fail_unwatch: Arc<Mutex<HashSet<PathBuf>>>,
    }

    impl FakeBackend {
        fn calls(&self) -> Vec<BackendCall> {
            self.calls.lock().unwrap().clone()
        }
        fn fail_watch_on(&self, path: &Path) {
            self.fail_watch.lock().unwrap().insert(path.to_path_buf());
        }
        fn fail_unwatch_on(&self, path: &Path) {
            self.fail_unwatch.lock().unwrap().insert(path.to_path_buf());
        }
        fn clear_failures(&self) {
            self.fail_watch.lock().unwrap().clear();
            self.fail_unwatch.lock().unwrap().clear();
        }
    }

    impl WatchBackend for FakeBackend {
        fn watch(&mut self, path: &Path, recursive: bool) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(BackendCall::Watch(path.to_path_buf(), recursive));
            if self.fail_watch.lock().unwrap().contains(path) {
                Err("watch failed".to_string())
            } else {
                Ok(())
            }
        }

        fn unwatch(&mut self, path: &Path) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(BackendCall::Unwatch(path.to_path_buf()));
            if self.fail_unwatch.lock().unwrap().contains(path) {
                Err("unwatch failed".to_string())
            } else {
                Ok(())
            }
        }
    }

    fn manager_with_fake() -> (WatcherManager, FakeBackend) {
        let fake = FakeBackend::default();
        let manager = WatcherManager::new_with_backend(Box::new(fake.clone()));
        (manager, fake)
    }

    // --- (c) resync diffing ---

    #[test]
    fn resync_adds_watches_and_matches() {
        let (manager, fake) = manager_with_fake();
        let tmpl = folder_template(T1, r"C:\Root", Some("*.mkv"));
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        assert_eq!(
            fake.calls(),
            vec![BackendCall::Watch(abs(r"C:\Root"), true)]
        );
        assert_eq!(
            manager.matching_subscribers(Path::new(r"C:\Root\clip.mkv")),
            vec![uid(T1)]
        );
    }

    #[test]
    fn resync_idempotent_without_changes() {
        let (manager, fake) = manager_with_fake();
        let tmpl = folder_template(T1, r"C:\Root", None);
        manager
            .resync_with_exists(&[tmpl.clone()], |_| true)
            .unwrap();
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        // Exactly one watch call across both resyncs.
        assert_eq!(fake.calls().len(), 1);
    }

    #[test]
    fn resync_subscriber_only_change_skips_backend() {
        let (manager, fake) = manager_with_fake();
        let first = folder_template(T1, r"C:\Root", Some("*.mkv"));
        manager.resync_with_exists(&[first], |_| true).unwrap();
        let second = folder_template(T1, r"C:\Root", Some("*.avi"));
        manager.resync_with_exists(&[second], |_| true).unwrap();
        assert_eq!(fake.calls().len(), 1);
        // Table shows the new filter only.
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.avi"))
                .contains(&uid(T1))
        );
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mkv"))
                .is_empty()
        );
    }

    #[test]
    fn resync_removes_missing_folders() {
        let (manager, fake) = manager_with_fake();
        let tmpl = folder_template(T1, r"C:\Root", None);
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        manager.resync_with_exists(&[], |_| true).unwrap();
        assert_eq!(
            fake.calls(),
            vec![
                BackendCall::Watch(abs(r"C:\Root"), true),
                BackendCall::Unwatch(abs(r"C:\Root")),
            ]
        );
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mkv"))
                .is_empty()
        );
    }

    #[test]
    fn resync_recursive_flag_change_rewatches() {
        let (manager, fake) = manager_with_fake();
        let deviating = deviating_template(T1, r"C:\Shared", None);
        manager.resync_with_exists(&[deviating], |_| true).unwrap();
        let root = folder_template(T1, r"C:\Shared", None);
        manager.resync_with_exists(&[root], |_| true).unwrap();
        assert_eq!(
            fake.calls(),
            vec![
                BackendCall::Watch(abs(r"C:\Shared"), false),
                BackendCall::Unwatch(abs(r"C:\Shared")),
                BackendCall::Watch(abs(r"C:\Shared"), true),
            ]
        );
        // Recursive now: deeper descendants match.
        assert_eq!(
            manager.matching_subscribers(Path::new(r"C:\Shared\sub\clip.mkv")),
            vec![uid(T1)]
        );
    }

    #[test]
    fn resync_watch_failure_not_in_table_and_retried() {
        let (manager, fake) = manager_with_fake();
        fake.fail_watch_on(&abs(r"C:\Root"));
        let tmpl = folder_template(T1, r"C:\Root", None);
        let result = manager.resync_with_exists(&[tmpl.clone()], |_| true);
        assert_eq!(result, Err("watch failed".to_string()));
        // Table must not claim the failed watch.
        assert!(manager.state.lock().unwrap().entries.is_empty());
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mkv"))
                .is_empty()
        );
        // Next resync retries the addition once the backend recovers.
        fake.clear_failures();
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        assert_eq!(
            fake.calls(),
            vec![
                BackendCall::Watch(abs(r"C:\Root"), true),
                BackendCall::Watch(abs(r"C:\Root"), true),
            ]
        );
        assert_eq!(manager.state.lock().unwrap().entries.len(), 1);
    }

    #[test]
    fn resync_unwatch_failure_retains_entry_for_retry() {
        let (manager, fake) = manager_with_fake();
        let tmpl = folder_template(T1, r"C:\Root", None);
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        fake.fail_unwatch_on(&abs(r"C:\Root"));
        let result = manager.resync_with_exists(&[], |_| true);
        assert_eq!(result, Err("unwatch failed".to_string()));
        // Entry retained (retry marker) but subscribers cleared:
        // nothing matches through it.
        {
            let state = manager.state.lock().unwrap();
            assert_eq!(state.entries.len(), 1);
            assert!(state.entries[0].subscribers.is_empty());
        }
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mkv"))
                .is_empty()
        );
        // After recovery the removal completes.
        fake.clear_failures();
        manager.resync_with_exists(&[], |_| true).unwrap();
        assert!(manager.state.lock().unwrap().entries.is_empty());
        assert_eq!(
            fake.calls()
                .iter()
                .filter(|call| matches!(call, BackendCall::Unwatch(_)))
                .count(),
            2
        );
    }

    #[test]
    fn stop_is_idempotent_and_resync_afterwards_is_noop() {
        let (manager, fake) = manager_with_fake();
        let tmpl = folder_template(T1, r"C:\Root", None);
        manager
            .resync_with_exists(&[tmpl.clone()], |_| true)
            .unwrap();
        manager.stop();
        manager.stop();
        assert!(manager.state.lock().unwrap().entries.is_empty());
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mkv"))
                .is_empty()
        );
        // No backend calls from a post-stop resync, and it succeeds.
        let calls_before = fake.calls().len();
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        assert_eq!(fake.calls().len(), calls_before);
    }

    #[test]
    fn manager_lock_poison_recovers() {
        let (manager, _fake) = manager_with_fake();
        let tmpl = folder_template(T1, r"C:\Root", None);
        manager
            .resync_with_exists(&[tmpl], |_| true)
            .unwrap();
        let manager = Arc::new(manager);
        let poisoner = {
            let manager = manager.clone();
            std::thread::spawn(move || {
                let _guard = manager.state.lock().unwrap();
                panic!("poison manager lock");
            })
        };
        assert!(poisoner.join().is_err(), "poisoning thread must panic");
        // Poison recovery: matching / resync / stop keep working via
        // `into_inner` instead of panicking forever on `unwrap()`.
        assert_eq!(
            manager.matching_subscribers(Path::new(r"C:\Root\clip.mkv")),
            vec![uid(T1)]
        );
        manager.resync_with_exists(&[], |_| true).unwrap();
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mkv"))
                .is_empty()
        );
        manager.stop();
        manager.stop();
    }

    #[test]
    fn production_new_creates_backend_and_resyncs_empty() {
        let (intake_tx, _intake_rx) = tokio::sync::mpsc::unbounded_channel::<PathBuf>();
        let (resync_tx, _resync_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let manager = WatcherManager::new(intake_tx, resync_tx).unwrap();
        manager.resync(&[]).unwrap();
        // A fictional folder does not exist, so nothing is watched
        // through the production backend either.
        let tmpl = folder_template(T1, r"C:\NoSuchVidUpRoot", None);
        manager.resync(&[tmpl]).unwrap();
        assert!(manager.state.lock().unwrap().entries.is_empty());
        manager.stop();
    }

    // --- (d) filter / containment matching ---

    #[test]
    fn file_filter_cases() {
        let cases: &[(&str, &str, bool)] = &[
            ("", "anything.mkv", true),
            ("   ", "anything.mkv", true),
            (", ,", "anything.mkv", true),
            ("*.mkv", "clip.mkv", true),
            ("*.mkv", "clip.MKV", true),
            ("*.MKV", "clip.mkv", true),
            ("*.mkv", "clip.avi", false),
            ("*.mkv", "clip.mkvx", false),
            ("*.mkv", "clipXmkv", false), // dot is literal
            ("mkv", "clip.mkv", false),   // no implicit wildcards
            ("*", "anything", true),
            ("*", "", true), // * matches the empty sequence
            ("*.mkv", ".mkv", true),
            ("clip?.mkv", "clip1.mkv", true),
            ("clip?.mkv", "clip.mkv", false), // ? needs exactly one char
            ("clip?.mkv", "clip12.mkv", false),
            ("????", "abcd", true),
            ("????", "abc", false),
            ("*.mkv, *.avi", "clip.avi", true),
            ("*.mkv,*.avi", "clip.mkv", true),
            (" *.mkv , *.avi ", "clip.avi", true),
            ("*.mkv, *.avi", "clip.mp4", false),
            ("a*b*c", "aXXbYYc", true),
            ("a*b*c", "acb", false),
            ("*.*", "noext", false),
            ("*.*", "x.y", true),
            ("exact name.mkv", "exact name.mkv", true),
            ("exact name.mkv", "Exact Name.MKV", true),
        ];
        for (filter, name, expected) in cases {
            assert_eq!(
                file_filter_matches(filter, name),
                *expected,
                "filter={filter:?} name={name:?}"
            );
        }
    }

    #[test]
    fn entry_matches_recursive_boundaries() {
        let entry = WatchEntry {
            folder: abs(r"C:\Root"),
            recursive: true,
            subscribers: Vec::new(),
        };
        assert!(entry_matches(&entry, Path::new(r"C:\Root\clip.mkv")));
        assert!(entry_matches(&entry, Path::new(r"C:\Root\sub\clip.mkv")));
        assert!(entry_matches(&entry, Path::new(r"C:\Root\a\b\c.mkv")));
        assert!(!entry_matches(&entry, Path::new(r"C:\Root")));
        assert!(!entry_matches(&entry, Path::new(r"C:\Root2\clip.mkv")));
        assert!(!entry_matches(&entry, Path::new(r"C:\clip.mkv")));
        assert!(!entry_matches(&entry, Path::new(r"D:\Root\clip.mkv")));
    }

    #[test]
    fn entry_matches_non_recursive_boundaries() {
        let entry = WatchEntry {
            folder: abs(r"C:\Watch"),
            recursive: false,
            subscribers: Vec::new(),
        };
        assert!(entry_matches(&entry, Path::new(r"C:\Watch\clip.mkv")));
        assert!(!entry_matches(&entry, Path::new(r"C:\Watch\sub\clip.mkv")));
        assert!(!entry_matches(&entry, Path::new(r"C:\Watch")));
        assert!(!entry_matches(&entry, Path::new(r"C:\Watch2\clip.mkv")));
    }

    #[test]
    fn matching_subscribers_applies_filter_per_subscriber() {
        let (manager, _fake) = manager_with_fake();
        let mkv = folder_template(T1, r"C:\Root", Some("*.mkv"));
        let avi = folder_template(T2, r"C:\Root", Some("*.avi"));
        manager.resync_with_exists(&[mkv, avi], |_| true).unwrap();
        assert_eq!(
            manager.matching_subscribers(Path::new(r"C:\Root\clip.mkv")),
            vec![uid(T1)]
        );
        assert_eq!(
            manager.matching_subscribers(Path::new(r"C:\Root\clip.avi")),
            vec![uid(T2)]
        );
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Root\clip.mp4"))
                .is_empty()
        );
        assert!(
            manager
                .matching_subscribers(Path::new(r"C:\Else\clip.mkv"))
                .is_empty()
        );
    }

    #[test]
    fn matching_subscribers_absolutizes_relative_candidates() {
        let (manager, _fake) = manager_with_fake();
        let tmpl = deviating_template(T1, "watchrel", None);
        manager.resync_with_exists(&[tmpl], |_| true).unwrap();
        assert_eq!(
            manager.matching_subscribers(Path::new("watchrel/clip.mkv")),
            vec![uid(T1)]
        );
        assert!(
            manager
                .matching_subscribers(Path::new("other/clip.mkv"))
                .is_empty()
        );
    }

    // --- (e) intake_paths mapping ---

    fn event(kind: EventKind, paths: &[&str]) -> Event {
        let mut event = Event::new(kind);
        for path in paths {
            event.paths.push(PathBuf::from(path));
        }
        event
    }

    #[test]
    fn intake_create_file_and_any() {
        let paths = [r"C:\Root\clip.mkv"];
        assert_eq!(
            intake_paths(&event(EventKind::Create(CreateKind::File), &paths)),
            vec![PathBuf::from(r"C:\Root\clip.mkv")]
        );
        // notify's Windows backend maps FILE_ACTION_ADDED to
        // Create(Any) for files and folders alike (it cannot
        // distinguish them), so accepting Any here is what makes
        // direct file creation intake on Windows at all.
        assert_eq!(
            intake_paths(&event(EventKind::Create(CreateKind::Any), &paths)),
            vec![PathBuf::from(r"C:\Root\clip.mkv")]
        );
        // Folder creations pass intake_paths too (Create(Any) cannot
        // tell them apart); dropping non-files before the retry loop
        // is the consumer's job (Task 2, is_file check).
        let folder = [r"C:\Root\subdir"];
        assert_eq!(
            intake_paths(&event(EventKind::Create(CreateKind::Any), &folder)),
            vec![PathBuf::from(r"C:\Root\subdir")]
        );
        assert!(intake_paths(&event(EventKind::Create(CreateKind::Folder), &paths)).is_empty());
        assert!(intake_paths(&event(EventKind::Create(CreateKind::Other), &paths)).is_empty());
        // Multiple paths are preserved as-is.
        let two = [r"C:\Root\a.mkv", r"C:\Root\b.mkv"];
        assert_eq!(
            intake_paths(&event(EventKind::Create(CreateKind::File), &two)),
            vec![
                PathBuf::from(r"C:\Root\a.mkv"),
                PathBuf::from(r"C:\Root\b.mkv")
            ]
        );
    }

    #[test]
    fn intake_rename_destinations_only() {
        let dest = [r"C:\Root\clip.mkv"];
        assert_eq!(
            intake_paths(&event(
                EventKind::Modify(ModifyKind::Name(RenameMode::To)),
                &dest
            )),
            vec![PathBuf::from(r"C:\Root\clip.mkv")]
        );
        assert_eq!(
            intake_paths(&event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
                &dest
            )),
            vec![PathBuf::from(r"C:\Root\clip.mkv")]
        );
        assert!(
            intake_paths(&event(
                EventKind::Modify(ModifyKind::Name(RenameMode::From)),
                &dest
            ))
            .is_empty()
        );
        // Both is excluded (never emitted by the Windows backend).
        let both = [r"C:\Root\tmp.mkv", r"C:\Root\clip.mkv"];
        assert!(
            intake_paths(&event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                &both
            ))
            .is_empty()
        );
        assert!(
            intake_paths(&event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Other)),
                &dest
            ))
            .is_empty()
        );
    }

    #[test]
    fn intake_ignores_all_other_kinds() {
        let paths = [r"C:\Root\clip.mkv"];
        let ignored = [
            EventKind::Any,
            EventKind::Other,
            EventKind::Access(AccessKind::Any),
            EventKind::Access(AccessKind::Read),
            EventKind::Access(AccessKind::Open(AccessMode::Read)),
            EventKind::Access(AccessKind::Open(AccessMode::Write)),
            EventKind::Access(AccessKind::Close(AccessMode::Write)),
            EventKind::Access(AccessKind::Other),
            EventKind::Modify(ModifyKind::Any),
            EventKind::Modify(ModifyKind::Data(DataChange::Any)),
            EventKind::Modify(ModifyKind::Data(DataChange::Size)),
            EventKind::Modify(ModifyKind::Data(DataChange::Content)),
            EventKind::Modify(ModifyKind::Data(DataChange::Other)),
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)),
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::WriteTime)),
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::Other)),
            EventKind::Modify(ModifyKind::Other),
            EventKind::Remove(RemoveKind::Any),
            EventKind::Remove(RemoveKind::File),
            EventKind::Remove(RemoveKind::Folder),
            EventKind::Remove(RemoveKind::Other),
        ];
        for kind in ignored {
            assert!(
                intake_paths(&event(kind, &paths)).is_empty(),
                "kind={kind:?} must not intake"
            );
        }
    }
}
