//! Storage paths: the data directory and its seven JSON files.

use std::path::{Path, PathBuf};

/// The seven persisted files in the data directory (plus the
/// directory itself). `.bak`/`.tmp` siblings are derived with
/// [`tmp_path`]/[`bak_path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths {
    pub dir: PathBuf,
    pub settings: PathBuf,
    pub account_list: PathBuf,
    pub playlist_list: PathBuf,
    pub template_list: PathBuf,
    pub uploads: PathBuf,
    pub upload_list: PathBuf,
    pub upload_progress: PathBuf,
}

impl StoragePaths {
    /// All seven files under `dir`, with their C# file names.
    pub fn from_dir(dir: PathBuf) -> Self {
        let join = |name: &str| dir.join(name);
        Self {
            settings: join("settings.json"),
            account_list: join("accountlist.json"),
            playlist_list: join("playlistlist.json"),
            template_list: join("templatelist.json"),
            uploads: join("uploads.json"),
            upload_list: join("uploadlist.json"),
            upload_progress: join("uploadprogress.json"),
            dir,
        }
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// The `.tmp` sibling used by the atomic writer (`<file>.tmp`).
pub fn tmp_path(path: &Path) -> PathBuf {
    append_suffix(path, ".tmp")
}

/// The one-generation `.bak` sibling (`<file>.bak`).
pub fn bak_path(path: &Path) -> PathBuf {
    append_suffix(path, ".bak")
}

/// `Documents\VidUp{suffix}` — the C# storage folder
/// (`Environment.SpecialFolder.MyDocuments` + `VidUp{suffix}`).
///
/// The Documents folder comes from the Known Folder API
/// (`SHGetKnownFolderPath(FOLDERID_Documents)` in
/// `os_windows::documents_known_folder`, mirroring .NET's
/// `Environment.GetFolderPath(SpecialFolder.MyDocuments)`, so
/// redirects are honored); only on failure does it fall back to
/// deriving from `USERPROFILE` (then `HOME`, then a relative
/// `Documents`). Tests pass an explicit dir via
/// [`StoragePaths::from_dir`] instead.
pub fn documents_data_dir(suffix: &str) -> PathBuf {
    if let Some(documents) = crate::os_windows::documents_known_folder() {
        return documents.join(format!("VidUp{suffix}"));
    }
    documents_data_dir_from(
        suffix,
        std::env::var_os("USERPROFILE").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

fn documents_data_dir_from(
    suffix: &str,
    user_profile: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    user_profile
        .or(home)
        .unwrap_or_default()
        .join("Documents")
        .join(format!("VidUp{suffix}"))
}

/// Folder suffix for the data folder: `VIDUP_FOLDER_SUFFIX` env
/// override, else `FolderSuffix` from `appsettings.json` next to the
/// executable, else `""` (documented deviation from C#, which throws
/// when the file or key is missing).
pub fn resolve_folder_suffix(exe_dir: &Path) -> String {
    resolve_folder_suffix_from(
        exe_dir,
        std::env::var_os("VIDUP_FOLDER_SUFFIX").map(|v| v.to_string_lossy().into_owned()),
    )
}

fn resolve_folder_suffix_from(exe_dir: &Path, env_override: Option<String>) -> String {
    if let Some(suffix) = env_override {
        return suffix;
    }
    let app_settings = exe_dir.join("appsettings.json");
    if let Ok(text) = std::fs::read_to_string(&app_settings) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(suffix) = value.get("FolderSuffix").and_then(|v| v.as_str()) {
                return suffix.to_string();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn from_dir_joins_the_seven_known_filenames() {
        let paths = StoragePaths::from_dir(PathBuf::from(r"C:\Data\VidUp"));
        assert_eq!(paths.dir, PathBuf::from(r"C:\Data\VidUp"));
        assert_eq!(
            paths.settings,
            PathBuf::from(r"C:\Data\VidUp\settings.json")
        );
        assert_eq!(
            paths.account_list,
            PathBuf::from(r"C:\Data\VidUp\accountlist.json")
        );
        assert_eq!(
            paths.playlist_list,
            PathBuf::from(r"C:\Data\VidUp\playlistlist.json")
        );
        assert_eq!(
            paths.template_list,
            PathBuf::from(r"C:\Data\VidUp\templatelist.json")
        );
        assert_eq!(paths.uploads, PathBuf::from(r"C:\Data\VidUp\uploads.json"));
        assert_eq!(
            paths.upload_list,
            PathBuf::from(r"C:\Data\VidUp\uploadlist.json")
        );
        assert_eq!(
            paths.upload_progress,
            PathBuf::from(r"C:\Data\VidUp\uploadprogress.json")
        );
    }

    #[test]
    fn tmp_and_bak_suffixes_append_to_the_full_file_name() {
        let file = PathBuf::from(r"C:\Data\VidUp\uploads.json");
        assert_eq!(
            tmp_path(&file),
            PathBuf::from(r"C:\Data\VidUp\uploads.json.tmp")
        );
        assert_eq!(
            bak_path(&file),
            PathBuf::from(r"C:\Data\VidUp\uploads.json.bak")
        );
    }

    #[test]
    fn documents_data_dir_and_folder_suffix_resolution() {
        // Exercises the env-parameterized internal helpers directly:
        // edition 2024 makes `env::set_var` unsafe, and unsafe stays
        // confined to os_windows.rs, so tests must not mutate env.
        let dir = tempfile::tempdir().unwrap();

        // No env override, no appsettings.json -> "" (documented
        // deviation from C#'s throw-on-missing).
        assert_eq!(resolve_folder_suffix_from(dir.path(), None), "");

        // appsettings.json FolderSuffix next to the exe.
        std::fs::write(
            dir.path().join("appsettings.json"),
            r#"{"FolderSuffix": "-Test"}"#,
        )
        .unwrap();
        assert_eq!(resolve_folder_suffix_from(dir.path(), None), "-Test");

        // Env override wins over appsettings.json.
        assert_eq!(
            resolve_folder_suffix_from(dir.path(), Some("-Env".to_string())),
            "-Env"
        );

        // Documents\VidUp{suffix} under the user profile.
        assert_eq!(
            documents_data_dir_from("", Some(PathBuf::from(r"C:\Users\tester")), None),
            PathBuf::from(r"C:\Users\tester\Documents\VidUp")
        );
        assert_eq!(
            documents_data_dir_from("-Test", Some(PathBuf::from(r"C:\Users\tester")), None),
            PathBuf::from(r"C:\Users\tester\Documents\VidUp-Test")
        );
        // HOME fallback when USERPROFILE is absent.
        assert_eq!(
            documents_data_dir_from("", None, Some(PathBuf::from(r"C:\home\tester"))),
            PathBuf::from(r"C:\home\tester\Documents\VidUp")
        );
    }
}
