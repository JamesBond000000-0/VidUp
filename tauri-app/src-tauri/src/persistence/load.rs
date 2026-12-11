//! Content loading with relinking, salvage and repair flags
//! (mirrors C# `JsonDeserializationContent`/`JsonDeserializationSettings`).
//!
//! Order (researched): accounts -> playlists -> uploads (template
//! forced to null in pass 1) -> templates -> template
//! back-references from `uploads.json` -> upload-list GUIDs ->
//! integrity checks 9/10 -> upload-progress restore. The loader
//! never errors on corrupt content; broken main files are left
//! untouched on disk (except `uploadprogress.json`, always deleted
//! when it existed).
//!
//! Salvage layers: (1) file level — main `.bak` fallback when the
//! main file is not parseable JSON (recorded), plus the documented
//! improvement that a missing main with a parseable `.bak` also
//! loads the `.bak`; (2) value level — GUID fields that the strict
//! raw DTOs cannot parse are repaired before DTO conversion
//! (`youtubeAccount` empty/invalid/unknown -> the shared
//! replacement account, `template` invalid -> null, GUID list
//! entries invalid/unknown -> dropped); (3) record level — a
//! record that still fails DTO conversion is skipped and sets its
//! file's reserialize flag. Structural failure (unparseable file or
//! wrong root shape) falls back to the file's empty/default value.

use crate::domain::account::YoutubeAccount;
use crate::domain::category::Category;
use crate::domain::enums::UplStatus;
use crate::domain::user_settings::UserSettings;
use crate::persistence::convert::{
    raw_to_playlist, raw_to_settings, raw_to_template, raw_to_upload, raw_to_youtube_account,
};
use crate::persistence::paths::{StoragePaths, bak_path};
use crate::persistence::raw::account::YoutubeAccountRaw;
use crate::persistence::raw::playlist::PlaylistRaw;
use crate::persistence::raw::progress::UploadProgressRaw;
use crate::persistence::raw::settings::SettingsRaw;
use crate::persistence::raw::template::TemplateRaw;
use crate::persistence::raw::upload::UploadRaw;
use crate::persistence::save::ContentGraph;
use chrono::{Datelike, Timelike};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;

/// Monotonic reserialize latches (C# `ReSerialize`): the `mark_*`
/// methods only ever set their flag to `true`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReserializeFlags {
    pub all_uploads: bool,
    pub upload_list: bool,
    pub template_list: bool,
    pub playlist_list: bool,
    pub youtube_account_list: bool,
}

impl ReserializeFlags {
    pub fn mark_all_uploads(&mut self) {
        self.all_uploads = true;
    }
    pub fn mark_upload_list(&mut self) {
        self.upload_list = true;
    }
    pub fn mark_template_list(&mut self) {
        self.template_list = true;
    }
    pub fn mark_playlist_list(&mut self) {
        self.playlist_list = true;
    }
    pub fn mark_youtube_account_list(&mut self) {
        self.youtube_account_list = true;
    }
    pub fn any(&self) -> bool {
        self.all_uploads
            || self.upload_list
            || self.template_list
            || self.playlist_list
            || self.youtube_account_list
    }
}

/// Result of [`load_content`]: the relinked graph, the repair
/// flags, and the names of files recovered from `.bak`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome {
    pub graph: ContentGraph,
    pub reserialize: ReserializeFlags,
    pub backup_recovered_files: Vec<String>,
}

enum ReadOutcome {
    Missing,
    Corrupt,
    Value(Value),
}

struct ReadResult {
    outcome: ReadOutcome,
    /// A main file (or a used `.bak`) existed, even if corrupt.
    existed: bool,
}

fn try_parse_json_file(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    // C# StreamReader strips a UTF-8 BOM; serde_json rejects it, so
    // trim a leading BOM on every parse entry path (main, `.bak`,
    // settings all funnel through here).
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    serde_json::from_str(text).ok()
}

fn record_recovery(recovered: &mut Vec<String>, path: &Path) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    if !recovered.contains(&name) {
        recovered.push(name);
    }
}

/// The path to read for a data file (C# `getReadFilePath`): the
/// main file, or its `.bak` when main is missing/unparseable and
/// the backup parses (recovery recorded by file name).
fn read_value_file(path: &Path, recovered: &mut Vec<String>) -> ReadResult {
    let bak = bak_path(path);
    if path.exists() {
        if let Some(value) = try_parse_json_file(path) {
            return ReadResult {
                outcome: ReadOutcome::Value(value),
                existed: true,
            };
        }
        if bak.exists() {
            if let Some(value) = try_parse_json_file(&bak) {
                record_recovery(recovered, path);
                return ReadResult {
                    outcome: ReadOutcome::Value(value),
                    existed: true,
                };
            }
        }
        return ReadResult {
            outcome: ReadOutcome::Corrupt,
            existed: true,
        };
    }
    // Improvement over C#: a missing main with a parseable `.bak`
    // (the atomic writer's rename window) loads the backup.
    if bak.exists() {
        if let Some(value) = try_parse_json_file(&bak) {
            record_recovery(recovered, path);
            return ReadResult {
                outcome: ReadOutcome::Value(value),
                existed: true,
            };
        }
    }
    ReadResult {
        outcome: ReadOutcome::Missing,
        existed: false,
    }
}

/// Parses a JSON string value as a GUID (blank -> `None`), matching
/// the C# converters' `Guid.TryParse` tolerance for surrounding
/// whitespace.
fn parse_uuid_value(value: &Value) -> Option<Uuid> {
    let text = value.as_str()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Uuid::parse_str(trimmed).ok()
}

fn non_nil_guid(obj: &Map<String, Value>, key: &str) -> Option<Uuid> {
    obj.get(key)
        .and_then(parse_uuid_value)
        .filter(|guid| *guid != Uuid::nil())
}

