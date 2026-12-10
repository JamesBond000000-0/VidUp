//! File tracer (port of `VidUp.Utils/Tracer.cs`).
//!
//! Instance-based equivalent of the C# static `Tracer`: `init`
//! snapshots the trace settings plus the data directory, and the
//! trace file is opened lazily on the first eligible message
//! (creating the directory and pruning old files first, exactly
//! like C# `ensureInitialized`). Every entry point swallows all
//! failures — tracing must never crash the app (BUG-30). Calling
//! `trace` before `init`, or with tracing disabled, is a no-op.

use crate::domain::enums::TraceLevel;
use crate::domain::user_settings::UserSettings;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

struct TracerConfig {
    dir: PathBuf,
    enabled: bool,
    level: TraceLevel,
}

struct TracerInner {
    config: Option<TracerConfig>,
    writer: Option<BufWriter<File>>,
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Keeps the four newest trace files by name (the file created
/// afterwards brings the total to five). File names start with a
/// sortable timestamp, so ordering by name is ordering by age —
/// never rely on filesystem enumeration order (BUG-30). Best
/// effort: failures are ignored.
pub fn prune_old_trace_files(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name.starts_with("trace_") && name.ends_with(".txt")).then_some(name)
        })
        .collect();
    names.sort();
    let excess = names.len().saturating_sub(4);
    for name in &names[..excess] {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

fn open_trace_file(dir: &Path) -> std::io::Result<BufWriter<File>> {
    std::fs::create_dir_all(dir)?;
    prune_old_trace_files(dir);
    let name = format!(
        "trace_{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f")
    );
    Ok(BufWriter::new(File::create(
        dir.join(format!("{name}.txt")),
    )?))
}

/// The tracer handle held in `AppState`; clone the surrounding
/// `Arc<Tracer>` to share it with commands.
pub struct Tracer {
    inner: Mutex<TracerInner>,
}

