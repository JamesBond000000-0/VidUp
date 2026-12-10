//! Atomic file writes: tmp file in the same folder, one-generation
//! `.bak` rotation, rename over the destination (mirrors the C#
//! `AtomicFileWriter`, BUG-01).

use crate::persistence::PersistenceError;
use crate::persistence::paths::{bak_path, tmp_path};
use serde::Serialize;
use std::io::Write;
use std::path::Path;

/// Write `content` to `path` atomically: write `<path>.tmp` in the
/// same folder, flush + sync, copy the previous destination to
/// `<path>.bak` (one generation, overwrite), then rename the tmp
/// file over the destination. Deviation from C#'s `File.Replace`:
/// the copy + `std::fs::rename` pair is used instead of
/// `ReplaceFileW`; a crash in the window is covered by the Task 8
/// `.bak` load fallback. On any error the tmp file is removed on a
/// best-effort basis and the original error returned; the
/// destination is untouched unless the rename already happened.
pub fn write_text_atomic(path: &Path, content: &str) -> Result<(), PersistenceError> {
    let tmp = tmp_path(path);
    let result = write_text_inner(path, &tmp, content.as_bytes());
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn write_text_inner(path: &Path, tmp: &Path, bytes: &[u8]) -> Result<(), PersistenceError> {
    {
        let mut file = std::fs::File::create(tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if path.exists() {
        std::fs::copy(path, bak_path(path))?;
    }
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// Serialize `value` with `serde_json::to_string_pretty` (2-space)
/// and write it atomically. Serialization happens fully in memory
/// first, so a failing `Serialize` impl never touches the
/// destination or leaves a tmp file behind.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), PersistenceError> {
    let content = serde_json::to_string_pretty(value)?;
    write_text_atomic(path, &content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::paths::{bak_path, tmp_path};
    use serde::Serialize;
    use std::path::PathBuf;

    struct AlwaysFails;

    impl Serialize for AlwaysFails {
        fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            Err(serde::ser::Error::custom("boom"))
        }
    }

    #[test]
    fn first_write_creates_file_without_bak_or_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let file: PathBuf = dir.path().join("uploads.json");
        write_text_atomic(&file, "v1").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "v1");
        assert!(!bak_path(&file).exists());
        assert!(!tmp_path(&file).exists());
    }

    #[test]
    fn second_write_rotates_previous_content_to_bak() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("uploads.json");
        write_text_atomic(&file, "v1").unwrap();
        write_text_atomic(&file, "v2").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "v2");
        assert_eq!(std::fs::read_to_string(bak_path(&file)).unwrap(), "v1");
        assert!(!tmp_path(&file).exists());

        write_text_atomic(&file, "v3").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "v3");
        assert_eq!(std::fs::read_to_string(bak_path(&file)).unwrap(), "v2");
    }

    #[test]
    fn failed_json_serialize_leaves_dest_untouched_and_no_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("uploads.json");
        write_text_atomic(&file, "original").unwrap();

        let result = write_json_atomic(&file, &AlwaysFails);
        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "original");
        assert!(!tmp_path(&file).exists());
        assert!(!bak_path(&file).exists());
    }

    #[test]
    fn write_json_atomic_uses_two_space_pretty_layout() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        write_json_atomic(&file, &serde_json::json!({"a": 1})).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\n  \"a\": 1\n}");
    }

    #[test]
    fn write_into_missing_directory_errors_without_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nope").join("uploads.json");
        let result = write_text_atomic(&file, "v1");
        assert!(result.is_err());
        assert!(!tmp_path(&file).exists());
    }
}