/// Playlist converter repair: a non-blank unknown playlist id
/// becomes null; reports whether that happened.
fn repair_playlist_value(obj: &mut Map<String, Value>, known: &HashSet<String>) -> bool {
    let unknown = matches!(
        obj.get("playlist"),
        Some(Value::String(text))
            if !text.trim().is_empty() && !known.contains(text)
    );
    if unknown {
        obj.insert("playlist".to_string(), Value::Null);
    }
    unknown
}

/// Category converter repair: any non-null `category` that is not
/// a known integer category id becomes null (unknown integer,
/// out-of-range integer, float, string, or any other JSON type);
/// reports whether that happened. (Culture strings are kept
/// verbatim, unknown included — documented deviation, no flag.)
fn repair_category_value(obj: &mut Map<String, Value>) -> bool {
    let known = match obj.get("category") {
        None | Some(Value::Null) => true,
        Some(Value::Number(number)) => {
            !number.is_f64()
                && number
                    .as_i64()
                    .and_then(|id| i32::try_from(id).ok())
                    .is_some_and(|id| Category::by_id(id).is_some())
        }
        Some(_) => false,
    };
    let unknown = !known;
    if unknown {
        obj.insert("category".to_string(), Value::Null);
    }
    unknown
}

/// Per-load loader state: accounts (plus the lazily created shared
/// replacement account), flags and `.bak` recovery records.
struct Loader {
    accounts: Vec<YoutubeAccount>,
    account_ids: HashSet<Uuid>,
    replacement: Option<YoutubeAccount>,
    flags: ReserializeFlags,
    recovered: Vec<String>,
}

impl Loader {
    fn new() -> Self {
        Self {
            accounts: Vec::new(),
            account_ids: HashSet::new(),
            replacement: None,
            flags: ReserializeFlags::default(),
            recovered: Vec::new(),
        }
    }

    fn push_default_account(&mut self) {
        let account = YoutubeAccount {
            guid: Uuid::new_v4(),
            name: "Default Account".to_string(),
            refresh_token: None,
            refresh_token_custom_api_credentials: None,
        };
        self.account_ids.insert(account.guid);
        self.accounts.push(account);
    }

    /// The shared replacement account, created lazily once per load
    /// (name replicates the C# `yyyyy-MM-dd_HH-mm-ss` format,
    /// five-digit zero-padded year) and appended to the accounts.
    fn replacement_id(&mut self) -> Uuid {
        if let Some(replacement) = &self.replacement {
            return replacement.guid;
        }
        let now = chrono::Local::now();
        let account = YoutubeAccount {
            guid: Uuid::new_v4(),
            name: format!(
                "Missing account replacement {:05}-{:02}-{:02}_{:02}-{:02}-{:02}",
                now.year(),
                now.month(),
                now.day(),
                now.hour(),
                now.minute(),
                now.second()
            ),
            refresh_token: None,
            refresh_token_custom_api_credentials: None,
        };
        self.account_ids.insert(account.guid);
        self.accounts.push(account.clone());
        let guid = account.guid;
        self.replacement = Some(account);
        guid
    }

    /// Account converter repair at the value level: an
    /// empty/invalid/unknown `youtubeAccount` becomes the
    /// replacement account's GUID. Reports whether a replacement
    /// happened (the phase's account-missing latch).
    fn resolve_account_value(&mut self, obj: &mut Map<String, Value>) -> bool {
        // Canonicalize a known GUID (Guid.TryParse tolerates
        // surrounding whitespace / brace forms the strict DTO
        // parser may not).
        if let Some(guid) = obj.get("youtubeAccount").and_then(parse_uuid_value) {
            if self.account_ids.contains(&guid) {
                obj.insert(
                    "youtubeAccount".to_string(),
                    Value::String(guid.to_string()),
                );
                return false;
            }
        }
        let guid = self.replacement_id();
        obj.insert(
            "youtubeAccount".to_string(),
            Value::String(guid.to_string()),
        );
        true
    }
}

