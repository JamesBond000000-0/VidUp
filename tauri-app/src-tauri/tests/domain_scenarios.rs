//! Domain service integration scenarios: rewrites of the
//! domain-meaningful subset of the C# tests in
//! `VidUp.Test/BasicTests.cs` (add-first / add-with-and-without-template-
//! match / single-upload deletion) and `VidUp.Test/RemoveUploadsTests.cs`
//! (bulk deletion filters), against the public domain + persistence
//! APIs exactly as a future UI/command (service) layer would compose
//! them:
//!
//! * fixtures are copied into a temp data dir with the same
//!   `{BaseDir}` placeholder replacement as `TestHelper.cs`
//!   (replace `{BaseDir}` with the base dir, backslashes doubled for
//!   the JSON text), and loaded via `persistence::load_content`;
//! * file adds go through `ContentGraph::add_files` (the graph glue
//!   over `domain::lists::add_files`) with the real on-disk file
//!   length resolved via `std::fs::metadata` — test-harness
//!   composition demonstrating the injected-resolver pattern, not
//!   production filesystem code — and with files sorted by name
//!   first, mirroring the C# UI-layer sort (`MainWindowViewModel` /
//!   `UploadRibbonViewModel.AddFiles`);
//! * deletions go through `ContentGraph::delete_uploads`;
//! * persistence is flushed via the synchronous `ContentStore`
//!   serializers (the analogue of the C# `Close()` / explicit
//!   serialize calls in the ribbon delete path), and the written
//!   JSON files are parsed and asserted like the C# tests do.
//!
//! Skipped, per the Phase 1 brief:
//! * `BasicTests.FirstStart` (fresh-start file-existence only);
//! * `BasicTests.ReferencesAreEqual` (C# object identity — the Rust
//!   port identifies entities by GUID, so identity assertions become
//!   GUID assertions here);
//! * the C# in-memory `ImageFilePath` / `ImageFilePathForRendering`
//!   fallback-image assertions (no rendering-fallback property exists
//!   on the Rust domain types; the tests assert the persisted/
//!   in-memory `thumbnailFilePath == null` / `imageFilePath == null`
//!   outcomes those C# tests also assert).

use chrono::{NaiveDate, NaiveDateTime};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri_app_lib::domain::lists::AddFilesResult;
use tauri_app_lib::domain::{Playlist, Template, TemplateMode, UplStatus, Upload, Visibility};
use tauri_app_lib::persistence::save::ContentGraph;
use tauri_app_lib::persistence::{ContentStore, StoragePaths, load_content};
use uuid::Uuid;

// --- constants mirrored from the C# tests ---------------------------

const ACCT: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
const FIRST_TEMPLATE: &str = "61ed37cf-2e7c-4f98-8348-9b469a76fc66";
const FIRST_PLAYLIST_ID: &str = "FirstPlaylistId";
const FIRST_PLAYLIST_TITLE: &str = "First Playlist";
const FIRST_TEMPLATE_NAME: &str = "First Template";
const FIRST_TEMPLATE_TITLE: &str = "First Template Title";
const FIRST_TEMPLATE_DESCRIPTION: &str = "First Template Description";

const U_NO_TEMPLATE: &str = "0f179547-8981-4509-b167-b84d1fdbc2e6";
const U_WITH_TEMPLATE: &str = "e1957955-c88b-4185-90f5-ce1c9fbfe08d";

// RemoveUploadsTests_RemoveFinishedAllTemplates fixture GUIDs.
const T_234: &str = "2f80c321-2261-4726-a764-3870ac9340a5";
const T_456: &str = "19f37916-68e6-4425-af12-23af87b513c7";
const T_567: &str = "7f258a2d-171e-4cf0-8ba6-89966929b742";
const T_789: &str = "e2188eed-589d-4233-862c-bc2380cbaf01";
const U_VIDEO1_READY_T456: &str = "da2ede66-e9f9-415a-8fe0-007b8a168d36";
const U_VIDEO2_FINISHED_T456: &str = "4be32408-92c0-4d48-8a27-5d98305c79cd";
const U_VIDEO3_PAUSED_T234: &str = "e0acc743-0c49-4dd7-ba4a-093b6686e43b";
const U_VIDEO4_READY_T567: &str = "e9d3be6a-c987-4b63-be32-e075a7e8a129";
const U_VIDEO5_FINISHED_NONE: &str = "c4af55c4-10e4-4676-9b66-a5d9b7d94afe";
const U_VIDEO6_FINISHED_T789: &str = "ff328893-5e6c-4e00-b3d2-7dce42e474e7";
const U_VIDEO7_READY_T567: &str = "9dcd58c4-ef2a-427a-8629-44a812404611";
const U_VIDEO8_READY_T234: &str = "cb3ac8aa-4297-4d3c-9d09-4de6743a84e3";
const U_VIDEO9_READY_NONE: &str = "aee98f41-c765-4bc7-91cd-a1ee40388bad";
const U_VIDEO10_PAUSED_NONE: &str = "4d7b3e4b-3eba-4d1f-94b2-0327db55987c";

const FIXTURE_ADD_WITHOUT_MATCH: &str = "BasicTests_AddUploadWithoutTemplateMatch";
const FIXTURE_REMOVE_READY: &str = "BasicTests_RemoveUploadReadyToUploadWithoutTemplate";
const FIXTURE_REMOVE_FINISHED: &str = "BasicTests_RemoveUploadFinishedWithoutTemplate";
const FIXTURE_REMOVE_UPLOADS: &str = "RemoveUploadsTests_RemoveFinishedAllTemplates";

fn uid(value: &str) -> Uuid {
    Uuid::parse_str(value).expect("constant GUIDs parse")
}

fn stamp() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2022, 3, 4)
        .unwrap()
        .and_hms_opt(5, 6, 7)
        .unwrap()
}

// --- scenario harness (service-layer composition) -------------------

/// A loaded scenario: temp base dir (the C# test directory analogue)
/// holding the data dir, the video files, and the `ContentStore`.
struct Scenario {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    data: PathBuf,
    store: ContentStore,
}

