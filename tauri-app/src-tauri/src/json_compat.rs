//! Minimal spike models for read-compat verification only.
//!
//! WARNING — do not write back with these types: they model only a subset of
//! the real JSON fields (e.g. `TemplateEntry` omits title/tags/schedule and
//! other fields), so serializing an entry silently drops every unmodeled
//! field. Token-bearing fields (e.g. `YoutubeAccountEntry` refresh tokens)
//! must never be passed to the frontend, emitted as events, or written to
//! logs. These types are provisional spike types until the Phase 1 full
//! model replaces them.

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountListFile {
    pub youtube_accounts: Vec<YoutubeAccountEntry>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeAccountEntry {
    pub guid: String,
    pub name: String,
    pub refresh_token: Option<String>,
    pub refresh_token_custom_api_credentials: Option<String>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateListFile {
    pub templates: Vec<TemplateEntry>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateEntry {
    pub guid: String,
    pub created: chrono::DateTime<chrono::FixedOffset>,
    pub name: String,
    pub visibility: String,
    pub playlist: Option<String>,
    pub youtube_account: Option<String>,
}

pub fn load_account_list(
    path: &std::path::Path,
) -> Result<AccountListFile, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn load_template_list(
    path: &std::path::Path,
) -> Result<TemplateListFile, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

pub const KNOWN_DATA_FILES: [&str; 7] = [
    "settings.json",
    "accountlist.json",
    "playlistlist.json",
    "templatelist.json",
    "uploads.json",
    "uploadlist.json",
    "uploadprogress.json",
];

pub fn ensure_first_write_backup(
    dir: &std::path::Path,
    stamp: &str,
) -> std::io::Result<Option<std::path::PathBuf>> {
    let marker = dir.join(".vidup-tauri-backup-done");
    if marker.exists() {
        return Ok(None);
    }

    let parent = dir.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "data dir has no parent folder",
        )
    })?;
    let dir_name = dir.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "data dir has no file name",
        )
    })?;

    let existing: Vec<&str> = KNOWN_DATA_FILES
        .iter()
        .copied()
        .filter(|name| dir.join(name).exists())
        .collect();

    if existing.is_empty() {
        std::fs::write(&marker, "")?;
        return Ok(None);
    }

    let backup_dir = parent.join(format!("{}.backup-{stamp}", dir_name.to_string_lossy()));
    std::fs::create_dir_all(&backup_dir)?;
    for name in &existing {
        std::fs::copy(dir.join(name), backup_dir.join(name))?;
    }

    std::fs::write(&marker, "")?;
    Ok(Some(backup_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn fixture_dir(name: &str) -> PathBuf {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../VidUp.Test/TestConfigs"
        ))
        .join(name)
    }

    #[test]
    fn loads_account_fixture_with_exact_guid() {
        let path = fixture_dir("BasicTests_AddUploadWithoutTemplateMatch").join("accountlist.json");
        let file = load_account_list(&path).unwrap();
        assert_eq!(file.youtube_accounts.len(), 1);
        assert_eq!(file.youtube_accounts[0].guid, "8aa4ba25-5c5e-4206-86f1-9de211b34bd0");
        assert_eq!(file.youtube_accounts[0].name, "DefaultAccount");
        assert_eq!(file.youtube_accounts[0].refresh_token, None);
    }

    #[test]
    fn loads_template_fixture_refs_and_offset() {
        let path = fixture_dir("BasicTests_AddUploadWithoutTemplateMatch").join("templatelist.json");
        let file = load_template_list(&path).unwrap();
        assert_eq!(file.templates.len(), 1);
        let template = &file.templates[0];
        assert_eq!(template.guid, "61ed37cf-2e7c-4f98-8348-9b469a76fc66");
        assert_eq!(template.name, "First Template");
        assert_eq!(template.visibility, "Private");
        assert_eq!(template.playlist.as_deref(), Some("FirstPlaylistId"));
        assert_eq!(template.youtube_account.as_deref(), Some("8aa4ba25-5c5e-4206-86f1-9de211b34bd0"));
        assert_eq!(template.created.offset().local_minus_utc(), 2 * 3600);
    }

    #[test]
    fn template_roundtrip_keeps_id_string_refs() {
        let path = fixture_dir("BasicTests_AddUploadWithoutTemplateMatch").join("templatelist.json");
        let original: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let file = load_template_list(&path).unwrap();
        let written: serde_json::Value = serde_json::to_value(&file).unwrap();
        // フィクスチャの必須キー（guid/playlists参照）が欠落していないこと
        assert_eq!(written["templates"][0]["playlist"], original["templates"][0]["playlist"]);
        assert_eq!(written["templates"][0]["youtubeAccount"], original["templates"][0]["youtubeAccount"]);
    }

    #[test]
    fn truncated_uploads_fixture_is_error_not_panic() {
        let path = fixture_dir("BrokenJson_TruncatedUploads").join("uploads.json");
        let result: Result<serde_json::Value, _> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap());
        assert!(result.is_err());
    }

    #[test]
    fn first_call_copies_existing_known_files_and_marks_done() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("VidUp");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("accountlist.json"), "{}").unwrap();
        std::fs::write(data.join("unknown.txt"), "keep-out").unwrap();

        let backup = ensure_first_write_backup(&data, "20261210-120000").unwrap().unwrap();
        assert!(backup.ends_with("VidUp.backup-20261210-120000"));
        assert_eq!(std::fs::read_to_string(backup.join("accountlist.json")).unwrap(), "{}");
        assert!(!backup.join("unknown.txt").exists());

        assert!(ensure_first_write_backup(&data, "20261210-120001").unwrap().is_none());
    }

    #[test]
    fn no_known_files_creates_no_backup_dir_but_marks_done() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("VidUp");
        std::fs::create_dir(&data).unwrap();

        assert!(ensure_first_write_backup(&data, "20261210-120000").unwrap().is_none());
        assert!(!dir.path().join("VidUp.backup-20261210-120000").exists());
        assert!(data.join(".vidup-tauri-backup-done").exists());
    }
}