impl Default for Tracer {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracer {
    /// An uninitialized tracer: `trace` is a no-op until `init`.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(TracerInner {
                config: None,
                writer: None,
            }),
        }
    }

    /// Snapshots `settings`' trace flag/level and the data
    /// directory, closing any open trace file. The file itself is
    /// created lazily on the first eligible message (C# parity),
    /// so re-calling `init` after a settings change takes effect
    /// from the next message.
    pub fn init(&self, settings: &UserSettings, data_dir: &Path) {
        let mut inner = lock_unpoisoned(&self.inner);
        inner.writer = None;
        inner.config = Some(TracerConfig {
            dir: data_dir.to_path_buf(),
            enabled: settings.trace,
            level: settings.trace_level,
        });
    }

    /// Writes a `Normal` message (C# `Tracer.Write(text)`).
    pub fn trace(&self, message: &str) {
        self.write_with_level(message, TraceLevel::Normal);
    }

    /// Writes a `Detailed` message (dropped at `Normal` level).
    pub fn trace_detailed(&self, message: &str) {
        self.write_with_level(message, TraceLevel::Detailed);
    }

    /// Writes `message` at `level` if tracing is enabled and the
    /// level passes the configured filter. Never panics.
    pub fn write_with_level(&self, message: &str, level: TraceLevel) {
        let mut inner = lock_unpoisoned(&self.inner);
        let Some(config) = inner.config.as_ref() else {
            return;
        };
        if !config.enabled {
            return;
        }
        if config.level == TraceLevel::Normal && level == TraceLevel::Detailed {
            return;
        }
        if inner.writer.is_none() {
            match open_trace_file(&config.dir) {
                Ok(writer) => inner.writer = Some(writer),
                Err(_) => return,
            }
        }
        let writer = inner.writer.as_mut().expect("writer just opened");
        let stamp = chrono::Local::now().format("%d.%m.%y %H:%M:%S%.3f");
        let _ = writeln!(writer, "{stamp}: {message}");
        // C# sets Trace.AutoFlush = true: every line hits disk.
        let _ = writer.flush();
    }

    /// Closes the current trace file (C# `Tracer.Close`); the
    /// configuration is kept, so the next eligible message opens
    /// a fresh file.
    pub fn close(&self) {
        lock_unpoisoned(&self.inner).writer = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::TraceLevel;
    use crate::domain::user_settings::UserSettings;
    use std::path::PathBuf;

    fn trace_file_names(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("trace_") && name.ends_with(".txt"))
            .collect();
        names.sort();
        names
    }

    fn enabled_settings(level: TraceLevel) -> UserSettings {
        UserSettings {
            trace: true,
            trace_level: level,
            ..UserSettings::default()
        }
    }

    #[test]
    fn uninitialized_trace_does_not_panic() {
        // Port of TracerTests.Write_WithoutSettings_DoesNotThrow:
        // tracing before init (or without settings) must be a no-op.
        let tracer = Tracer::new();
        tracer.trace("test without settings");
        tracer.trace_detailed("test without settings, detailed");
        tracer.close();
    }

    #[test]
    fn disabled_tracer_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir: PathBuf = tmp.path().join("data");
        let tracer = Tracer::new();
        tracer.init(&UserSettings::default(), &dir);
        tracer.trace("must not be written");
        tracer.trace_detailed("must not be written either");
        assert!(
            !dir.exists() || trace_file_names(&dir).is_empty(),
            "disabled tracer creates no trace file"
        );
    }

    #[test]
    fn enabled_tracer_writes_file_and_prunes_to_five_newest() {
        // Port of TracerTests.Write_WithTracingEnabled_DoesNotThrow
        // plus the prune-on-init behavior: at most the 4 newest
        // pre-existing files plus the newly created one remain.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("data");
        std::fs::create_dir(&dir).unwrap();
        let old_names = [
            "trace_2026-01-01_00-00-00-000.txt",
            "trace_2026-01-02_00-00-00-000.txt",
            "trace_2026-01-03_00-00-00-000.txt",
            "trace_2026-01-04_00-00-00-000.txt",
            "trace_2026-01-05_00-00-00-000.txt",
            "trace_2026-01-06_00-00-00-000.txt",
            "trace_2026-01-07_00-00-00-000.txt",
        ];
        // Scrambled creation order: pruning must sort by name.
        for name in old_names.iter().rev() {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        std::fs::write(dir.join("other.txt"), "x").unwrap();

        let tracer = Tracer::new();
        tracer.init(&enabled_settings(TraceLevel::Normal), &dir);
        tracer.trace("hello tracer");

        let names = trace_file_names(&dir);
        assert_eq!(names.len(), 5, "newest five trace files remain: {names:?}");
        for expected in &old_names[3..] {
            assert!(names.contains(&expected.to_string()), "{expected} kept");
        }
        for gone in &old_names[..3] {
            assert!(!names.contains(&gone.to_string()), "{gone} pruned");
        }
        assert!(dir.join("other.txt").exists(), "non-trace files untouched");

        // The new file carries the timestamped name and the line.
        let new_name = names
            .iter()
            .find(|name| !old_names.contains(&name.as_str()))
            .expect("one newly created trace file");
        assert_eq!(
            new_name.len(),
            "trace_2026-01-01_00-00-00-000.txt".len(),
            "file name is trace_yyyy-MM-dd_HH-mm-ss-fff.txt: {new_name}"
        );
        let content = std::fs::read_to_string(dir.join(new_name)).unwrap();
        assert!(
            content.contains(": hello tracer"),
            "line written with timestamp prefix: {content:?}"
        );
    }

    #[test]
    fn prune_old_trace_files_keeps_four_newest_by_name() {
        // Direct port of TracerTests.PruneOldTraceFiles_KeepsFourNewestByName.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let names = [
            "trace_2026-01-01_00-00-00-000.txt",
            "trace_2026-01-02_00-00-00-000.txt",
            "trace_2026-01-03_00-00-00-000.txt",
            "trace_2026-01-04_00-00-00-000.txt",
            "trace_2026-01-05_00-00-00-000.txt",
            "trace_2026-01-06_00-00-00-000.txt",
            "trace_2026-01-07_00-00-00-000.txt",
        ];
        for name in names.iter().rev() {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        std::fs::write(dir.join("other.txt"), "x").unwrap();

        prune_old_trace_files(&dir);

        assert_eq!(trace_file_names(&dir), names[3..].to_vec());
        assert!(dir.join("other.txt").exists());
    }

    #[test]
    fn detailed_messages_are_filtered_at_normal_level() {
        // C# Write(text, TraceLevel): Detailed messages are dropped
        // while the configured level is Normal.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("data");
        let tracer = Tracer::new();
        tracer.init(&enabled_settings(TraceLevel::Normal), &dir);
        tracer.trace_detailed("too verbose");
        assert!(
            !dir.exists() || trace_file_names(&dir).is_empty(),
            "detailed message filtered at Normal level"
        );

        tracer.init(&enabled_settings(TraceLevel::Detailed), &dir);
        tracer.trace_detailed("now visible");
        let names = trace_file_names(&dir);
        assert_eq!(names.len(), 1);
        let content = std::fs::read_to_string(dir.join(&names[0])).unwrap();
        assert!(content.contains(": now visible"), "{content:?}");
    }
}