impl Scenario {
    /// Fresh temp base + data dir; when `fixture` is given, copies
    /// that `TestConfigs` directory applying the exact `{BaseDir}`
    /// replacement of `TestHelper.cs` (only files that exist in the
    /// fixture are copied). Loads the graph via `load_content`.
    fn new(fixture: Option<&str>) -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path().to_path_buf();
        let data = base.join("data");
        std::fs::create_dir_all(&data).expect("create data dir");
        if let Some(name) = fixture {
            let src = Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../VidUp.Test/TestConfigs"
            ))
            .join(name);
            // TestHelper.cs: json.Replace("{BaseDir}", TestDirectory
            // with every '\' doubled for the JSON text).
            let base_dir_escaped = base.to_string_lossy().replace('\\', "\\\\");
            for entry in std::fs::read_dir(&src).expect("fixture dir readable") {
                let entry = entry.expect("fixture entry");
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("fixture readable");
                let replaced = text.replace("{BaseDir}", &base_dir_escaped);
                let file_name = path.file_name().expect("fixture file name");
                std::fs::write(data.join(file_name), replaced).expect("copy fixture");
            }
        }
        let graph = load_content(&data).graph;
        let store = ContentStore::new(StoragePaths::from_dir(data.clone()));
        store.replace_graph(graph);
        Self {
            _tmp: tmp,
            base,
            data,
            store,
        }
    }

    /// Creates `<base>/<root>/videos/<file>` with dummy bytes (the
    /// C# harness copies `TestAssets/videoN.mkv` there in OneTimeSetUp).
    fn video(&self, root: &str, file: &str) -> PathBuf {
        let path = self.base.join(root).join("videos").join(file);
        std::fs::create_dir_all(path.parent().expect("video parent")).expect("video dir");
        if !path.exists() {
            std::fs::write(&path, b"fake-video-bytes").expect("video bytes");
        }
        path
    }

    fn graph(&self) -> ContentGraph {
        self.store.graph_snapshot()
    }

    fn first_account_id(&self) -> Uuid {
        self.graph()
            .accounts
            .first()
            .map(|account| account.guid)
            .expect("load_content always yields at least one account")
    }

    /// Adds files like the C# UI layer: sorts by file name, uses the
    /// first account as the fallback account, resolves real file
    /// lengths from disk, and does not consider the automation dir
    /// (`AddFiles(files, false)` in the BasicTests cases).
    fn add_files(&self, files: &[PathBuf]) -> AddFilesResult {
        let mut sorted: Vec<PathBuf> = files.to_vec();
        sorted.sort_by(|a, b| a.file_name().cmp(&b.file_name()).then_with(|| a.cmp(b)));
        let fallback_account_id = self.first_account_id();
        let resolve_file_length =
            |path: &Path| -> Option<u64> { std::fs::metadata(path).ok().map(|m| m.len()) };
        self.store.with_graph_mut(|graph| {
            graph.add_files(
                &sorted,
                fallback_account_id,
                &resolve_file_length,
                false,
                stamp(),
            )
        })
    }

    fn delete_uploads<F>(&self, predicate: F, keep_last_per_template: bool) -> Vec<Uuid>
    where
        F: FnMut(&Upload) -> bool,
    {
        self.store
            .with_graph_mut(|graph| graph.delete_uploads(predicate, keep_last_per_template))
    }

    // -- synchronous persistence flushes (the C# Close()/serialize) --

    fn persist_uploads(&self) {
        self.store
            .serialize_all_uploads()
            .expect("serialize uploads");
        self.store
            .serialize_upload_list()
            .expect("serialize upload list");
    }

    fn persist_template_list(&self) {
        self.store
            .serialize_template_list()
            .expect("serialize template list");
    }

    fn persist_playlist_list(&self) {
        self.store
            .serialize_playlist_list()
            .expect("serialize playlist list");
    }

    fn persist_all_content(&self) {
        self.persist_uploads();
        self.persist_template_list();
        self.persist_playlist_list();
    }

    // -- persisted JSON readers ---------------------------------------

    fn read_json(&self, file: &str) -> serde_json::Value {
        let text = std::fs::read_to_string(self.data.join(file))
            .unwrap_or_else(|e| panic!("read {file}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {file}: {e}"))
    }

    fn uploads_json(&self) -> Vec<serde_json::Value> {
        self.read_json("uploads.json")
            .as_array()
            .expect("uploads.json is an array")
            .clone()
    }

    fn uploadlist_guids(&self) -> Vec<String> {
        let value = self.read_json("uploadlist.json");
        guid_strings(value.get("uploads").expect("uploadlist uploads key"))
    }

    fn templates_json(&self) -> Vec<serde_json::Value> {
        let value = self.read_json("templatelist.json");
        value
            .get("templates")
            .expect("templatelist templates key")
            .as_array()
            .expect("templates is an array")
            .clone()
    }

    fn playlists_json(&self) -> Vec<serde_json::Value> {
        let value = self.read_json("playlistlist.json");
        value
            .get("playlists")
            .expect("playlistlist playlists key")
            .as_array()
            .expect("playlists is an array")
            .clone()
    }
}

fn guid_strings(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .expect("guid list is an array")
        .iter()
        .map(|entry| entry.as_str().expect("guid entry is a string").to_string())
        .collect()
}

fn upload_json_by_guid<'a>(entries: &'a [serde_json::Value], guid: &str) -> &'a serde_json::Value {
    entries
        .iter()
        .find(|entry| entry.get("guid").and_then(|v| v.as_str()) == Some(guid))
        .unwrap_or_else(|| panic!("uploads.json has no upload {guid}"))
}

fn count_upload_json(entries: &[serde_json::Value], guid: &str) -> usize {
    entries
        .iter()
        .filter(|entry| entry.get("guid").and_then(|v| v.as_str()) == Some(guid))
        .count()
}

