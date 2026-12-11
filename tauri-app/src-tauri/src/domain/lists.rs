//! Template/upload list behaviors mirroring .NET `TemplateList`
//! (`VidUp.Business/TemplateList.cs`) and `UploadList`
//! (`VidUp.Business/UploadList.cs`) list operations, as pure functions
//! over `Vec<Template>` / `Vec<Upload>`.

use crate::domain::enums::{TemplateMode, UplStatus, Visibility};
use crate::domain::template::Template;
use crate::domain::upload::Upload;
use chrono::NaiveDateTime;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Result of [`add_files`], mirroring .NET `AddFilesResult`
/// (`VidUp.Business/AddFilesResult.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AddFilesResult {
    pub template_auto_added: bool,
    pub start_auto_upload: bool,
}

/// First template flagged as default (`TemplateList.GetDefaultTemplate`).
pub fn get_default_template(templates: &[Template]) -> Option<&Template> {
    templates.iter().find(|template| template.is_default)
}

fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// Path equality approximating the C# `DirectoryInfo.FullName` ordinal
/// comparison for normalized absolute paths: `Path` equality is
/// component-wise (it already ignores trailing separators and repeated
/// separators) and case-sensitive on every platform.
fn paths_equal(left: &Path, right: &Path) -> bool {
    left == right
}