/// Loads the whole content graph from `dir`; never errors on
/// corrupt content. See the module docs for order and salvage.
pub fn load_content(dir: &Path) -> LoadOutcome {
    let paths = StoragePaths::from_dir(dir.to_path_buf());
    let mut loader = Loader::new();

    // --- Accounts -------------------------------------------------
    // Missing/corrupt/root-null -> one Default Account + flag.
    // A present object with an empty/missing list stays empty
    // (C# OnDeserialized), and bad records are skipped + flagged.
    let account_read = read_value_file(&paths.account_list, &mut loader.recovered);
    match account_read.outcome {
        ReadOutcome::Value(Value::Object(map)) => match map.get("youtubeAccounts") {
            None | Some(Value::Null) => {}
            Some(Value::Array(items)) => {
                for item in items {
                    match serde_json::from_value::<YoutubeAccountRaw>(item.clone()) {
                        Ok(raw) => {
                            let account = raw_to_youtube_account(&raw);
                            loader.account_ids.insert(account.guid);
                            loader.accounts.push(account);
                        }
                        Err(_) => loader.flags.mark_youtube_account_list(),
                    }
                }
            }
            Some(_) => {
                loader.push_default_account();
                loader.flags.mark_youtube_account_list();
            }
        },
        ReadOutcome::Value(_) | ReadOutcome::Missing | ReadOutcome::Corrupt => {
            loader.push_default_account();
            loader.flags.mark_youtube_account_list();
        }
    }

    // --- Playlists ------------------------------------------------
    let mut playlists = Vec::new();
    let mut playlist_ids: HashSet<String> = HashSet::new();
    let playlist_read = read_value_file(&paths.playlist_list, &mut loader.recovered);
    let mut account_missing = false;
    if let ReadOutcome::Value(Value::Object(map)) = playlist_read.outcome {
        if let Some(Value::Array(items)) = map.get("playlists") {
            for item in items {
                if item.as_object().is_none() {
                    loader.flags.mark_playlist_list();
                    continue;
                }
                let mut repaired = item.clone();
                if let Some(obj) = repaired.as_object_mut() {
                    account_missing |= loader.resolve_account_value(obj);
                }
                match serde_json::from_value::<PlaylistRaw>(repaired) {
                    Ok(raw) => {
                        let playlist = raw_to_playlist(&raw);
                        playlist_ids.insert(playlist.playlist_id.clone());
                        playlists.push(playlist);
                    }
                    Err(_) => loader.flags.mark_playlist_list(),
                }
            }
        }
    }
    if account_missing {
        loader.flags.mark_playlist_list();
        loader.flags.mark_youtube_account_list();
    }

    // --- Uploads (pass 1: template forced to null) ----------------
    let mut uploads_all = Vec::new();
    let mut template_map: HashMap<Uuid, Uuid> = HashMap::new();
    let mut uploads_source_available = false;
    let uploads_read = read_value_file(&paths.uploads, &mut loader.recovered);
    let mut playlist_missing = false;
    let mut account_missing = false;
    let mut category_missing = false;
    if let ReadOutcome::Value(Value::Array(items)) = uploads_read.outcome {
        uploads_source_available = true;
        let mut seen_upload_guids: HashSet<Uuid> = HashSet::new();
        for item in &items {
            let Some(original) = item.as_object() else {
                loader.flags.mark_all_uploads();
                continue;
            };
            let Some(upload_guid) = non_nil_guid(original, "guid") else {
                // Malformed/empty-guid record: dropped (BUG-21).
                loader.flags.mark_all_uploads();
                continue;
            };
            if !seen_upload_guids.insert(upload_guid) {
                // Duplicate GUID: record retained, but not silent.
                loader.flags.mark_all_uploads();
            }
            if let Some(template_guid) = original.get("template").and_then(parse_uuid_value) {
                template_map.insert(upload_guid, template_guid);
            }
            let mut repaired = item.clone();
            if let Some(obj) = repaired.as_object_mut() {
                obj.insert("guid".to_string(), Value::String(upload_guid.to_string()));
                obj.insert("template".to_string(), Value::Null);
                account_missing |= loader.resolve_account_value(obj);
                playlist_missing |= repair_playlist_value(obj, &playlist_ids);
                category_missing |= repair_category_value(obj);
            }
            match serde_json::from_value::<UploadRaw>(repaired) {
                Ok(raw) => {
                    let mut upload = raw_to_upload(&raw);
                    // Exactly once per upload, matching C#
                    // [OnDeserialized] timing (before the
                    // upload-progress restore below).
                    upload.normalize_after_load();
                    uploads_all.push(upload);
                }
                Err(_) => loader.flags.mark_all_uploads(),
            }
        }
    }
    if playlist_missing || category_missing {
        loader.flags.mark_all_uploads();
    }
    if account_missing {
        loader.flags.mark_all_uploads();
        loader.flags.mark_youtube_account_list();
    }

    // --- Templates --------------------------------------------------
    let templates_read = read_value_file(&paths.template_list, &mut loader.recovered);
    let templates_present = templates_read.existed;
    let upload_id_set: HashSet<Uuid> = uploads_all.iter().map(|upload| upload.guid).collect();
    let mut templates = Vec::new();
    let mut template_reserialize = false;
    let mut playlist_missing = false;
    let mut account_missing = false;
    let mut category_missing = false;
    let template_items: Vec<Value> = match &templates_read.outcome {
        ReadOutcome::Value(Value::Array(items)) => items.clone(),
        ReadOutcome::Value(Value::Object(map)) => match map.get("templates") {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let mut seen_template_guids: HashSet<Uuid> = HashSet::new();
    for item in &template_items {
        let Some(original) = item.as_object() else {
            template_reserialize = true;
            continue;
        };
        let Some(template_guid) = non_nil_guid(original, "guid") else {
            template_reserialize = true;
            continue;
        };
        if !seen_template_guids.insert(template_guid) {
            // Duplicate GUID: record retained, but not silent.
            template_reserialize = true;
        }
        let mut repaired = item.clone();
        if let Some(obj) = repaired.as_object_mut() {
            obj.insert("guid".to_string(), Value::String(template_guid.to_string()));
            account_missing |= loader.resolve_account_value(obj);
            playlist_missing |= repair_playlist_value(obj, &playlist_ids);
            category_missing |= repair_category_value(obj);
            if let Some(Value::Array(entries)) = obj.get_mut("uploads") {
                let mut kept = Vec::with_capacity(entries.len());
                for entry in entries.iter() {
                    match parse_uuid_value(entry) {
                        Some(guid) if upload_id_set.contains(&guid) => {
                            kept.push(Value::String(guid.to_string()))
                        }
                        _ => template_reserialize = true,
                    }
                }
                *entries = kept;
            }
        }
        match serde_json::from_value::<TemplateRaw>(repaired) {
            Ok(raw) => templates.push(raw_to_template(&raw)),
            Err(_) => template_reserialize = true,
        }
    }
    if template_reserialize || playlist_missing || category_missing {
        loader.flags.mark_template_list();
    }
    if account_missing {
        loader.flags.mark_template_list();
        loader.flags.mark_youtube_account_list();
    }

    // --- Template back-references (no apply-to-upload effects) ----
    // Direct id assignment only: the upload's template pointer
    // mirrors uploads.json, the template entity already exists.
    let template_id_set: HashSet<Uuid> = templates.iter().map(|template| template.guid).collect();
    let mut backref_ok = true;
    if uploads_source_available {
        for upload in &mut uploads_all {
            if let Some(template_guid) = template_map.get(&upload.guid) {
                if template_id_set.contains(template_guid) {
                    upload.template_id = Some(*template_guid);
                } else {
                    backref_ok = false;
                }
            }
        }
    } else if templates_present {
        // C#: re-reading uploads.json fails, templates were loaded.
        backref_ok = false;
    }
    if !backref_ok {
        loader.flags.mark_all_uploads();
    }

    // --- Upload list GUIDs -----------------------------------------
    let mut upload_list_order = Vec::new();
    let upload_list_read = read_value_file(&paths.upload_list, &mut loader.recovered);
    let mut list_guids: Vec<Uuid> = Vec::new();
    let mut invalid_entry = false;
    if let ReadOutcome::Value(Value::Object(map)) = upload_list_read.outcome {
        if let Some(Value::Array(entries)) = map.get("uploads") {
            for entry in entries {
                match parse_uuid_value(entry) {
                    Some(guid) => list_guids.push(guid),
                    None => invalid_entry = true,
                }
            }
        }
    }
    let mut unknown_list_guid = false;
    for guid in list_guids {
        if uploads_all.iter().any(|upload| upload.guid == guid) {
            upload_list_order.push(guid);
        } else {
            unknown_list_guid = true;
        }
    }
    if invalid_entry || unknown_list_guid {
        loader.flags.mark_upload_list();
    }

    // --- Integrity check 9: upload-list uploads must be in their --
    // template's list (upload-list scope only); the upload's
    // template pointer is nulled when it is not.
    let mut check9_ok = true;
    for guid in upload_list_order.clone() {
        let Some(index) = uploads_all.iter().position(|upload| upload.guid == guid) else {
            continue;
        };
        if let Some(template_guid) = uploads_all[index].template_id {
            let contained = templates
                .iter()
                .find(|template| template.guid == template_guid)
                .is_some_and(|template| template.upload_ids.contains(&guid));
            if !contained {
                uploads_all[index].template_id = None;
                check9_ok = false;
            }
        }
    }
    if !check9_ok {
        loader.flags.mark_all_uploads();
    }

    // --- Integrity check 10: uploads listed in a template must ---
    // point back to it; the upload's pointer is authoritative, so
    // mismatched uploads are removed from the containing template.
    let mut mismatched: Vec<(usize, Uuid)> = Vec::new();
    for (template_index, template) in templates.iter().enumerate() {
        for upload_guid in &template.upload_ids {
            if let Some(upload) = uploads_all
                .iter()
                .find(|upload| upload.guid == *upload_guid)
            {
                if upload.template_id != Some(template.guid) {
                    mismatched.push((template_index, *upload_guid));
                }
            }
        }
    }
    let check10_ok = mismatched.is_empty();
    for (template_index, upload_guid) in mismatched {
        templates[template_index]
            .upload_ids
            .retain(|guid| *guid != upload_guid);
    }
    if !check10_ok {
        loader.flags.mark_all_uploads();
        loader.flags.mark_template_list();
    }

    // --- Upload progress restore ------------------------------------
    if restore_upload_progress(&paths, &mut uploads_all, &mut loader.recovered) {
        loader.flags.mark_all_uploads();
    }

    LoadOutcome {
        graph: ContentGraph {
            accounts: loader.accounts,
            playlists,
            templates,
            uploads_all,
            upload_list_order,
        },
        reserialize: loader.flags,
        backup_recovered_files: loader.recovered,
    }
}

/// Upload-progress restore (C# `deserializeUploadProgress`): only
/// an upload whose deserialized status was `Uploading` receives
/// the saved byte count. Returns whether a restore happened. Both
/// the progress file and its `.bak` are always deleted when either
/// existed, so consumed progress cannot re-apply.
fn restore_upload_progress(
    paths: &StoragePaths,
    uploads_all: &mut Vec<crate::domain::upload::Upload>,
    recovered: &mut Vec<String>,
) -> bool {
    let main_exists = paths.upload_progress.exists();
    let bak = bak_path(&paths.upload_progress);
    if !main_exists && !bak.exists() {
        return false;
    }
    let read = read_value_file(&paths.upload_progress, recovered);
    let mut restored = false;
    if let ReadOutcome::Value(value) = read.outcome {
        if let Ok(progress) = serde_json::from_value::<UploadProgressRaw>(value) {
            if let Some(upload) = uploads_all
                .iter_mut()
                .find(|upload| upload.guid == progress.upload_guid)
            {
                if upload.status_on_deserialization == Some(UplStatus::Uploading) {
                    upload.bytes_sent = progress.bytes_sent;
                    restored = true;
                }
            }
        }
    }
    // Consumed from any source (main, `.bak`-recovered, or either
    // corrupt): delete BOTH files so no stale progress can re-apply.
    if main_exists {
        let _ = std::fs::remove_file(&paths.upload_progress);
    }
    let _ = std::fs::remove_file(&bak);
    restored
}

/// Loads `settings.json` from `dir` (missing/corrupt/root-null ->
/// defaults; `.bak` recovery like the content files).
pub fn load_settings(dir: &Path) -> UserSettings {
    let paths = StoragePaths::from_dir(dir.to_path_buf());
    let mut recovered = Vec::new();
    let read = read_value_file(&paths.settings, &mut recovered);
    if let ReadOutcome::Value(value) = read.outcome {
        if value.is_object() {
            if let Ok(raw) = serde_json::from_value::<SettingsRaw>(value) {
                return raw_to_settings(&raw);
            }
        }
    }
    UserSettings::default()
}

#[cfg(test)]
mod tests {
    use crate::domain::YoutubeAccount;
    use crate::domain::schedule::ScheduleError;
    use crate::domain::user_settings::UserSettings;
    use crate::persistence::paths::StoragePaths;
    use crate::persistence::save::{ContentGraph, ContentStore};
    use crate::persistence::{load_content, load_settings};
    use chrono::NaiveDate;
    use std::path::{Path, PathBuf};
    use uuid::Uuid;

    const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const FIRST_TMPL: &str = "61ed37cf-2e7c-4f98-8348-9b469a76fc66";
    const U_NO_TEMPLATE: &str = "0f179547-8981-4509-b167-b84d1fdbc2e6";
    const U_WITH_TEMPLATE: &str = "e1957955-c88b-4185-90f5-ce1c9fbfe08d";

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }

    fn fixture_src(name: &str) -> PathBuf {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../VidUp.Test/TestConfigs"
        ))
        .join(name)
    }

    /// Copy a fixture directory to a temp dir (loads may delete
    /// uploadprogress.json); returns the temp dir guard and data dir.
    fn copy_fixture(name: &str) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("data");
        std::fs::create_dir(&dest).unwrap();
        let src = fixture_src(name);
        for entry in std::fs::read_dir(&src).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_file() {
                let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
                std::fs::copy(&path, dest.join(file_name)).unwrap();
            }
        }
        (tmp, dest)
    }

    /// Load a fixture dir via a temp copy; the guard must stay alive
    /// for the returned outcome's dir side effects to be inspectable
    /// by the caller through `copy_fixture` in tests that need it.
    fn load_fixture(name: &str) -> crate::persistence::load::LoadOutcome {
        let (_tmp, dir) = copy_fixture(name);
        load_content(&dir)
    }

    fn edit_json(dir: &Path, file: &str, f: impl FnOnce(&mut serde_json::Value)) {
        let path = dir.join(file);
        let mut value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        f(&mut value);
        std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    }

    #[test]
    fn normal_fixture_dirs_load_with_expected_counts() {
        // (dir, accounts, playlists, templates, uploads, upload_list)
        let expected: [(&str, usize, usize, usize, usize, usize); 4] = [
            ("BasicTests_AddUploadWithoutTemplateMatch", 1, 1, 1, 0, 0),
            (
                "BasicTests_RemoveUploadFinishedWithoutTemplate",
                1,
                1,
                1,
                2,
                2,
            ),
            (
                "BasicTests_RemoveUploadReadyToUploadWithoutTemplate",
                1,
                1,
                1,
                2,
                2,
            ),
            (
                "RemoveUploadsTests_RemoveFinishedAllTemplates",
                1,
                0,
                6,
                10,
                10,
            ),
        ];
        for (name, accounts, playlists, templates, uploads, upload_list) in expected {
            let outcome = load_fixture(name);
            assert_eq!(outcome.graph.accounts.len(), accounts, "{name} accounts");
            assert_eq!(
                outcome.graph.accounts[0].guid,
                uid(ACCT),
                "{name} account guid"
            );
            assert_eq!(outcome.graph.playlists.len(), playlists, "{name} playlists");
            assert_eq!(outcome.graph.templates.len(), templates, "{name} templates");
            assert_eq!(outcome.graph.uploads_all.len(), uploads, "{name} uploads");
            assert_eq!(
                outcome.graph.upload_list_order.len(),
                upload_list,
                "{name} upload list"
            );
        }

        // The with-template upload keeps its template back-reference
        // and the template lists it (normal dir, consistent data).
        let outcome = load_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        let upload = outcome
            .graph
            .upload_by_id(&uid(U_WITH_TEMPLATE))
            .expect("template upload loads");
        assert_eq!(upload.template_id, Some(uid(FIRST_TMPL)));
        assert_eq!(
            outcome
                .graph
                .template_by_id(&uid(FIRST_TMPL))
                .unwrap()
                .upload_ids,
            vec![uid(U_WITH_TEMPLATE)]
        );
        let plain = outcome.graph.upload_by_id(&uid(U_NO_TEMPLATE)).unwrap();
        assert_eq!(plain.template_id, None);
    }

    #[test]
    fn broken_unknown_category_id_falls_back_to_none_and_flags() {
        let outcome = load_fixture("BrokenJson_UnknownCategoryId");
        assert_eq!(outcome.graph.accounts.len(), 1);
        assert_eq!(outcome.graph.templates.len(), 1);
        assert_eq!(outcome.graph.uploads_all.len(), 2);
        assert_eq!(
            outcome
                .graph
                .template_by_id(&uid(FIRST_TMPL))
                .unwrap()
                .category_id,
            None,
            "unknown template category 9999 falls back to null"
        );
        assert_eq!(
            outcome
                .graph
                .upload_by_id(&uid(U_WITH_TEMPLATE))
                .unwrap()
                .category_id,
            None,
            "unknown upload category 9999 falls back to null"
        );
        assert!(outcome.reserialize.all_uploads);
        assert!(outcome.reserialize.template_list);
        assert!(!outcome.reserialize.upload_list);
        assert!(!outcome.reserialize.playlist_list);
        assert!(!outcome.reserialize.youtube_account_list);
    }

    #[test]
    fn broken_template_mismatch_is_corrected_first_template_wins() {
        let outcome = load_fixture("BrokenJson_TemplateMismatch");
        assert_eq!(outcome.graph.templates.len(), 2);
        let first = &outcome.graph.templates[0];
        let second = &outcome.graph.templates[1];
        assert_eq!(first.guid, uid(FIRST_TMPL));
        assert_eq!(first.upload_ids, vec![uid(U_WITH_TEMPLATE)]);
        assert!(
            second.upload_ids.is_empty(),
            "upload removed from the losing (containing) template only"
        );
        let upload = outcome
            .graph
            .upload_by_id(&uid(U_WITH_TEMPLATE))
            .expect("upload loads");
        assert_eq!(upload.template_id, Some(uid(FIRST_TMPL)));
        assert!(outcome.reserialize.all_uploads);
        assert!(outcome.reserialize.template_list);
    }

    #[test]
    fn broken_malformed_guids_drops_bad_and_replaces_account() {
        let outcome = load_fixture("BrokenJson_MalformedGuids");
        // Bad-guid upload dropped; the empty-account upload survives.
        assert_eq!(outcome.graph.uploads_all.len(), 1);
        let upload = outcome
            .graph
            .upload_by_id(&uid(U_WITH_TEMPLATE))
            .expect("empty-account upload is kept with the replacement account");
        // Replacement account appended once, shared.
        assert_eq!(outcome.graph.accounts.len(), 2);
        assert_eq!(outcome.graph.accounts[0].guid, uid(ACCT));
        let replacement = &outcome.graph.accounts[1];
        assert!(
            replacement.name.starts_with("Missing account replacement "),
            "replacement name follows the C# format, got {:?}",
            replacement.name
        );
        assert_ne!(replacement.guid, uid(ACCT));
        assert_eq!(upload.youtube_account_id, replacement.guid);
        assert_eq!(upload.template_id, Some(uid(FIRST_TMPL)));
        // Upload list: the dropped bad-guid upload's guid is unknown.
        assert_eq!(outcome.graph.upload_list_order, vec![uid(U_WITH_TEMPLATE)]);
        assert!(outcome.reserialize.all_uploads);
        assert!(outcome.reserialize.youtube_account_list);
        assert!(outcome.reserialize.upload_list);
        assert!(!outcome.reserialize.template_list);
        assert!(!outcome.reserialize.playlist_list);
    }

    #[test]
    fn broken_explicit_nulls_normalize_to_empty() {
        let outcome = load_fixture("BrokenJson_ExplicitNulls");
        assert_eq!(outcome.graph.uploads_all.len(), 2);
        let first = outcome.graph.upload_by_id(&uid(U_NO_TEMPLATE)).unwrap();
        assert!(first.tags.is_empty(), "null tags normalize to empty");
        assert!(
            first.status_information.is_empty(),
            "null statusInformation normalizes to empty"
        );
        let template = outcome.graph.template_by_id(&uid(FIRST_TMPL)).unwrap();
        assert!(
            template.upload_ids.is_empty(),
            "null template uploads normalize to empty"
        );
        // Integrity check 9 (C#): the templated upload is in the
        // upload list but its template's (null-normalized) list does
        // not contain it, so its template pointer is nulled.
        let upload = outcome.graph.upload_by_id(&uid(U_WITH_TEMPLATE)).unwrap();
        assert_eq!(upload.template_id, None);
    }

    #[test]
    fn broken_templates_null_loads_zero_templates() {
        let outcome = load_fixture("BrokenJson_TemplatesNull");
        assert_eq!(outcome.graph.templates.len(), 0);
        assert_eq!(outcome.graph.uploads_all.len(), 2);
        assert_eq!(outcome.graph.upload_list_order.len(), 2);
        // Back-reference to the missing template cannot resolve.
        let upload = outcome.graph.upload_by_id(&uid(U_WITH_TEMPLATE)).unwrap();
        assert_eq!(upload.template_id, None);
    }

    #[test]
    fn broken_monthly_relative_schedule_loads_and_next_errors() {
        let outcome = load_fixture("BrokenJson_MonthlyRelativeNoCombinations");
        assert_eq!(outcome.graph.templates.len(), 1);
        assert_eq!(outcome.graph.uploads_all.len(), 2);
        let template = &outcome.graph.templates[0];
        let schedule = template
            .publish_at_schedule
            .as_ref()
            .expect("schedule loads");
        assert_eq!(format!("{:?}", schedule.schedule_frequency), "Monthly");
        assert!(
            schedule
                .monthly_month_relative_based_combinations
                .is_empty(),
            "missing combinations key loads as empty"
        );
        let stamp = |y: i32, m: u32, d: u32| {
            NaiveDate::from_ymd_opt(y, m, d)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        };
        let result = schedule.get_next_date_time(stamp(2026, 1, 2), false, stamp(2026, 1, 1));
        assert!(
            matches!(result, Err(ScheduleError::InvalidSchedule(_))),
            "empty combinations error as InvalidSchedule, not a panic: {result:?}"
        );
    }

    #[test]
    fn broken_truncated_uploads_loads_empty_and_others_survive() {
        let (_tmp, dir) = copy_fixture("BrokenJson_TruncatedUploads");
        // The truncated file stays truncated on the temp copy.
        assert!(
            std::fs::read_to_string(dir.join("uploads.json"))
                .unwrap()
                .starts_with('[')
        );
        let outcome = load_content(&dir);
        assert_eq!(outcome.graph.accounts.len(), 1);
        assert_eq!(outcome.graph.playlists.len(), 1);
        assert_eq!(outcome.graph.templates.len(), 1);
        assert!(
            outcome.graph.uploads_all.is_empty(),
            "structurally broken uploads.json falls back to empty (no partial salvage)"
        );
        assert!(outcome.graph.upload_list_order.is_empty());
        assert!(
            outcome.graph.templates[0].upload_ids.is_empty(),
            "template upload refs unknown against the empty pool are dropped"
        );
    }

    #[test]
    fn corruption_truncated_files_fall_back_to_defaults() {
        // Port of JsonCorruptionResilienceTests
        // Deserialize_TruncatedFiles_DoesNotThrowAndFallsBackToEmpty.
        let tmp = tempfile::tempdir().unwrap();
        for file in [
            "accountlist.json",
            "playlistlist.json",
            "templatelist.json",
            "uploads.json",
            "uploadlist.json",
        ] {
            std::fs::write(tmp.path().join(file), "{ this is not valid json").unwrap();
        }
        let outcome = load_content(tmp.path());
        assert_eq!(
            outcome.graph.accounts.len(),
            1,
            "a default account is created"
        );
        assert_eq!(outcome.graph.accounts[0].name, "Default Account");
        assert!(outcome.graph.playlists.is_empty());
        assert!(outcome.graph.templates.is_empty());
        assert!(outcome.graph.uploads_all.is_empty());
        assert!(outcome.graph.upload_list_order.is_empty());
        assert!(outcome.reserialize.youtube_account_list);
    }

    #[test]
    fn corruption_null_literal_files_fall_back_to_defaults() {
        // Port of Deserialize_NullLiteralFiles_DoesNotThrowAndFallsBackToEmpty.
        let tmp = tempfile::tempdir().unwrap();
        for file in [
            "accountlist.json",
            "playlistlist.json",
            "templatelist.json",
            "uploads.json",
            "uploadlist.json",
        ] {
            std::fs::write(tmp.path().join(file), "null").unwrap();
        }
        let outcome = load_content(tmp.path());
        assert_eq!(outcome.graph.accounts.len(), 1);
        assert_eq!(outcome.graph.accounts[0].name, "Default Account");
        assert!(outcome.graph.playlists.is_empty());
        assert!(outcome.graph.templates.is_empty());
        assert!(outcome.graph.uploads_all.is_empty());
        assert!(outcome.graph.upload_list_order.is_empty());
    }

    #[test]
    fn corruption_settings_truncated_defaults_and_bak_recovery() {
        // Port of DeserializeSettings_TruncatedFile_DoesNotThrowAndUsesDefaults.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("settings.json"), "{ this is not valid json").unwrap();
        assert_eq!(load_settings(tmp.path()), UserSettings::default());

        // Port of DeserializeSettings_CorruptMainFile_RecoversFromBackup.
        let tmp2 = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp2.path().join("settings.json"),
            "{ this is not valid json",
        )
        .unwrap();
        std::fs::write(
            tmp2.path().join("settings.json.bak"),
            "{\"networkPackageSizeInBytes\": 123456}",
        )
        .unwrap();
        let settings = load_settings(tmp2.path());
        assert_eq!(settings.network_package_size_in_bytes, 123456);
        assert_eq!(settings.trace_level, UserSettings::default().trace_level);
    }

    #[test]
    fn bak_recovery_for_content_file_and_corrupt_main_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let paths = StoragePaths::from_dir(dir.clone());
        let store = ContentStore::new(paths.clone());
        store.replace_graph(ContentGraph {
            accounts: vec![YoutubeAccount {
                guid: uid(ACCT),
                name: "V1".to_string(),
                refresh_token: None,
                refresh_token_custom_api_credentials: None,
            }],
            ..ContentGraph::default()
        });
        store.serialize_youtube_account_list().unwrap();
        store.with_graph_mut(|graph| graph.accounts[0].name = "V2".to_string());
        store.serialize_youtube_account_list().unwrap();
        // main = V2, .bak = V1. Corrupt main.
        std::fs::write(&paths.account_list, "{corrupt").unwrap();

        let outcome = load_content(&dir);
        assert_eq!(outcome.graph.accounts.len(), 1);
        assert_eq!(
            outcome.graph.accounts[0].name, "V1",
            "values recovered from .bak"
        );
        assert!(
            outcome
                .backup_recovered_files
                .iter()
                .any(|name| name == "accountlist.json"),
            "recovery recorded: {:?}",
            outcome.backup_recovered_files
        );
        assert_eq!(
            std::fs::read_to_string(&paths.account_list).unwrap(),
            "{corrupt",
            "broken main file stays untouched on disk (no reserialize write)"
        );

        // Documented improvement: main missing but .bak present loads
        // from .bak (protects the atomic writer's rename window).
        std::fs::remove_file(&paths.account_list).unwrap();
        let outcome2 = load_content(&dir);
        assert_eq!(outcome2.graph.accounts[0].name, "V1");
        assert!(
            outcome2
                .backup_recovered_files
                .iter()
                .any(|name| name == "accountlist.json")
        );
    }

    #[test]
    fn reserialize_unknown_playlist_in_uploads_flags_all_uploads() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        edit_json(&dir, "uploads.json", |value| {
            for upload in value.as_array_mut().unwrap() {
                if upload["guid"] == U_WITH_TEMPLATE {
                    upload["playlist"] = serde_json::json!("NoSuchPlaylist");
                }
            }
        });
        let outcome = load_content(&dir);
        let upload = outcome.graph.upload_by_id(&uid(U_WITH_TEMPLATE)).unwrap();
        assert_eq!(
            upload.playlist_id, None,
            "unknown playlist resolves to null"
        );
        assert!(outcome.reserialize.all_uploads);
        assert!(!outcome.reserialize.template_list);
    }

    #[test]
    fn reserialize_unknown_guid_in_upload_list_flags_upload_list() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        edit_json(&dir, "uploadlist.json", |value| {
            value["uploads"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("99999999-8888-7777-6666-555555555555"));
        });
        let outcome = load_content(&dir);
        assert_eq!(
            outcome.graph.upload_list_order,
            vec![uid(U_NO_TEMPLATE), uid(U_WITH_TEMPLATE)],
            "unknown guid dropped, known order preserved"
        );
        assert!(outcome.reserialize.upload_list);
        assert!(!outcome.reserialize.all_uploads);
    }

    #[test]
    fn reserialize_flags_mark_methods_are_monotonic_latches() {
        let mut flags = crate::persistence::load::ReserializeFlags::default();
        assert!(!flags.all_uploads && !flags.upload_list && !flags.template_list);
        flags.mark_all_uploads();
        flags.mark_all_uploads();
        flags.mark_upload_list();
        flags.mark_template_list();
        flags.mark_playlist_list();
        flags.mark_youtube_account_list();
        assert!(flags.all_uploads);
        assert!(flags.upload_list);
        assert!(flags.template_list);
        assert!(flags.playlist_list);
        assert!(flags.youtube_account_list);
    }

    #[test]
    fn upload_progress_restores_uploading_bytes_and_deletes_file() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        edit_json(&dir, "uploads.json", |value| {
            for upload in value.as_array_mut().unwrap() {
                if upload["guid"] == U_WITH_TEMPLATE {
                    upload["uploadStatus"] = serde_json::json!("Uploading");
                }
            }
        });
        let progress_path = dir.join("uploadprogress.json");
        std::fs::write(
            &progress_path,
            format!(r#"{{"uploadGuid":"{U_WITH_TEMPLATE}","bytesSent":777}}"#),
        )
        .unwrap();

        let outcome = load_content(&dir);
        let upload = outcome.graph.upload_by_id(&uid(U_WITH_TEMPLATE)).unwrap();
        assert_eq!(
            upload.status_on_deserialization,
            Some(crate::domain::enums::UplStatus::Uploading)
        );
        assert_eq!(
            upload.status,
            crate::domain::enums::UplStatus::Stopped,
            "normalize_after_load already ran exactly once"
        );
        assert_eq!(upload.bytes_sent, 777, "bytes restored from progress file");
        assert!(
            !progress_path.exists(),
            "progress file deleted after restore"
        );
        assert!(outcome.reserialize.all_uploads);
    }

    #[test]
    fn upload_progress_corrupt_file_is_deleted_without_restore() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        let progress_path = dir.join("uploadprogress.json");
        std::fs::write(&progress_path, "{ this is not valid json").unwrap();

        let outcome = load_content(&dir);
        let upload = outcome.graph.upload_by_id(&uid(U_WITH_TEMPLATE)).unwrap();
        assert_eq!(upload.bytes_sent, 0, "nothing restored from a corrupt file");
        assert!(
            !progress_path.exists(),
            "corrupt progress file is still deleted"
        );
        assert!(!outcome.reserialize.all_uploads);
    }

    #[test]
    fn bom_prefixed_accountlist_loads_real_account() {
        let tmp = tempfile::tempdir().unwrap();
        let text = format!(
            "\u{feff}{{\"youtubeAccounts\":[{{\"guid\":\"{ACCT}\",\"name\":\"Real Account\"}}]}}"
        );
        std::fs::write(tmp.path().join("accountlist.json"), text).unwrap();
        let outcome = load_content(tmp.path());
        assert_eq!(outcome.graph.accounts.len(), 1);
        assert_eq!(outcome.graph.accounts[0].guid, uid(ACCT));
        assert_eq!(outcome.graph.accounts[0].name, "Real Account");
        assert!(
            !outcome.reserialize.youtube_account_list,
            "no default-account substitution for a BOM-prefixed valid file"
        );
    }

    #[test]
    fn non_integer_category_normalizes_to_none_on_upload_and_template() {
        for bad in [serde_json::json!("24"), serde_json::json!(24.5)] {
            let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
            let bad_upload = bad.clone();
            edit_json(&dir, "uploads.json", |value| {
                for upload in value.as_array_mut().unwrap() {
                    if upload["guid"] == U_WITH_TEMPLATE {
                        upload["category"] = bad_upload.clone();
                    }
                }
            });
            edit_json(&dir, "templatelist.json", |value| {
                value["templates"][0]["category"] = bad.clone();
            });
            let outcome = load_content(&dir);
            let upload = outcome
                .graph
                .upload_by_id(&uid(U_WITH_TEMPLATE))
                .expect("upload record retained");
            assert_eq!(upload.category_id, None, "category {bad} normalized");
            let template = outcome
                .graph
                .template_by_id(&uid(FIRST_TMPL))
                .expect("template record retained");
            assert_eq!(template.category_id, None, "category {bad} normalized");
            assert!(outcome.reserialize.all_uploads, "uploads flag for {bad}");
            assert!(
                outcome.reserialize.template_list,
                "templates flag for {bad}"
            );
        }
    }

    #[test]
    fn upload_progress_main_with_stale_bak_deletes_both() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        edit_json(&dir, "uploads.json", |value| {
            for upload in value.as_array_mut().unwrap() {
                if upload["guid"] == U_WITH_TEMPLATE {
                    upload["uploadStatus"] = serde_json::json!("Uploading");
                }
            }
        });
        let main = dir.join("uploadprogress.json");
        let bak = dir.join("uploadprogress.json.bak");
        std::fs::write(
            &main,
            format!(r#"{{"uploadGuid":"{U_WITH_TEMPLATE}","bytesSent":777}}"#),
        )
        .unwrap();
        std::fs::write(&bak, "{stale").unwrap();
        let outcome = load_content(&dir);
        assert_eq!(
            outcome
                .graph
                .upload_by_id(&uid(U_WITH_TEMPLATE))
                .unwrap()
                .bytes_sent,
            777
        );
        assert!(!main.exists() && !bak.exists(), "both progress files gone");
    }

    #[test]
    fn upload_progress_both_corrupt_deletes_both_without_restore() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        let main = dir.join("uploadprogress.json");
        let bak = dir.join("uploadprogress.json.bak");
        std::fs::write(&main, "{corrupt").unwrap();
        std::fs::write(&bak, "{also corrupt").unwrap();
        let outcome = load_content(&dir);
        assert_eq!(
            outcome
                .graph
                .upload_by_id(&uid(U_WITH_TEMPLATE))
                .unwrap()
                .bytes_sent,
            0,
            "no restore applied"
        );
        assert!(!main.exists() && !bak.exists(), "both progress files gone");
    }

    #[test]
    fn duplicate_upload_and_template_guids_flag_reserialize() {
        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        edit_json(&dir, "uploads.json", |value| {
            let first = value.as_array().unwrap()[0].clone();
            value.as_array_mut().unwrap().push(first);
        });
        let outcome = load_content(&dir);
        assert_eq!(outcome.graph.uploads_all.len(), 3, "duplicate retained");
        assert!(outcome.reserialize.all_uploads);

        let (_tmp, dir) = copy_fixture("BasicTests_RemoveUploadFinishedWithoutTemplate");
        edit_json(&dir, "templatelist.json", |value| {
            let first = value["templates"][0].clone();
            value["templates"].as_array_mut().unwrap().push(first);
        });
        let outcome = load_content(&dir);
        assert_eq!(outcome.graph.templates.len(), 2, "duplicate retained");
        assert!(outcome.reserialize.template_list);
    }

    #[test]
    fn load_settings_missing_file_uses_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(load_settings(tmp.path()), UserSettings::default());
    }
}