/// Template guid -> upload guids, from parsed `templatelist.json`.
fn template_uploads_map(entries: &[serde_json::Value]) -> BTreeMap<String, Vec<String>> {
    entries
        .iter()
        .map(|entry| {
            let template_guid = entry
                .get("guid")
                .and_then(|v| v.as_str())
                .expect("template guid")
                .to_string();
            let uploads = entry.get("uploads").map(guid_strings).unwrap_or_default();
            (template_guid, uploads)
        })
        .collect()
}

/// Occurrences of `guid` across all templates' upload lists in the
/// parsed templatelist: (total count, containing template guid).
fn template_occurrences(entries: &[serde_json::Value], guid: &str) -> (usize, Option<String>) {
    let mut total = 0usize;
    let mut containing = None;
    for entry in entries {
        let template_guid = entry
            .get("guid")
            .and_then(|v| v.as_str())
            .expect("template guid")
            .to_string();
        for upload_guid in entry.get("uploads").map(guid_strings).unwrap_or_default() {
            if upload_guid == guid {
                total += 1;
                containing = Some(template_guid.clone());
            }
        }
    }
    (total, containing)
}

/// Template-guid -> upload count, from the in-memory graph.
fn graph_template_counts(graph: &ContentGraph) -> BTreeMap<String, usize> {
    graph
        .templates
        .iter()
        .map(|template| (template.guid.to_string(), template.upload_ids.len()))
        .collect()
}

/// Template-guid -> upload count, from parsed `templatelist.json`.
fn json_template_counts(entries: &[serde_json::Value]) -> BTreeMap<String, usize> {
    template_uploads_map(entries)
        .into_iter()
        .map(|(guid, uploads)| (guid, uploads.len()))
        .collect()
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// --- BasicTests: AddFirstUpload ---------------------------------------

#[test]
fn add_first_upload() {
    // C#: BasicTests.AddFirstUpload — no fixture config (empty
    // storage), add video1 from T1Root.
    let scenario = Scenario::new(None);
    let video1 = scenario.video("T1Root", "video1.mkv");

    let result = scenario.add_files(&[video1.clone()]);

    assert!(!result.template_auto_added);
    assert!(!result.start_auto_upload);
    let graph = scenario.graph();
    let list = graph.upload_list_uploads();
    assert_eq!(list.len(), 1, "UploadCount == 1");
    assert_eq!(Path::new(&list[0].file_path), video1.as_path());
    assert!(graph.templates.is_empty(), "TemplateCount == 0");
    assert!(graph.playlists.is_empty(), "PlaylistCount == 0");

    scenario.persist_uploads();

    assert!(scenario.data.join("uploads.json").exists());
    assert!(scenario.data.join("uploadlist.json").exists());
    assert!(!scenario.data.join("templatelist.json").exists());
    assert!(!scenario.data.join("playlistlist.json").exists());

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].get("filePath").and_then(|v| v.as_str()),
        Some(path_string(&video1).as_str())
    );
    let new_guid = entries[0]
        .get("guid")
        .and_then(|v| v.as_str())
        .expect("upload guid")
        .to_string();
    assert_eq!(new_guid, list[0].guid.to_string());

    assert_eq!(scenario.uploadlist_guids(), vec![new_guid]);
}

// --- BasicTests: AddFirstTemplate -------------------------------------

#[test]
fn add_first_template() {
    // C#: BasicTests.AddFirstTemplate — no fixture config; the ribbon
    // adds Template("First Template", null, FolderBased, T1Root with
    // the first account.
    let scenario = Scenario::new(None);
    let t1_root = scenario.base.join("T1Root");
    std::fs::create_dir_all(&t1_root).expect("T1Root");

    let template = Template {
        guid: Uuid::new_v4(),
        created: stamp(),
        last_modified: stamp(),
        name: FIRST_TEMPLATE_NAME.to_string(),
        title: None,
        description: None,
        tags: Vec::new(),
        visibility: Visibility::Private,
        upload_ids: Vec::new(),
        // C#: imageFilePath null (the default rendering image is a
        // computed C# fallback, not a domain field — see file docs).
        image_file_path: None,
        template_mode: TemplateMode::FolderBased,
        root_folder_path: Some(path_string(&t1_root)),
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
        youtube_account_id: scenario.first_account_id(),
        enable_automation: false,
        automation_settings: None,
    };
    scenario
        .store
        .with_graph_mut(|graph| graph.templates.push(template));

    let graph = scenario.graph();
    assert!(graph.upload_list_uploads().is_empty(), "UploadCount == 0");
    assert_eq!(graph.templates.len(), 1, "TemplateCount == 1");
    assert!(graph.playlists.is_empty(), "PlaylistCount == 0");
    let added = &graph.templates[0];
    assert_eq!(added.name, FIRST_TEMPLATE_NAME);
    assert_eq!(added.image_file_path, None);
    assert_eq!(
        added.root_folder_path.as_deref(),
        Some(path_string(&t1_root).as_str())
    );

    scenario.persist_template_list();

    assert!(!scenario.data.join("uploads.json").exists());
    assert!(!scenario.data.join("uploadlist.json").exists());
    assert!(scenario.data.join("templatelist.json").exists());
    assert!(!scenario.data.join("playlistlist.json").exists());

    let entries = scenario.templates_json();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].get("name").and_then(|v| v.as_str()),
        Some(FIRST_TEMPLATE_NAME)
    );
    assert_eq!(
        entries[0].get("imageFilePath"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(
        entries[0].get("rootFolderPath").and_then(|v| v.as_str()),
        Some(path_string(&t1_root).as_str())
    );
}

// --- BasicTests: AddFirstPlaylist -------------------------------------

#[test]
fn add_first_playlist() {
    // C#: BasicTests.AddFirstPlaylist — no fixture config; the ribbon
    // adds Playlist("FirstPlaylistId", "First Playlist", first account).
    let scenario = Scenario::new(None);

    let playlist = Playlist {
        playlist_id: FIRST_PLAYLIST_ID.to_string(),
        title: FIRST_PLAYLIST_TITLE.to_string(),
        created: stamp(),
        last_modified: stamp(),
        not_exists_on_youtube: false,
        youtube_account_id: scenario.first_account_id(),
    };
    scenario
        .store
        .with_graph_mut(|graph| graph.playlists.push(playlist));

    let graph = scenario.graph();
    assert!(graph.upload_list_uploads().is_empty(), "UploadCount == 0");
    assert!(graph.templates.is_empty(), "TemplateCount == 0");
    assert_eq!(graph.playlists.len(), 1, "PlaylistCount == 1");
    assert_eq!(graph.playlists[0].title, FIRST_PLAYLIST_TITLE);
    assert_eq!(graph.playlists[0].playlist_id, FIRST_PLAYLIST_ID);

    scenario.persist_playlist_list();

    assert!(!scenario.data.join("uploads.json").exists());
    assert!(!scenario.data.join("uploadlist.json").exists());
    assert!(!scenario.data.join("templatelist.json").exists());
    assert!(scenario.data.join("playlistlist.json").exists());

    let entries = scenario.playlists_json();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].get("title").and_then(|v| v.as_str()),
        Some(FIRST_PLAYLIST_TITLE)
    );
    assert_eq!(
        entries[0].get("playlistId").and_then(|v| v.as_str()),
        Some(FIRST_PLAYLIST_ID)
    );
}