/// Template matching for a file path, transcribing
/// `TemplateList.GetTemplateForFilePath` (`TemplateList.cs:97-164`).
///
/// Priority asymmetry of the original: each template is checked in list
/// order — automation deviating-folder parent match and filename-part
/// match return *immediately* when hit, while folder-based ancestor
/// matches are only collected and the nearest one wins after the whole
/// loop. A filename hit on any template therefore beats a folder match
/// collected from an earlier template.
///
/// Deviations forced by the pure signature: an empty/blank `file_path`
/// returns `None` instead of throwing `ArgumentException`, and paths are
/// expected to be full paths (as the C# parameter name requires) because
/// `Path` ancestors of a relative path are relative.
pub fn get_template_for_file_path<'a>(
    templates: &'a [Template],
    file_path: &Path,
    consider_automation_dir: bool,
) -> Option<&'a Template> {
    let mut best_folder: Option<(usize, &'a Template)> = None;
    for template in templates {
        // 1. Automation deviating folder: the file's direct parent must
        //    equal the deviating folder (C# compares
        //    DirectoryInfo(file).Parent.FullName) — immediate return.
        let deviating_matches = consider_automation_dir
            && template.enable_automation
            && template
                .automation_settings
                .as_ref()
                .and_then(|settings| settings.deviating_folder_path.as_deref())
                .filter(|deviating| !is_blank(deviating))
                .map(|deviating| {
                    file_path
                        .parent()
                        .map(|parent| paths_equal(parent, Path::new(deviating)))
                        .unwrap_or(false)
                })
                .unwrap_or(false);
        if deviating_matches {
            return Some(template);
        }

        // 2. File-name-based: lowercased file name contains the
        //    lowercased part-of-file-name — immediate return.
        if template.template_mode == TemplateMode::FileNameBased {
            let part_matches = template
                .part_of_file_name
                .as_deref()
                .filter(|part| !is_blank(part))
                .map(|part| {
                    file_path
                        .file_name()
                        .map(|file_name| {
                            file_name
                                .to_string_lossy()
                                .to_lowercase()
                                .contains(&part.to_lowercase())
                        })
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            if part_matches {
                return Some(template);
            }
        }

        // 3. Folder-based: collecting walk over the file's ancestors.
        //    Distance 0 is the containing directory (C# starts its
        //    DirectoryInfo Parent walk there, TemplateList.cs:138-153).
        let folder_root = if template.template_mode == TemplateMode::FolderBased {
            template
                .root_folder_path
                .as_deref()
                .filter(|root| !is_blank(root))
        } else {
            None
        };
        if let Some(root) = folder_root {
            let root_path = Path::new(root);
            for (distance, ancestor) in file_path.ancestors().skip(1).enumerate() {
                if paths_equal(ancestor, root_path) {
                    let is_nearest = match best_folder {
                        None => true,
                        Some((best_distance, _)) => distance < best_distance,
                    };
                    if is_nearest {
                        best_folder = Some((distance, template));
                    }
                    break;
                }
            }
        }
    }
    // MinBy over the collected distances: first minimum wins ties.
    best_folder.map(|(_, template)| template)
}

/// Adds uploads for `files` (in the given order — the caller sorts;
/// sorting inside would duplicate the UI-layer sort in C#, documented
/// deviation), mirroring `UploadList.AddFiles`
/// (`UploadList.cs:189-259`): matched template, else default template,
/// else a bare upload on `fallback_account_id`. When
/// `consider_automation_dir` is set, the template's automation
/// `add_with_status` becomes the initial status.
///
/// `resolve_file_length` injects the on-disk file length (`None` =
/// missing file = length 0, matching the C# `FileLength` getter,
/// `Upload.cs:335-350`). It feeds the creation-time verify-and-pause
/// of the constructor-equivalent sequence below (C#
/// `verifyAndSetUploadStatus` at `Upload.cs:510`, reading the real
/// `FileLength` — BUG-26), both before the template copy and, per the
/// fix ruling, again after it. Note the post-copy re-check is a
/// deliberate deviation: the C# constructor verifies only the
/// initialized values before the Template setter copies template
/// values (`Upload.cs:495-511` vs `:91-129`), so there a
/// template-copied over-limit title/description/tags leaves the
/// initial status until a later setter edit, whereas here it pauses
/// at creation.
///
/// Delegated to the caller/service layer (all filesystem-touching in
/// C#; new uploads leave these unset here and the caller completes
/// them, e.g. via `Template::auto_set_thumbnail` /
/// `Template::apply_publish_at` / a re-applied `apply_to_upload`):
/// thumbnail auto-detection (two C# scans: the initialize-time
/// sibling-directory scan with no template attached,
/// `Upload.cs:509` + sibling branch of `autoSetThumbnail`
/// `:841-878`; and the Template-setter scan, `Upload.cs:114`, i.e.
/// thumbnail folder → sibling directory → fallback —
/// `autoSetThumbnail` `:841-889`); the `.txt` placeholder body read by
/// `getPlaceholderContents` (`Upload.cs:891-921` — here placeholders
/// substitute from the file name only); and publish-at slot
/// application including the Private forcing of
/// `autoSetPublishAtDateTimeInternal` (`Upload.cs:769-815`, reached
/// from `copyTemplateValuesInternal` `:578` and the Template setter
/// `:115` — here `publish_at` stays `None`). File length for later
/// status transitions is the service layer's to resolve into
/// `Upload::set_status_with_length` and the `*_with_length` setters.
#[allow(clippy::ptr_arg)] // brief signature: growable template list, not a slice
pub fn add_files(
    templates: &mut Vec<Template>,
    uploads: &mut Vec<Upload>,
    files: &[PathBuf],
    fallback_account_id: Uuid,
    resolve_file_length: &dyn Fn(&Path) -> Option<u64>,
    consider_automation_dir: bool,
    now: NaiveDateTime,
) -> AddFilesResult {
    let mut result = AddFilesResult::default();
    let mut new_uploads: Vec<Upload> = Vec::new();

    for file in files {
        let matched_guid = get_template_for_file_path(templates, file, consider_automation_dir)
            .map(|template| template.guid);
        let template_index = matched_guid
            .and_then(|guid| templates.iter().position(|template| template.guid == guid))
            .or_else(|| templates.iter().position(|template| template.is_default));

        let file_path = file.to_string_lossy().into_owned();
        let file_length = resolve_file_length(file).unwrap_or(0);
        let title = crate::domain::upload::default_title_for_path(&file_path);
        let (account_id, initial_status) = match template_index {
            Some(index) => {
                let template = &templates[index];
                let status = if consider_automation_dir {
                    // C# reads AutomationSettings.AddWithStatus directly;
                    // a missing settings object (impossible for C#
                    // templates built by its constructors) falls back to
                    // the parameterless-constructor status ReadyForUpload.
                    template
                        .automation_settings
                        .as_ref()
                        .map(|settings| settings.add_with_status)
                        .unwrap_or(UplStatus::ReadyForUpload)
                } else {
                    UplStatus::ReadyForUpload
                };
                (template.youtube_account_id, status)
            }
            None => (fallback_account_id, UplStatus::ReadyForUpload),
        };

        // Mirrors the C# Upload constructors' initialize() (Upload.cs:
        // 495-511): fields set directly (no status-setter side effects),
        // default title, then verify-and-pause on the initialized values
        // — before any template values are copied — with the injected
        // on-disk length (0 when the resolver reports a missing file,
        // as the C# FileLength getter would read).
        let mut upload = Upload {
            guid: Uuid::new_v4(),
            created: now,
            last_modified: now,
            upload_start: None,
            upload_end: None,
            file_path,
            thumbnail_file_path: None,
            playlist_id: None,
            template_id: None,
            status: initial_status,
            status_on_deserialization: None,
            publish_at: None,
            status_information: Vec::new(),
            title,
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
            youtube_account_id: account_id,
        };
        upload.verify_and_set_upload_status(file_length);

        if let Some(index) = template_index {
            result.template_auto_added = true;
            let upload_guid = upload.guid;
            // Account match holds by construction (the upload account
            // was taken from this template). Filename-only placeholders:
            // the .txt body is the service layer's to inject by
            // re-applying or pre-reading (see apply_to_upload).
            let _ = templates[index].apply_to_upload(&mut upload, now, "");
            // Post-copy re-check with the resolved length (see the
            // deviation note in this function's doc): never un-pauses,
            // only forces Paused when the copied values now fail.
            upload.verify_and_set_upload_status(file_length);
            templates[index].upload_ids.push(upload_guid);
        }
        new_uploads.push(upload);
    }

    if consider_automation_dir {
        result.start_auto_upload = new_uploads.iter().any(|upload| {
            upload
                .template_id
                .and_then(|template_id| {
                    templates
                        .iter()
                        .find(|template| template.guid == template_id)
                })
                .map(|template| {
                    template.enable_automation
                        && template
                            .automation_settings
                            .as_ref()
                            .map(|settings| settings.start_uploading_after_add)
                            .unwrap_or(false)
                })
                .unwrap_or(false)
        });
    }

    uploads.extend(new_uploads);
    result
}

/// Deletes the uploads matched by `predicate`, mirroring
/// `UploadList.DeleteUploads` (`UploadList.cs:261-304`): with
/// `keep_last_per_template`, the last upload of each template (in list
/// order) is exempt. Removed non-Finished uploads are detached from
/// their template's `upload_ids`; removed Finished uploads stay in the
/// template's list. Returns the removed upload ids in list order.
///
/// The C# fallback-thumbnail file deletion (`UploadList.cs:292-295`) is
/// a filesystem side effect owned by the caller/service layer and is
/// not performed here.
#[allow(clippy::ptr_arg)] // brief signature: growable upload/template lists
pub fn delete_uploads<F>(
    uploads: &mut Vec<Upload>,
    templates: &mut Vec<Template>,
    mut predicate: F,
    keep_last_per_template: bool,
) -> Vec<Uuid>
where
    F: FnMut(&Upload) -> bool,
{
    // Keep-last pre-pass (UploadList.cs:264-276): the last upload of each
    // template in list order is exempt; template-less uploads never are.
    // ContainsValue is by upload identity in C#; guids are the identity
    // here. The caller's predicate runs first for every upload, matching
    // TinyHelpers.PredicateAnd's operand order.
    let keep_last_guids: HashSet<Uuid> = if keep_last_per_template {
        let mut last_per_template: HashMap<Uuid, Uuid> = HashMap::new();
        for upload in uploads.iter() {
            if let Some(template_id) = upload.template_id {
                last_per_template.insert(template_id, upload.guid);
            }
        }
        last_per_template.values().copied().collect()
    } else {
        HashSet::new()
    };

    let mut removed: Vec<(Uuid, UplStatus, Option<Uuid>)> = Vec::new();
    uploads.retain(|upload| {
        let delete = predicate(upload) && !keep_last_guids.contains(&upload.guid);
        if delete {
            removed.push((upload.guid, upload.status, upload.template_id));
        }
        !delete
    });

    // Back-reference cleanup (UploadList.cs:283-290): a removed upload
    // that was not Finished detaches from its template (`Template =
    // null` removes it from the template's list); a Finished one stays
    // referenced there. List.Remove drops the first occurrence only.
    for (guid, status, template_id) in &removed {
        if *status == UplStatus::Finished {
            continue;
        }
        let Some(template_id) = template_id else {
            continue;
        };
        let Some(template) = templates
            .iter_mut()
            .find(|template| template.guid == *template_id)
        else {
            continue;
        };
        if let Some(position) = template.upload_ids.iter().position(|id| id == guid) {
            template.upload_ids.remove(position);
        }
    }

    removed.iter().map(|(guid, _, _)| *guid).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::automation_settings::AutomationSettings;
    use chrono::NaiveDate;

    const ACCT_A: &str = "8aa4ba25-5c5e-4206-86f1-9de211b34bd0";
    const ACCT_B: &str = "99999999-8888-7777-6666-555555555555";
    const T_DEV: &str = "d1111111-1111-4111-8111-111111111111";
    const T_NAME: &str = "d2222222-2222-4222-8222-222222222222";
    const T_FOLDER: &str = "d3333333-3333-4333-8333-333333333333";
    const T_FAR: &str = "d4444444-4444-4444-8444-444444444444";
    const T_NEAR: &str = "d5555555-5555-4555-8555-555555555555";
    const T_DEFAULT: &str = "d6666666-6666-4666-8666-666666666666";
    const U1: &str = "a1111111-1111-4111-8111-111111111111";
    const U2: &str = "b2222222-2222-4222-8222-222222222222";
    const U3: &str = "c3333333-3333-4333-8333-333333333333";
    const U4: &str = "e4444444-4444-4444-8444-444444444444";
    const U5: &str = "f5555555-5555-4555-8555-555555555555";

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }

    fn stamp() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2022, 3, 4)
            .unwrap()
            .and_hms_opt(5, 6, 7)
            .unwrap()
    }

    fn template(guid: &str, mode: TemplateMode) -> Template {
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
            template_mode: mode,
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
            youtube_account_id: uid(ACCT_A),
            enable_automation: false,
            automation_settings: None,
        }
    }

    fn upload(guid: &str, status: UplStatus, template_id: Option<Uuid>) -> Upload {
        Upload {
            guid: uid(guid),
            created: stamp(),
            last_modified: stamp(),
            upload_start: None,
            upload_end: None,
            file_path: "file.mkv".to_string(),
            thumbnail_file_path: None,
            playlist_id: None,
            template_id,
            status,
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
            youtube_account_id: uid(ACCT_A),
        }
    }

    fn deviating_template() -> Template {
        let mut template = template(T_DEV, TemplateMode::FolderBased);
        template.enable_automation = true;
        template.automation_settings = Some(AutomationSettings {
            deviating_folder_path: Some(r"C:\Watch".to_string()),
            ..AutomationSettings::default()
        });
        template
    }

    fn filename_template() -> Template {
        let mut template = template(T_NAME, TemplateMode::FileNameBased);
        template.part_of_file_name = Some("video".to_string());
        template
    }

    fn folder_template(guid: &str, root: &str) -> Template {
        let mut template = template(guid, TemplateMode::FolderBased);
        template.root_folder_path = Some(root.to_string());
        template
    }

    // --- get_template_for_file_path (TemplateList.cs:97-164) ---

    #[test]
    fn deviating_folder_beats_filename_and_folder_when_first() {
        let mut folder = folder_template(T_FOLDER, r"C:\Watch");
        folder.part_of_file_name = Some("video".to_string());
        let templates = vec![deviating_template(), filename_template(), folder];
        let found =
            get_template_for_file_path(&templates, Path::new(r"C:\Watch\myvideo.mkv"), true)
                .unwrap();
        assert_eq!(found.guid, uid(T_DEV));
    }

    #[test]
    fn filename_match_beats_earlier_folder_match_per_csharp_asymmetry() {
        // Folder matches are collected and only resolved after the loop,
        // while a filename match returns immediately — even when the
        // folder template comes first (TemplateList.cs:131-163).
        let templates = vec![folder_template(T_FOLDER, r"C:\Root"), filename_template()];
        let found =
            get_template_for_file_path(&templates, Path::new(r"C:\Root\sub\myvideo.mkv"), true)
                .unwrap();
        assert_eq!(found.guid, uid(T_NAME));
    }

    #[test]
    fn earlier_filename_match_beats_later_deviating_template_per_csharp_loop_order() {
        // The C# loop checks deviating-folder, then filename, per template
        // in list order (TemplateList.cs:108-156): an earlier filename
        // template returns before a later deviating template is examined.
        // Only the folder-based result is deferred across the whole loop.
        let templates = vec![filename_template(), deviating_template()];
        let found =
            get_template_for_file_path(&templates, Path::new(r"C:\Watch\myvideo.mkv"), true)
                .unwrap();
        assert_eq!(found.guid, uid(T_NAME));
    }

    #[test]
    fn nearest_folder_based_ancestor_wins_and_tie_keeps_first() {
        let templates = vec![
            folder_template(T_FAR, r"C:\Root"),
            folder_template(T_NEAR, r"C:\Root\a"),
        ];
        let found =
            get_template_for_file_path(&templates, Path::new(r"C:\Root\a\b\video.mkv"), false)
                .unwrap();
        assert_eq!(found.guid, uid(T_NEAR));

        let templates = vec![
            folder_template(T_FAR, r"C:\Root"),
            folder_template(T_NEAR, r"C:\Root"),
        ];
        let found =
            get_template_for_file_path(&templates, Path::new(r"C:\Root\a\video.mkv"), false)
                .unwrap();
        assert_eq!(found.guid, uid(T_FAR));
    }

    #[test]
    fn deviating_folder_requires_consider_flag_and_exact_parent() {
        let templates = vec![deviating_template()];
        // consider_automation_dir = false: deviating folder ignored.
        assert_eq!(
            get_template_for_file_path(&templates, Path::new(r"C:\Watch\video.mkv"), false),
            None
        );
        // Only the direct parent counts, not deeper descendants.
        assert_eq!(
            get_template_for_file_path(&templates, Path::new(r"C:\Watch\sub\video.mkv"), true),
            None
        );
        assert_eq!(
            get_template_for_file_path(&templates, Path::new(r"C:\Watch\video.mkv"), true)
                .map(|t| t.guid),
            Some(uid(T_DEV))
        );
    }

    #[test]
    fn get_template_for_file_path_no_match_and_empty_path() {
        let templates = vec![folder_template(T_FOLDER, r"C:\Root")];
        assert_eq!(
            get_template_for_file_path(&templates, Path::new(r"C:\Else\video.mkv"), true),
            None
        );
        // C# throws ArgumentException for a blank path; the pure port
        // returns None instead (documented deviation).
        assert_eq!(
            get_template_for_file_path(&templates, Path::new(""), true),
            None
        );
        assert_eq!(get_default_template(&templates), None);
    }

    // --- add_files (UploadList.cs:189-259) ---

    fn automation_folder_template() -> Template {
        let mut template = folder_template(T_FOLDER, r"C:\Root");
        template.title = Some("T #0#".to_string());
        template.enable_automation = true;
        template.automation_settings = Some(AutomationSettings {
            add_with_status: UplStatus::Paused,
            start_uploading_after_add: true,
            ..AutomationSettings::default()
        });
        template
    }

    #[test]
    fn add_files_matched_template_with_automation_uses_add_with_status() {
        let mut templates = vec![automation_folder_template()];
        let mut uploads = Vec::new();
        let result = add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Root\clip #alpha#.mkv")],
            uid(ACCT_B),
            &|_| None,
            true,
            stamp(),
        );
        assert!(result.template_auto_added);
        assert!(result.start_auto_upload);
        assert_eq!(uploads.len(), 1);
        let upload = &uploads[0];
        assert_eq!(upload.template_id, Some(uid(T_FOLDER)));
        assert_eq!(upload.youtube_account_id, uid(ACCT_A));
        assert_eq!(upload.status, UplStatus::Paused);
        assert_eq!(upload.title, "T alpha");
        assert_eq!(templates[0].upload_ids, vec![upload.guid]);
    }

    #[test]
    fn add_files_without_automation_consideration_starts_ready_and_no_auto_upload() {
        let mut templates = vec![automation_folder_template()];
        let mut uploads = Vec::new();
        let result = add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Root\clip.mkv")],
            uid(ACCT_B),
            &|_| None,
            false,
            stamp(),
        );
        assert!(result.template_auto_added);
        assert!(!result.start_auto_upload);
        assert_eq!(uploads[0].status, UplStatus::ReadyForUpload);
        assert_eq!(uploads[0].template_id, Some(uid(T_FOLDER)));
    }

    #[test]
    fn add_files_falls_back_to_default_template() {
        let mut default = folder_template(T_DEFAULT, r"C:\Root");
        default.is_default = true;
        default.title = Some("DefaultTitle".to_string());
        default.enable_automation = true;
        default.automation_settings = Some(AutomationSettings {
            add_with_status: UplStatus::Stopped,
            ..AutomationSettings::default()
        });
        let mut templates = vec![default];
        let mut uploads = Vec::new();
        let result = add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Else\loose.mkv")],
            uid(ACCT_B),
            &|_| None,
            true,
            stamp(),
        );
        assert!(result.template_auto_added);
        assert!(!result.start_auto_upload);
        assert_eq!(uploads[0].template_id, Some(uid(T_DEFAULT)));
        assert_eq!(uploads[0].status, UplStatus::Stopped);
        assert_eq!(uploads[0].title, "DefaultTitle");
    }

    #[test]
    fn add_files_bare_upload_with_fallback_account_when_no_template() {
        let mut templates = vec![folder_template(T_FOLDER, r"C:\Root")];
        let mut uploads = Vec::new();
        let result = add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Else\loose.mkv")],
            uid(ACCT_B),
            &|_| None,
            false,
            stamp(),
        );
        assert!(!result.template_auto_added);
        assert!(!result.start_auto_upload);
        assert_eq!(uploads.len(), 1);
        let upload = &uploads[0];
        assert_eq!(upload.template_id, None);
        assert_eq!(upload.youtube_account_id, uid(ACCT_B));
        assert_eq!(upload.status, UplStatus::ReadyForUpload);
        assert_eq!(upload.title, "loose");
        assert_eq!(upload.visibility, Visibility::Private);
        assert!(templates[0].upload_ids.is_empty());
    }

    #[test]
    fn add_files_preserves_caller_order_and_sets_flags_for_mixed_files() {
        let mut templates = vec![folder_template(T_FOLDER, r"C:\Root")];
        let mut uploads = Vec::new();
        // Deliberately not alphabetical: add_files must not sort.
        let files = vec![
            PathBuf::from(r"C:\Root\second.mkv"),
            PathBuf::from(r"C:\Else\first.mkv"),
        ];
        let result = add_files(
            &mut templates,
            &mut uploads,
            &files,
            uid(ACCT_B),
            &|_| None,
            false,
            stamp(),
        );
        assert!(result.template_auto_added);
        assert!(!result.start_auto_upload);
        assert_eq!(uploads.len(), 2);
        assert_eq!(uploads[0].file_path, r"C:\Root\second.mkv");
        assert_eq!(uploads[1].file_path, r"C:\Else\first.mkv");
        assert_eq!(uploads[0].template_id, Some(uid(T_FOLDER)));
        assert_eq!(uploads[0].title, "second");
        assert_eq!(uploads[1].template_id, None);
    }

    #[test]
    fn add_files_creation_verifies_default_title_before_template_copy() {
        // C# Upload constructor verifies the initialized upload (default
        // title = file-name stem) before the Template setter copies
        // template values (Upload.cs:495-511 followed by :91-129), so an
        // over-long file name pauses the upload even when the template
        // title itself would be valid — and placeholders are not rechecked.
        let long_stem = "a".repeat(101);
        let long_file = format!(r"C:\Else\{long_stem}.mkv");
        let mut templates: Vec<Template> = Vec::new();
        let mut uploads = Vec::new();
        add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(&long_file)],
            uid(ACCT_B),
            &|_| None,
            false,
            stamp(),
        );
        assert_eq!(uploads[0].status, UplStatus::Paused);
        assert_eq!(uploads[0].title.len(), 101);

        let mut with_title = folder_template(T_FOLDER, r"C:\Root");
        with_title.title = Some("Short".to_string());
        let mut templates = vec![with_title];
        let mut uploads = Vec::new();
        let long_root_file = format!(r"C:\Root\{long_stem}.mkv");
        add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(&long_root_file)],
            uid(ACCT_B),
            &|_| None,
            false,
            stamp(),
        );
        assert_eq!(uploads[0].title, "Short");
        assert_eq!(uploads[0].status, UplStatus::Paused);
    }

    #[test]
    fn add_files_empty_file_list_is_noop() {
        let mut templates: Vec<Template> = Vec::new();
        let mut uploads = Vec::new();
        let result = add_files(
            &mut templates,
            &mut uploads,
            &[],
            uid(ACCT_B),
            &|_| None,
            true,
            stamp(),
        );
        assert_eq!(result, AddFilesResult::default());
        assert!(uploads.is_empty());
    }

    #[test]
    fn add_files_oversized_resolved_length_creates_upload_paused() {
        // Fix round 1, finding 1: the injected resolver feeds the
        // creation-time verify (C# initialize() reading the real
        // FileLength, Upload.cs:510 + BUG-26), so a >125 GiB file is
        // created Paused instead of ReadyForUpload. Bare and templated
        // paths both pause; exactly-at-limit does not.
        use crate::domain::upload::FILE_SIZE_LIMIT;

        let mut templates: Vec<Template> = Vec::new();
        let mut uploads = Vec::new();
        add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Else\huge.mkv")],
            uid(ACCT_B),
            &|_| Some(FILE_SIZE_LIMIT + 1),
            false,
            stamp(),
        );
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads[0].status, UplStatus::Paused);
        assert_eq!(uploads[0].template_id, None);

        let mut templates = vec![folder_template(T_FOLDER, r"C:\Root")];
        let mut uploads = Vec::new();
        add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Root\huge.mkv")],
            uid(ACCT_B),
            &|_| Some(FILE_SIZE_LIMIT + 1),
            false,
            stamp(),
        );
        assert_eq!(uploads[0].status, UplStatus::Paused);
        assert_eq!(uploads[0].template_id, Some(uid(T_FOLDER)));

        let mut templates: Vec<Template> = Vec::new();
        let mut uploads = Vec::new();
        add_files(
            &mut templates,
            &mut uploads,
            &[PathBuf::from(r"C:\Else\huge.mkv")],
            uid(ACCT_B),
            &|_| Some(FILE_SIZE_LIMIT),
            false,
            stamp(),
        );
        assert_eq!(uploads[0].status, UplStatus::ReadyForUpload);
    }

    // --- delete_uploads (UploadList.cs:261-304) ---

    fn delete_fixture() -> (Vec<Upload>, Vec<Template>) {
        let mut t1 = template(T_FOLDER, TemplateMode::FolderBased);
        t1.upload_ids = vec![uid(U1), uid(U2)];
        let mut t2 = template(T_FAR, TemplateMode::FolderBased);
        t2.upload_ids = vec![uid(U4), uid(U5)];
        let uploads = vec![
            upload(U1, UplStatus::Finished, Some(uid(T_FOLDER))),
            upload(U2, UplStatus::ReadyForUpload, Some(uid(T_FOLDER))),
            upload(U3, UplStatus::Finished, None),
            upload(U4, UplStatus::ReadyForUpload, Some(uid(T_FAR))),
            upload(U5, UplStatus::Paused, Some(uid(T_FAR))),
        ];
        (uploads, vec![t1, t2])
    }

    fn guids(uploads: &[Upload]) -> Vec<Uuid> {
        uploads.iter().map(|upload| upload.guid).collect()
    }

    #[test]
    fn delete_uploads_finished_predicate_keeps_finished_in_template_lists() {
        // RemoveUploadsTests.RemoveFinishedAllTemplates semantics: finished
        // uploads leave the upload list but, when they have a template,
        // stay referenced from that template.
        let (mut uploads, mut templates) = delete_fixture();
        let removed = delete_uploads(
            &mut uploads,
            &mut templates,
            |upload| upload.status == UplStatus::Finished,
            false,
        );
        assert_eq!(removed, vec![uid(U1), uid(U3)]);
        assert_eq!(guids(&uploads), vec![uid(U2), uid(U4), uid(U5)]);
        assert_eq!(templates[0].upload_ids, vec![uid(U1), uid(U2)]);
        assert_eq!(templates[1].upload_ids, vec![uid(U4), uid(U5)]);
    }

    #[test]
    fn delete_uploads_all_detaches_non_finished_from_templates() {
        // RemoveUploadsTests.RemoveAll semantics: only a finished upload
        // with a template remains referenced from its template.
        let (mut uploads, mut templates) = delete_fixture();
        let removed = delete_uploads(&mut uploads, &mut templates, |_| true, false);
        assert_eq!(removed, vec![uid(U1), uid(U2), uid(U3), uid(U4), uid(U5)]);
        assert!(uploads.is_empty());
        assert_eq!(templates[0].upload_ids, vec![uid(U1)]);
        assert!(templates[1].upload_ids.is_empty());
    }

    #[test]
    fn delete_uploads_ready_for_upload_detaches_removed_from_templates() {
        // RemoveUploadsTests.RemoveReadyForUploadAllTemplates semantics.
        let (mut uploads, mut templates) = delete_fixture();
        let removed = delete_uploads(
            &mut uploads,
            &mut templates,
            |upload| upload.status == UplStatus::ReadyForUpload,
            false,
        );
        assert_eq!(removed, vec![uid(U2), uid(U4)]);
        assert_eq!(guids(&uploads), vec![uid(U1), uid(U3), uid(U5)]);
        assert_eq!(templates[0].upload_ids, vec![uid(U1)]);
        assert_eq!(templates[1].upload_ids, vec![uid(U5)]);
    }

    #[test]
    fn delete_uploads_keep_last_per_template_exempts_last_upload() {
        let (mut uploads, mut templates) = delete_fixture();
        let removed = delete_uploads(&mut uploads, &mut templates, |_| true, true);
        // Last per template in list order: U2 (T_FOLDER) and U5 (T_FAR).
        assert_eq!(removed, vec![uid(U1), uid(U3), uid(U4)]);
        assert_eq!(guids(&uploads), vec![uid(U2), uid(U5)]);
        // U1 was Finished, so it stays in T_FOLDER even though removed;
        // U4 was ReadyForUpload and detaches from T_FAR.
        assert_eq!(templates[0].upload_ids, vec![uid(U1), uid(U2)]);
        assert_eq!(templates[1].upload_ids, vec![uid(U5)]);
    }

    #[test]
    fn delete_uploads_no_match_leaves_everything_unchanged() {
        let (mut uploads, mut templates) = delete_fixture();
        let before_uploads = uploads.clone();
        let before_templates = templates.clone();
        let removed = delete_uploads(&mut uploads, &mut templates, |_| false, true);
        assert!(removed.is_empty());
        assert_eq!(uploads, before_uploads);
        assert_eq!(templates, before_templates);
    }
}
