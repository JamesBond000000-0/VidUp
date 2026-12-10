//! First-write backup of an existing data folder (migrated from the
//! Phase 0 spike `json_compat.rs`, same marker semantics).

use crate::persistence::PersistenceError;
use std::path::{Path, PathBuf};

/// The seven data files the first-write backup copies (Phase 0
/// `KNOWN_DATA_FILES`, same list and order).
pub const KNOWN_DATA_FILES: [&str; 7] = [
    "settings.json",
    "accountlist.json",
    "playlistlist.json",
    "templatelist.json",
    "uploads.json",
    "uploadlist.json",
    "uploadprogress.json",
];

/// Marker file created inside the data dir once the first-write
/// backup has run.
pub const BACKUP_DONE_MARKER: &str = ".vidup-tauri-backup-done";

fn validate_stamp(stamp: &str) -> Result<(), PersistenceError> {
    let valid = !stamp.is_empty()
        && stamp
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
    if valid {
        Ok(())
    } else {
        Err(PersistenceError::InvalidInput(format!(
            "backup stamp {stamp:?} must match [A-Za-z0-9_-]+"
        )))
    }
}

/// Before the Tauri app writes back into an existing data folder for
/// the first time, copy any existing known data files to
/// `<dir-name>.backup-<stamp>` next to the folder, then leave an
/// empty `.vidup-tauri-backup-done` marker in the data dir. Later
/// calls (marker present) return `Ok(None)` without doing anything;
/// with no known files present no backup dir is created but the
/// marker is still written. `stamp` must match `[A-Za-z0-9_-]+`.
pub fn ensure_first_write_backup(
    dir: &Path,
    stamp: &str,
) -> Result<Option<PathBuf>, PersistenceError> {
    validate_stamp(stamp)?;
    let marker = dir.join(BACKUP_DONE_MARKER);
    if marker.exists() {
        return Ok(None);
    }

    let parent = dir.parent().ok_or_else(|| {
        PersistenceError::InvalidInput("data dir has no parent folder".to_string())
    })?;
    let dir_name = dir
        .file_name()
        .ok_or_else(|| PersistenceError::InvalidInput("data dir has no file name".to_string()))?;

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

    #[test]
    fn first_call_copies_existing_known_files_and_marks_done() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("VidUp");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("accountlist.json"), "{}").unwrap();
        std::fs::write(data.join("unknown.txt"), "keep-out").unwrap();

        let backup = ensure_first_write_backup(&data, "20261210-120000")
            .unwrap()
            .unwrap();
        assert!(backup.ends_with("VidUp.backup-20261210-120000"));
        assert_eq!(
            std::fs::read_to_string(backup.join("accountlist.json")).unwrap(),
            "{}"
        );
        assert!(!backup.join("unknown.txt").exists());

        assert!(
            ensure_first_write_backup(&data, "20261210-120001")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn no_known_files_creates_no_backup_dir_but_marks_done() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("VidUp");
        std::fs::create_dir(&data).unwrap();

        assert!(
            ensure_first_write_backup(&data, "20261210-120000")
                .unwrap()
                .is_none()
        );
        assert!(!dir.path().join("VidUp.backup-20261210-120000").exists());
        assert!(data.join(".vidup-tauri-backup-done").exists());
    }

    #[test]
    fn stamp_validation_rejects_path_traversal_and_other_bad_stamps() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("VidUp");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("accountlist.json"), "{}").unwrap();

        for bad in ["../evil", "", "a/b", "a b", "a.b", "..", "a\\b"] {
            let result = ensure_first_write_backup(&data, bad);
            assert!(
                matches!(
                    result,
                    Err(crate::persistence::PersistenceError::InvalidInput(_))
                ),
                "stamp {bad:?} must be rejected, got {result:?}"
            );
        }
        // Rejected stamps must not have created the done marker.
        assert!(!data.join(".vidup-tauri-backup-done").exists());

        // Letters, digits, underscore and dash are accepted.
        assert!(
            ensure_first_write_backup(&data, "Abc_123-x")
                .unwrap()
                .is_some()
        );
    }
}