// --- BasicTests: AddUploadWithoutTemplateMatch ------------------------

#[test]
fn add_upload_without_template_match() {
    // C#: BasicTests.AddUploadWithoutTemplateMatch — fixture holds
    // one FolderBased template rooted at T1Root/videos (not default)
    // plus the first playlist; video2 lives under T2Root, so no match.
    let scenario = Scenario::new(Some(FIXTURE_ADD_WITHOUT_MATCH));
    let video2 = scenario.video("T2Root", "video2.mkv");
    assert_eq!(scenario.graph().templates.len(), 1);
    assert_eq!(scenario.graph().playlists.len(), 1);

    let result = scenario.add_files(&[video2.clone()]);

    assert!(!result.template_auto_added);
    let graph = scenario.graph();
    let list = graph.upload_list_uploads();
    assert_eq!(list.len(), 1);
    let upload = &list[0];
    assert_eq!(upload.template_id, None, "Template == null");
    assert_eq!(upload.description, None);
    assert_eq!(upload.thumbnail_file_path, None);
    assert_eq!(upload.playlist_id, None);
    assert!(upload.tags.is_empty());
    assert_eq!(upload.title, "video2");
    assert_eq!(upload.visibility, Visibility::Private);
    assert_eq!(Path::new(&upload.file_path), video2.as_path());
    // Fallback account: the fixture's (only) account.
    assert_eq!(upload.youtube_account_id, uid(ACCT));
    assert!(graph.templates[0].upload_ids.is_empty());

    scenario.persist_uploads();

    assert!(scenario.data.join("uploads.json").exists());
    assert!(scenario.data.join("uploadlist.json").exists());

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    let new_guid = entry
        .get("guid")
        .and_then(|v| v.as_str())
        .expect("upload guid")
        .to_string();
    assert_eq!(new_guid, upload.guid.to_string());
    assert_eq!(
        entry.get("filePath").and_then(|v| v.as_str()),
        Some(path_string(&video2).as_str())
    );
    assert_eq!(entry.get("template"), Some(&serde_json::Value::Null));
    assert_eq!(entry.get("playlist"), Some(&serde_json::Value::Null));
    assert_eq!(
        entry
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| a.len()),
        Some(0)
    );
    assert_eq!(
        entry.get("thumbnailFilePath"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(entry.get("title").and_then(|v| v.as_str()), Some("video2"));
    assert_eq!(
        entry.get("visibility").and_then(|v| v.as_str()),
        Some("Private")
    );

    assert_eq!(scenario.uploadlist_guids(), vec![new_guid]);
}

// --- BasicTests: AddUploadWithTemplateMatch ---------------------------

#[test]
fn add_upload_with_template_match() {
    // C#: BasicTests.AddUploadWithTemplateMatch — ConfigSource is the
    // AddUploadWithoutTemplateMatch fixture; video1 under the
    // template's root matches FolderBased.
    let scenario = Scenario::new(Some(FIXTURE_ADD_WITHOUT_MATCH));
    let video1 = scenario.video("T1Root", "video1.mkv");

    let result = scenario.add_files(&[video1.clone()]);

    assert!(result.template_auto_added);
    let graph = scenario.graph();
    let list = graph.upload_list_uploads();
    assert_eq!(list.len(), 1);
    let upload = &list[0];
    // C# asserts object identity with templateList.GetTemplate(0);
    // the port identifies by GUID (ReferencesAreEqual is skipped).
    assert_eq!(upload.template_id, Some(uid(FIRST_TEMPLATE)));
    assert_eq!(
        upload.description.as_deref(),
        Some(FIRST_TEMPLATE_DESCRIPTION)
    );
    assert_eq!(upload.thumbnail_file_path, None);
    assert_eq!(upload.playlist_id.as_deref(), Some(FIRST_PLAYLIST_ID));
    assert_eq!(upload.tags, vec!["Tag 1".to_string(), "Tag2".to_string()]);
    assert_eq!(upload.title, FIRST_TEMPLATE_TITLE);
    assert_eq!(upload.visibility, Visibility::Private);
    assert_eq!(graph.templates[0].upload_ids, vec![upload.guid]);

    scenario.persist_uploads();
    scenario.persist_template_list();

    assert!(scenario.data.join("uploads.json").exists());
    assert!(scenario.data.join("uploadlist.json").exists());

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    let new_guid = entry
        .get("guid")
        .and_then(|v| v.as_str())
        .expect("upload guid")
        .to_string();
    assert_eq!(new_guid, upload.guid.to_string());
    assert_eq!(
        entry.get("filePath").and_then(|v| v.as_str()),
        Some(path_string(&video1).as_str())
    );
    assert_eq!(
        entry.get("template").and_then(|v| v.as_str()),
        Some(FIRST_TEMPLATE)
    );
    assert_eq!(
        entry.get("playlist").and_then(|v| v.as_str()),
        Some(FIRST_PLAYLIST_ID)
    );
    assert_eq!(
        entry
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| a.len()),
        Some(2)
    );
    assert_eq!(
        entry
            .get("tags")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str()),
        Some("Tag 1")
    );
    assert_eq!(
        entry
            .get("tags")
            .and_then(|v| v.as_array())
            .and_then(|a| a.get(1))
            .and_then(|v| v.as_str()),
        Some("Tag2")
    );
    assert_eq!(
        entry.get("thumbnailFilePath"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(
        entry.get("title").and_then(|v| v.as_str()),
        Some(FIRST_TEMPLATE_TITLE)
    );
    assert_eq!(
        entry.get("visibility").and_then(|v| v.as_str()),
        Some("Private")
    );

    assert_eq!(scenario.uploadlist_guids(), vec![new_guid.clone()]);

    // The template's persisted upload list gains the new upload.
    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 1);
    assert_eq!(
        template_uploads_map(&templates).get(FIRST_TEMPLATE),
        Some(&vec![new_guid.clone()])
    );
}

// --- BasicTests: Add2UploadsWithAndWithoutTemplateMatch ---------------

#[test]
fn add_2_uploads_with_and_without_template_match() {
    // C#: adds [video2, video1] via the ribbon; files are sorted by
    // name on adding, so the templated upload (video1) ends up first.
    let scenario = Scenario::new(Some(FIXTURE_ADD_WITHOUT_MATCH));
    let video1 = scenario.video("T1Root", "video1.mkv");
    let video2 = scenario.video("T2Root", "video2.mkv");

    let result = scenario.add_files(&[video2.clone(), video1.clone()]);

    assert!(result.template_auto_added);
    let graph = scenario.graph();
    let list = graph.upload_list_uploads();
    assert_eq!(list.len(), 2);

    // uploads[1] in C# (after sorting): without template match.
    let without = &list[1];
    assert_eq!(Path::new(&without.file_path), video2.as_path());
    assert_eq!(without.template_id, None);
    assert_eq!(without.description, None);
    assert_eq!(without.thumbnail_file_path, None);
    assert_eq!(without.playlist_id, None);
    assert!(without.tags.is_empty());
    assert_eq!(without.title, "video2");
    assert_eq!(without.visibility, Visibility::Private);

    // uploads[0] in C#: with template match.
    let with = &list[0];
    assert_eq!(Path::new(&with.file_path), video1.as_path());
    assert_eq!(with.template_id, Some(uid(FIRST_TEMPLATE)));
    assert_eq!(
        with.description.as_deref(),
        Some(FIRST_TEMPLATE_DESCRIPTION)
    );
    assert_eq!(with.thumbnail_file_path, None);
    assert_eq!(with.playlist_id.as_deref(), Some(FIRST_PLAYLIST_ID));
    assert_eq!(with.tags, vec!["Tag 1".to_string(), "Tag2".to_string()]);
    assert_eq!(with.title, FIRST_TEMPLATE_TITLE);
    assert_eq!(with.visibility, Visibility::Private);

    scenario.persist_uploads();

    assert!(scenario.data.join("uploads.json").exists());
    assert!(scenario.data.join("uploadlist.json").exists());

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 2);

    let without_entry = entries
        .iter()
        .find(|e| e.get("filePath").and_then(|v| v.as_str()) == Some(path_string(&video2).as_str()))
        .expect("video2 entry");
    let without_guid = without_entry
        .get("guid")
        .and_then(|v| v.as_str())
        .expect("guid")
        .to_string();
    assert_eq!(without_guid, without.guid.to_string());
    assert_eq!(
        without_entry.get("template"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(
        without_entry.get("playlist"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(
        without_entry
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| a.len()),
        Some(0)
    );
    assert_eq!(
        without_entry.get("thumbnailFilePath"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(
        without_entry.get("title").and_then(|v| v.as_str()),
        Some("video2")
    );
    assert_eq!(
        without_entry.get("visibility").and_then(|v| v.as_str()),
        Some("Private")
    );

    let with_entry = entries
        .iter()
        .find(|e| e.get("filePath").and_then(|v| v.as_str()) == Some(path_string(&video1).as_str()))
        .expect("video1 entry");
    let with_guid = with_entry
        .get("guid")
        .and_then(|v| v.as_str())
        .expect("guid")
        .to_string();
    assert_eq!(with_guid, with.guid.to_string());
    assert_eq!(
        with_entry.get("template").and_then(|v| v.as_str()),
        Some(FIRST_TEMPLATE)
    );
    assert_eq!(
        with_entry.get("playlist").and_then(|v| v.as_str()),
        Some(FIRST_PLAYLIST_ID)
    );
    assert_eq!(
        with_entry
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| a.len()),
        Some(2)
    );
    assert_eq!(
        with_entry.get("thumbnailFilePath"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(
        with_entry.get("title").and_then(|v| v.as_str()),
        Some(FIRST_TEMPLATE_TITLE)
    );
    assert_eq!(
        with_entry.get("visibility").and_then(|v| v.as_str()),
        Some("Private")
    );

    let list_guids = scenario.uploadlist_guids();
    assert_eq!(list_guids.len(), 2);
    assert!(list_guids.contains(&without_guid));
    assert!(list_guids.contains(&with_guid));
}

// --- BasicTests: single-upload deletions ------------------------------

/// Loads a BasicTests removal fixture, deletes one upload by GUID
/// (the `DeleteCommand` path: keepLast ignored), persists all four
/// content files, and returns the scenario for assertions.
fn load_and_delete_one(fixture: &str, deleted_guid: &str) -> Scenario {
    let scenario = Scenario::new(Some(fixture));
    let target = uid(deleted_guid);
    let removed = scenario.delete_uploads(|upload| upload.guid == target, false);
    assert_eq!(removed, vec![target], "exactly the named upload is removed");
    scenario.persist_all_content();
    scenario
}

/// Asserts the persisted-file outcomes shared by the four
/// BasicTests single-deletion cases (uploads.json / uploadlist.json /
/// templatelist.json / playlistlist.json all read back).
fn assert_single_delete_persisted(
    scenario: &Scenario,
    deleted_guid: &str,
    expected_list: &[&str],
    expected_template_uploads: &[&str],
    expected_uploads_json: &[&str],
) {
    let graph = scenario.graph();
    let list_guids: Vec<String> = graph
        .upload_list_uploads()
        .iter()
        .map(|upload| upload.guid.to_string())
        .collect();
    assert_eq!(list_guids, expected_list);

    let template = graph
        .templates
        .iter()
        .find(|t| t.guid == uid(FIRST_TEMPLATE))
        .expect("first template");
    assert_eq!(
        template.upload_ids,
        expected_template_uploads
            .iter()
            .map(|g| uid(g))
            .collect::<Vec<_>>()
    );

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), expected_uploads_json.len());
    for guid in expected_uploads_json {
        assert_eq!(
            count_upload_json(&entries, guid),
            1,
            "uploads.json has {guid}"
        );
    }
    if !expected_uploads_json.contains(&deleted_guid) {
        assert_eq!(count_upload_json(&entries, deleted_guid), 0);
    }

    assert_eq!(scenario.uploadlist_guids(), expected_list);

    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 1);
    let map = template_uploads_map(&templates);
    assert_eq!(
        map.get(FIRST_TEMPLATE),
        Some(
            &expected_template_uploads
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        )
    );

    let playlists = scenario.playlists_json();
    assert_eq!(playlists.len(), 1);
    assert_eq!(
        playlists[0].get("playlistId").and_then(|v| v.as_str()),
        Some(FIRST_PLAYLIST_ID)
    );
}

#[test]
fn remove_upload_ready_to_upload_without_template() {
    // C#: fixture BasicTests_RemoveUploadReadyToUploadWithoutTemplate
    // (both uploads ReadyForUpload); deletes the template-less video2.
    let scenario = load_and_delete_one(FIXTURE_REMOVE_READY, U_NO_TEMPLATE);
    assert_single_delete_persisted(
        &scenario,
        U_NO_TEMPLATE,
        &[U_WITH_TEMPLATE],
        &[U_WITH_TEMPLATE],
        &[U_WITH_TEMPLATE],
    );
}

#[test]
fn remove_upload_ready_to_upload_with_template() {
    // C#: ConfigSource reuses the WithoutTemplate fixture; deletes
    // the ReadyForUpload upload that HAS the template.
    let scenario = load_and_delete_one(FIXTURE_REMOVE_READY, U_WITH_TEMPLATE);
    assert_single_delete_persisted(
        &scenario,
        U_WITH_TEMPLATE,
        &[U_NO_TEMPLATE],
        &[],
        &[U_NO_TEMPLATE],
    );
}

#[test]
fn remove_upload_finished_without_template() {
    // C#: fixture BasicTests_RemoveUploadFinishedWithoutTemplate
    // (both uploads Finished); deletes the template-less video2.
    let scenario = load_and_delete_one(FIXTURE_REMOVE_FINISHED, U_NO_TEMPLATE);
    assert_single_delete_persisted(
        &scenario,
        U_NO_TEMPLATE,
        &[U_WITH_TEMPLATE],
        &[U_WITH_TEMPLATE],
        &[U_WITH_TEMPLATE],
    );
}

#[test]
fn remove_upload_finished_with_template() {
    // C#: ConfigSource reuses the FinishedWithoutTemplate fixture;
    // deletes the Finished upload WITH template — it leaves the
    // upload list but stays in the template's list (and therefore
    // in uploads.json via the snapshot merge).
    let scenario = load_and_delete_one(FIXTURE_REMOVE_FINISHED, U_WITH_TEMPLATE);
    assert_single_delete_persisted(
        &scenario,
        U_WITH_TEMPLATE,
        &[U_NO_TEMPLATE],
        &[U_WITH_TEMPLATE],
        &[U_NO_TEMPLATE, U_WITH_TEMPLATE],
    );
}

// --- RemoveUploadsTests: bulk deletions -------------------------------

/// Loads the RemoveUploads fixture and captures per-template upload
/// counts before deletion (as the C# tests read templatelist.json).
fn load_remove_uploads_fixture() -> (Scenario, BTreeMap<String, usize>) {
    let scenario = Scenario::new(Some(FIXTURE_REMOVE_UPLOADS));
    let graph = scenario.graph();
    assert_eq!(graph.templates.len(), 6);
    assert_eq!(graph.upload_list_uploads().len(), 10);
    assert_eq!(graph.uploads_all.len(), 10);
    (scenario, graph_template_counts(&graph))
}

/// Runs a bulk deletion (keepLast off, matching the C# test settings
/// defaults — the expected counts in the C# tests only hold with
/// keepLast=false) and persists uploads + upload list + template list,
/// mirroring the ribbon delete path's serialize calls.
fn run_bulk_delete<F>(scenario: &Scenario, predicate: F) -> Vec<Uuid>
where
    F: FnMut(&Upload) -> bool,
{
    let removed = scenario.delete_uploads(predicate, false);
    scenario.persist_uploads();
    scenario.persist_template_list();
    removed
}

fn assert_template_counts_unchanged(scenario: &Scenario, before: &BTreeMap<String, usize>) {
    let entries = scenario.templates_json();
    assert_eq!(entries.len(), 6);
    assert_eq!(&json_template_counts(&entries), before);
}

#[test]
fn remove_finished_all_templates() {
    // C#: defaults (status Finished, template All), DeleteUploads(false).
    let (scenario, before_counts) = load_remove_uploads_fixture();
    let _removed = run_bulk_delete(&scenario, |u| u.status == UplStatus::Finished);

    // uploads.json: only the template-less finished upload is gone;
    // finished uploads with a template remain via the snapshot merge.
    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 9);
    assert_eq!(count_upload_json(&entries, U_VIDEO5_FINISHED_NONE), 0);
    assert_eq!(count_upload_json(&entries, U_VIDEO6_FINISHED_T789), 1);
    assert_eq!(
        upload_json_by_guid(&entries, U_VIDEO6_FINISHED_T789)
            .get("template")
            .and_then(|v| v.as_str()),
        Some(T_789)
    );
    assert_eq!(count_upload_json(&entries, U_VIDEO2_FINISHED_T456), 1);
    assert_eq!(
        upload_json_by_guid(&entries, U_VIDEO2_FINISHED_T456)
            .get("template")
            .and_then(|v| v.as_str()),
        Some(T_456)
    );

    // uploadlist.json: all finished uploads are gone.
    let list = scenario.uploadlist_guids();
    assert_eq!(list.len(), 7);
    for guid in [
        U_VIDEO5_FINISHED_NONE,
        U_VIDEO6_FINISHED_T789,
        U_VIDEO2_FINISHED_T456,
    ] {
        assert!(
            !list.contains(&guid.to_string()),
            "uploadlist excludes {guid}"
        );
    }

    // templatelist.json: per-template counts unchanged; finished
    // uploads remain listed under their own template only.
    assert_template_counts_unchanged(&scenario, &before_counts);
    let templates = scenario.templates_json();
    assert_eq!(
        template_occurrences(&templates, U_VIDEO5_FINISHED_NONE),
        (0, None)
    );
    assert_eq!(
        template_occurrences(&templates, U_VIDEO6_FINISHED_T789),
        (1, Some(T_789.to_string()))
    );
    assert_eq!(
        template_occurrences(&templates, U_VIDEO2_FINISHED_T456),
        (1, Some(T_456.to_string()))
    );
}

#[test]
fn remove_finished_one_template() {
    // C#: status Finished (default), template filter = 789.
    let (scenario, before_counts) = load_remove_uploads_fixture();
    let _removed = run_bulk_delete(&scenario, |u| {
        u.status == UplStatus::Finished && u.template_id == Some(uid(T_789))
    });

    // uploads.json keeps the finished upload via its template.
    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 10);
    assert_eq!(count_upload_json(&entries, U_VIDEO6_FINISHED_T789), 1);
    assert_eq!(
        upload_json_by_guid(&entries, U_VIDEO6_FINISHED_T789)
            .get("template")
            .and_then(|v| v.as_str()),
        Some(T_789)
    );

    let list = scenario.uploadlist_guids();
    assert_eq!(list.len(), 9);
    assert!(!list.contains(&U_VIDEO6_FINISHED_T789.to_string()));

    assert_template_counts_unchanged(&scenario, &before_counts);
    let templates = scenario.templates_json();
    assert_eq!(
        template_occurrences(&templates, U_VIDEO6_FINISHED_T789),
        (1, Some(T_789.to_string()))
    );
}

#[test]
fn remove_finished_without_template() {
    // C#: status Finished (default), template filter = None.
    let (scenario, before_counts) = load_remove_uploads_fixture();
    let _removed = run_bulk_delete(&scenario, |u| {
        u.status == UplStatus::Finished && u.template_id.is_none()
    });

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 9);
    assert_eq!(count_upload_json(&entries, U_VIDEO5_FINISHED_NONE), 0);

    let list = scenario.uploadlist_guids();
    assert_eq!(list.len(), 9);
    assert!(!list.contains(&U_VIDEO5_FINISHED_NONE.to_string()));

    assert_template_counts_unchanged(&scenario, &before_counts);
    let templates = scenario.templates_json();
    assert_eq!(
        template_occurrences(&templates, U_VIDEO5_FINISHED_NONE),
        (0, None)
    );
}

#[test]
fn remove_paused_with_template() {
    // C#: status = StatusesInclAll[2] (Paused), template filter = 234.
    let (scenario, before_counts) = load_remove_uploads_fixture();
    let _removed = run_bulk_delete(&scenario, |u| {
        u.status == UplStatus::Paused && u.template_id == Some(uid(T_234))
    });

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 9);
    assert_eq!(count_upload_json(&entries, U_VIDEO3_PAUSED_T234), 0);

    let list = scenario.uploadlist_guids();
    assert_eq!(list.len(), 9);
    assert!(!list.contains(&U_VIDEO3_PAUSED_T234.to_string()));

    // Template 234 loses one upload; the others are unchanged.
    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 6);
    let mut expected = before_counts.clone();
    *expected.get_mut(T_234).expect("234 count") -= 1;
    assert_eq!(json_template_counts(&templates), expected);
    assert_eq!(
        template_occurrences(&templates, U_VIDEO3_PAUSED_T234),
        (0, None)
    );
}

#[test]
fn remove_ready_for_upload_all_templates() {
    // C#: status = StatusesInclAll[1] (ReadyForUpload), template All.
    let (scenario, before_counts) = load_remove_uploads_fixture();
    let removed_guids = [
        U_VIDEO1_READY_T456,
        U_VIDEO4_READY_T567,
        U_VIDEO7_READY_T567,
        U_VIDEO8_READY_T234,
        U_VIDEO9_READY_NONE,
    ];
    let _removed = run_bulk_delete(&scenario, |u| u.status == UplStatus::ReadyForUpload);

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 5);
    for guid in removed_guids {
        assert_eq!(
            count_upload_json(&entries, guid),
            0,
            "uploads.json excludes {guid}"
        );
    }

    let list = scenario.uploadlist_guids();
    assert_eq!(list.len(), 5);
    for guid in removed_guids {
        assert!(
            !list.contains(&guid.to_string()),
            "uploadlist excludes {guid}"
        );
    }

    // 234: -1 (video8), 456: -1 (video1), 567: -2 (video4, video7).
    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 6);
    let mut expected = before_counts.clone();
    *expected.get_mut(T_234).expect("234 count") -= 1;
    *expected.get_mut(T_456).expect("456 count") -= 1;
    *expected.get_mut(T_567).expect("567 count") -= 2;
    assert_eq!(json_template_counts(&templates), expected);
    for guid in removed_guids {
        assert_eq!(template_occurrences(&templates, guid), (0, None));
    }
}

#[test]
fn remove_all_with_one_template() {
    // C#: status = StatusesInclAll[0] (All), template filter = 456.
    let (scenario, before_counts) = load_remove_uploads_fixture();
    let _removed = run_bulk_delete(&scenario, |u| u.template_id == Some(uid(T_456)));

    // The ReadyForUpload upload of 456 is gone entirely; the Finished
    // one leaves the list but remains in uploads.json via the template.
    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 9);
    assert_eq!(count_upload_json(&entries, U_VIDEO2_FINISHED_T456), 1);
    assert_eq!(
        upload_json_by_guid(&entries, U_VIDEO2_FINISHED_T456)
            .get("template")
            .and_then(|v| v.as_str()),
        Some(T_456)
    );
    assert_eq!(count_upload_json(&entries, U_VIDEO1_READY_T456), 0);

    let list = scenario.uploadlist_guids();
    assert_eq!(list.len(), 8);
    assert!(!list.contains(&U_VIDEO2_FINISHED_T456.to_string()));
    assert!(!list.contains(&U_VIDEO1_READY_T456.to_string()));

    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 6);
    let mut expected = before_counts.clone();
    *expected.get_mut(T_456).expect("456 count") -= 1;
    assert_eq!(json_template_counts(&templates), expected);
    assert_eq!(
        template_occurrences(&templates, U_VIDEO2_FINISHED_T456),
        (1, Some(T_456.to_string()))
    );
    assert_eq!(
        template_occurrences(&templates, U_VIDEO1_READY_T456),
        (0, None)
    );
}

#[test]
fn remove_all() {
    // C#: status All, template All (dummy): every upload leaves the
    // upload list; only the two finished-with-template uploads remain
    // in uploads.json / their templates.
    let (scenario, _before_counts) = load_remove_uploads_fixture();
    let _removed = run_bulk_delete(&scenario, |_u| true);

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 2);
    assert_eq!(count_upload_json(&entries, U_VIDEO2_FINISHED_T456), 1);
    assert_eq!(
        upload_json_by_guid(&entries, U_VIDEO2_FINISHED_T456)
            .get("template")
            .and_then(|v| v.as_str()),
        Some(T_456)
    );
    assert_eq!(count_upload_json(&entries, U_VIDEO6_FINISHED_T789), 1);
    assert_eq!(
        upload_json_by_guid(&entries, U_VIDEO6_FINISHED_T789)
            .get("template")
            .and_then(|v| v.as_str()),
        Some(T_789)
    );

    assert!(scenario.uploadlist_guids().is_empty());

    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 6);
    for entry in &templates {
        let guid = entry
            .get("guid")
            .and_then(|v| v.as_str())
            .expect("template guid");
        let count = entry
            .get("uploads")
            .map(guid_strings)
            .unwrap_or_default()
            .len();
        let expected = if guid == T_456 || guid == T_789 { 1 } else { 0 };
        assert_eq!(count, expected, "template {guid} upload count");
    }
    assert_eq!(
        template_occurrences(&templates, U_VIDEO2_FINISHED_T456),
        (1, Some(T_456.to_string()))
    );
    assert_eq!(
        template_occurrences(&templates, U_VIDEO5_FINISHED_NONE),
        (0, None)
    );
    assert_eq!(
        template_occurrences(&templates, U_VIDEO6_FINISHED_T789),
        (1, Some(T_789.to_string()))
    );

    // The in-memory pool retains exactly the snapshot set.
    let graph = scenario.graph();
    assert!(graph.upload_list_uploads().is_empty());
    assert_eq!(graph.uploads_all.len(), 2);
}

#[test]
fn remove_all_keep_last_per_template() {
    // No direct C# counterpart (the ported RemoveUploadsTests run
    // with the keepLast settings off); this exercises the graph
    // glue's keep_last_per_template pass-through end to end: the
    // last upload of each template in list order is exempt.
    // Last per template in the fixture's upload-list order:
    // 234 -> video8, 456 -> video2, 567 -> video7, 789 -> video6.
    let (scenario, _before_counts) = load_remove_uploads_fixture();
    let removed = scenario.delete_uploads(|_u| true, true);
    scenario.persist_uploads();
    scenario.persist_template_list();

    assert_eq!(
        removed,
        vec![
            uid(U_VIDEO3_PAUSED_T234),
            uid(U_VIDEO4_READY_T567),
            uid(U_VIDEO5_FINISHED_NONE),
            uid(U_VIDEO9_READY_NONE),
            uid(U_VIDEO10_PAUSED_NONE),
            uid(U_VIDEO1_READY_T456),
        ]
    );

    let kept = [
        U_VIDEO6_FINISHED_T789,
        U_VIDEO7_READY_T567,
        U_VIDEO8_READY_T234,
        U_VIDEO2_FINISHED_T456,
    ];
    let graph = scenario.graph();
    let list_guids: Vec<String> = graph
        .upload_list_uploads()
        .iter()
        .map(|upload| upload.guid.to_string())
        .collect();
    assert_eq!(list_guids, kept);

    let entries = scenario.uploads_json();
    assert_eq!(entries.len(), 4);
    for guid in kept {
        assert_eq!(count_upload_json(&entries, guid), 1);
    }
    assert_eq!(scenario.uploadlist_guids(), kept);

    let templates = scenario.templates_json();
    assert_eq!(templates.len(), 6);
    let counts = json_template_counts(&templates);
    assert_eq!(counts[T_234], 1);
    assert_eq!(counts[T_456], 1);
    assert_eq!(counts[T_567], 1);
    assert_eq!(counts[T_789], 1);
    assert_eq!(
        template_occurrences(&templates, U_VIDEO8_READY_T234),
        (1, Some(T_234.to_string()))
    );
    assert_eq!(
        template_occurrences(&templates, U_VIDEO7_READY_T567),
        (1, Some(T_567.to_string()))
    );
    for guid in [
        U_VIDEO3_PAUSED_T234,
        U_VIDEO4_READY_T567,
        U_VIDEO1_READY_T456,
    ] {
        assert_eq!(template_occurrences(&templates, guid), (0, None));
    }
}
