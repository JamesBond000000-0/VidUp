//! Upload statistics: port of `VidUp.Youtube/UploadStats.cs` plus the
//! `UploadList` byte aggregates it consumes
//! (`VidUp.Business/UploadList.cs:63-145`).

use std::sync::{Mutex, MutexGuard};

use chrono::Duration;
use uuid::Uuid;

use crate::domain::enums::UplStatus;

/// `Constants.ByteMegaByteFactor` (VidUp.Utils `Constants.cs`).
pub const BYTE_MEGA_BYTE_FACTOR: i64 = 1024 * 1024;

/// One upload's contribution to the byte aggregates: the domain
/// `Upload` fields the C# aggregates read, plus the injected file
/// length (C# read it lazily from disk through `Upload.FileLength`),
/// the account's authenticated state (C# read it from the referenced
/// `YoutubeAccount`), and file existence (the resumable variants
/// require `File.Exists`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadStatView {
    pub guid: Uuid,
    pub status: UplStatus,
    pub file_length: i64,
    pub bytes_sent: i64,
    pub is_authenticated: bool,
    pub file_exists: bool,
}

fn included(view: &UploadStatView, ignore: &[Uuid]) -> bool {
    !ignore.contains(&view.guid)
}

/// Port of `UploadList.GetRemainingBytesOfFilesToUpload`: Ready and
/// Uploading uploads count (unauthenticated ones only while
/// Uploading); Ready adds its full length, Uploading adds the
/// unsent remainder.
pub fn get_remaining_bytes_of_files_to_upload(views: &[UploadStatView], ignore: &[Uuid]) -> i64 {
    views
        .iter()
        .filter(|view| included(view, ignore))
        .filter(|view| {
            matches!(
                view.status,
                UplStatus::ReadyForUpload | UplStatus::Uploading
            ) && (view.is_authenticated || view.status == UplStatus::Uploading)
        })
        .map(|view| match view.status {
            UplStatus::ReadyForUpload => view.file_length,
            _ => view.file_length - view.bytes_sent,
        })
        .sum()
}

/// Port of `UploadList.GetRemainingBytesOfFilesToUploadIncludingResumable`:
/// the remaining-bytes aggregate over Ready/Uploading/Stopped/Failed,
/// restricted to files that exist.
pub fn get_remaining_bytes_of_files_to_upload_including_resumable(
    views: &[UploadStatView],
    ignore: &[Uuid],
) -> i64 {
    views
        .iter()
        .filter(|view| included(view, ignore))
        .filter(|view| {
            matches!(
                view.status,
                UplStatus::ReadyForUpload
                    | UplStatus::Uploading
                    | UplStatus::Stopped
                    | UplStatus::Failed
            ) && (view.is_authenticated || view.status == UplStatus::Uploading)
        })
        .filter(|view| view.file_exists)
        .map(|view| match view.status {
            UplStatus::ReadyForUpload => view.file_length,
            _ => view.file_length - view.bytes_sent,
        })
        .sum()
}

/// Port of `UploadList.GetTotalBytesOfFilesToUpload`.
pub fn get_total_bytes_of_files_to_upload(views: &[UploadStatView], ignore: &[Uuid]) -> i64 {
    views
        .iter()
        .filter(|view| included(view, ignore))
        .filter(|view| {
            matches!(
                view.status,
                UplStatus::ReadyForUpload | UplStatus::Uploading
            ) && (view.is_authenticated || view.status == UplStatus::Uploading)
        })
        .map(|view| view.file_length)
        .sum()
}

/// Port of `UploadList.GetTotalBytesOfFilesToUploadIncludingResumable`.
pub fn get_total_bytes_of_files_to_upload_including_resumable(
    views: &[UploadStatView],
    ignore: &[Uuid],
) -> i64 {
    views
        .iter()
        .filter(|view| included(view, ignore))
        .filter(|view| {
            matches!(
                view.status,
                UplStatus::ReadyForUpload
                    | UplStatus::Uploading
                    | UplStatus::Stopped
                    | UplStatus::Failed
            ) && (view.is_authenticated || view.status == UplStatus::Uploading)
        })
        .map(|view| view.file_length)
        .sum()
}

/// Point-in-time copy of every `UploadStats` getter, carried by the
/// queue runner's stats-updated event (the C# handlers read the live
/// `UploadStats` object instead).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UploadStatsSnapshot {
    pub total_progress_percentage: f32,
    pub current_file_percent: i32,
    pub current_file_mb_left: i32,
    pub current_file_time_left: Option<Duration>,
    pub total_mb_left: i32,
    pub total_time_left: Option<Duration>,
    pub current_speed_in_bytes_per_second: i64,
    pub current_speed_in_kilo_bytes_per_second: i64,
}

#[derive(Debug)]
struct StatsInner {
    upload_finished: bool,
    resume_uploads: bool,
    current: Option<UploadStatView>,
    current_initial: i64,
    uploaded: Vec<Uuid>,
    total_file_length_to_send: i64,
    total_remaining: i64,
    total_processed: i64,
    total_bytes_sent: i64,
    current_remaining_left: i64,
    current_speed: i64,
}

impl Default for StatsInner {
    fn default() -> Self {
        Self {
            upload_finished: false,
            resume_uploads: false,
            current: None,
            current_initial: 0,
            uploaded: Vec::new(),
            total_file_length_to_send: 0,
            total_remaining: 0,
            total_processed: 0,
            total_bytes_sent: 0,
            current_remaining_left: 0,
            current_speed: 0,
        }
    }
}

/// Port of C# `UploadStats`. The C# `SemaphoreSlim statsGate` (shared
/// with the upload service's status transitions) becomes a single
/// internal mutex: every method locks it briefly and the guard's
/// drop releases it on every path, including panics (the BUG-06
/// gate-release invariant). The runner cross-signals bytes-sent
/// progress through [`UploadStats::update_current_bytes_sent`]
/// instead of C#'s live-object reads.
#[derive(Default)]
pub struct UploadStats {
    inner: Mutex<StatsInner>,
}

impl UploadStats {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(StatsInner::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, StatsInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// C# `Initialize`: adopts the upload list views and the resume
    /// flag, and snapshots the session totals.
    pub fn initialize(&self, views: &[UploadStatView], resume_uploads: bool) {
        let mut inner = self.lock();
        inner.resume_uploads = resume_uploads;
        inner.total_file_length_to_send = total_for(views, &[], resume_uploads);
        inner.total_remaining = remaining_for(views, &[], resume_uploads);
    }

    /// C# `NewUpload`: rolls the previous current upload into the
    /// processed totals (only its actually-sent bytes count, BUG-28)
    /// and makes `view` current.
    pub fn new_upload(&self, view: UploadStatView) {
        let mut inner = self.lock();
        if let Some(current) = inner.current.take() {
            // BUG-28: only the bytes actually sent count towards the
            // progress, never the failed upload's full length.
            inner.total_bytes_sent = inner
                .total_bytes_sent
                .saturating_add(current.bytes_sent.saturating_sub(inner.current_initial));
            inner.total_processed = inner.total_processed.saturating_add(current.file_length);
            inner.uploaded.push(current.guid);
        }
        inner.current_initial = view.bytes_sent;
        inner.current = Some(view);
    }

    /// C# `Update`: recomputes the remaining bytes and resets the
    /// processed totals when the session total changed (uploads
    /// added/removed/paused mid-session).
    pub fn update(&self, views: &[UploadStatView]) {
        let mut inner = self.lock();
        let resume = inner.resume_uploads;
        inner.current_remaining_left = remaining_for(views, &inner.uploaded, resume);

        // Check if an upload has been added, removed, paused, reset.
        let current_total =
            total_for(views, &inner.uploaded, resume).saturating_add(inner.total_processed);
        if current_total != inner.total_file_length_to_send {
            inner.total_file_length_to_send = total_for(views, &inner.uploaded, resume);
            inner.total_remaining = remaining_for(views, &inner.uploaded, resume);
            inner.current_initial = inner.current.map(|current| current.bytes_sent).unwrap_or(0);
            inner.total_processed = 0;
            inner.total_bytes_sent = 0;
        }
    }

    /// Refreshes the current upload's bytes-sent (the runner's
    /// stand-in for C#'s live `Upload.BytesSent` reads).
    pub fn update_current_bytes_sent(&self, bytes_sent: i64) {
        let mut inner = self.lock();
        if let Some(current) = &mut inner.current {
            current.bytes_sent = bytes_sent;
        }
    }

    /// C# `CurrentSpeedInBytesPerSecond` setter.
    pub fn set_current_speed_in_bytes_per_second(&self, value: i64) {
        self.lock().current_speed = value;
    }

    pub fn set_upload_finished(&self, finished: bool) {
        self.lock().upload_finished = finished;
    }

    pub fn set_resume_uploads(&self, resume_uploads: bool) {
        self.lock().resume_uploads = resume_uploads;
    }

    pub fn total_progress_percentage(&self) -> f32 {
        progress_of(&self.lock())
    }

    pub fn current_file_time_left(&self) -> Option<Duration> {
        current_time_left_of(&self.lock())
    }

    pub fn current_file_mb_left(&self) -> i32 {
        self.lock()
            .current
            .map(|current| mb_of(current.file_length - current.bytes_sent))
            .unwrap_or(0)
    }

    pub fn current_file_percent(&self) -> i32 {
        current_percent_of(&self.lock())
    }

    pub fn total_mb_left(&self) -> i32 {
        mb_of(self.lock().current_remaining_left)
    }

    pub fn total_time_left(&self) -> Option<Duration> {
        total_time_left_of(&self.lock())
    }

    pub fn current_speed_in_kilo_bytes_per_second(&self) -> i64 {
        // C# (long)(speed / 1024f); integer division truncates the
        // same way for the non-negative speeds the runner feeds in.
        self.lock().current_speed / 1024
    }

    pub fn current_speed_in_bytes_per_second(&self) -> i64 {
        self.lock().current_speed
    }

    /// All getters evaluated under one lock hold.
    pub fn snapshot(&self) -> UploadStatsSnapshot {
        let inner = self.lock();
        UploadStatsSnapshot {
            total_progress_percentage: progress_of(&inner),
            current_file_percent: current_percent_of(&inner),
            current_file_mb_left: inner
                .current
                .map(|current| mb_of(current.file_length - current.bytes_sent))
                .unwrap_or(0),
            current_file_time_left: current_time_left_of(&inner),
            total_mb_left: mb_of(inner.current_remaining_left),
            total_time_left: total_time_left_of(&inner),
            current_speed_in_bytes_per_second: inner.current_speed,
            current_speed_in_kilo_bytes_per_second: inner.current_speed / 1024,
        }
    }
}

fn remaining_for(views: &[UploadStatView], ignore: &[Uuid], resume: bool) -> i64 {
    if resume {
        get_remaining_bytes_of_files_to_upload_including_resumable(views, ignore)
    } else {
        get_remaining_bytes_of_files_to_upload(views, ignore)
    }
}

fn total_for(views: &[UploadStatView], ignore: &[Uuid], resume: bool) -> i64 {
    if resume {
        get_total_bytes_of_files_to_upload_including_resumable(views, ignore)
    } else {
        get_total_bytes_of_files_to_upload(views, ignore)
    }
}

fn mb_of(bytes: i64) -> i32 {
    (bytes as f32 / BYTE_MEGA_BYTE_FACTOR as f32) as i32
}

fn seconds_to_duration(seconds: f32) -> Duration {
    // C# TimeSpan.FromSeconds; millisecond granularity, saturating
    // float-to-int cast on absurd values (unreachable for real
    // files: <= 125 GiB at >= 1 B/s).
    let millis = (seconds * 1000.0) as i64;
    Duration::try_milliseconds(millis).unwrap_or(Duration::zero())
}

fn progress_of(inner: &StatsInner) -> f32 {
    if inner.upload_finished {
        return 1.0;
    }
    // Without uploads there is no denominator (BUG-28).
    if inner.total_remaining <= 0 {
        return 0.0;
    }
    let current_sent = inner
        .current
        .map(|current| current.bytes_sent.saturating_sub(inner.current_initial))
        .unwrap_or(0);
    inner.total_bytes_sent.saturating_add(current_sent) as f32 / inner.total_remaining as f32
}

fn current_percent_of(inner: &StatsInner) -> i32 {
    let Some(current) = inner.current else {
        return 0;
    };
    // A zero-byte file is trivially complete (BUG-28).
    if current.file_length <= 0 {
        return 100;
    }
    (current.bytes_sent as f32 / current.file_length as f32 * 100.0) as i32
}

fn current_time_left_of(inner: &StatsInner) -> Option<Duration> {
    let current = inner.current?;
    if inner.current_speed <= 0 {
        return None;
    }
    let seconds = (current.file_length - current.bytes_sent) as f32 / inner.current_speed as f32;
    Some(seconds_to_duration(seconds))
}

fn total_time_left_of(inner: &StatsInner) -> Option<Duration> {
    if inner.current_speed <= 0 {
        return None;
    }
    let seconds = inner.current_remaining_left as f32 / inner.current_speed as f32;
    Some(seconds_to_duration(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid(value: &str) -> Uuid {
        Uuid::parse_str(value).unwrap()
    }

    const A: &str = "11111111-2222-3333-4444-555555555555";
    const B: &str = "22222222-3333-4444-5555-666666666666";

    fn view(
        guid: &str,
        status: UplStatus,
        file_length: i64,
        bytes_sent: i64,
        is_authenticated: bool,
        file_exists: bool,
    ) -> UploadStatView {
        UploadStatView {
            guid: uid(guid),
            status,
            file_length,
            bytes_sent,
            is_authenticated,
            file_exists,
        }
    }

    fn ready(guid: &str, len: i64) -> UploadStatView {
        view(guid, UplStatus::ReadyForUpload, len, 0, true, true)
    }

    // --- Adapted from VidUp.Test/UploadStatsTests.cs (4 cases) ---

    #[test]
    fn update_without_initialize_is_zero_and_lock_released() {
        // C# case Update_WhenUpdateThrows_StillReleasesGate: without
        // Initialize the C# update threw but the finally released the
        // gate. Rust adaptation: the update is total (no panic, zero
        // state) and every later call still acquires the lock.
        let stats = UploadStats::new();
        stats.update(&[]);

        assert_eq!(stats.total_progress_percentage(), 0.0);
        assert_eq!(stats.current_file_percent(), 0);
        assert_eq!(stats.current_file_mb_left(), 0);
        assert_eq!(stats.current_file_time_left(), None);

        // The lock was released: a full initialize/new-upload cycle
        // still works afterwards.
        let views = [ready(A, 1000), ready(B, 1000)];
        stats.initialize(&views, false);
        stats.new_upload(views[0]);
        assert_eq!(stats.current_file_percent(), 0);
    }

    #[test]
    fn total_progress_failed_upload_counts_only_sent_bytes() {
        // TotalProgressPercentage_FailedUpload_CountsOnlySentBytes:
        // 300 of 2000 bytes sent shows 0.15, not the old 0.5.
        let stats = UploadStats::new();
        let views = [ready(A, 1000), ready(B, 1000)];
        stats.initialize(&views, false);

        stats.new_upload(views[0]);
        stats.update_current_bytes_sent(300);
        stats.new_upload(views[1]);

        let progress = stats.total_progress_percentage();
        assert!((progress - 0.15).abs() < 0.001, "{progress}");
    }

    #[test]
    fn total_progress_without_uploads_is_zero_not_nan() {
        let stats = UploadStats::new();
        assert_eq!(stats.total_progress_percentage(), 0.0);
        assert_eq!(stats.current_file_percent(), 0);
        assert_eq!(stats.current_file_mb_left(), 0);
        assert_eq!(stats.current_file_time_left(), None);
        assert_eq!(stats.total_mb_left(), 0);
        assert_eq!(stats.total_time_left(), None);
    }

    #[test]
    fn current_file_percent_zero_byte_file_is_100_not_nan() {
        let stats = UploadStats::new();
        stats.new_upload(view(A, UplStatus::Uploading, 0, 0, true, true));
        assert_eq!(stats.current_file_percent(), 100);
    }

    // --- Aggregates and update behavior beyond the C# golden set ---

    #[test]
    fn aggregates_filter_status_auth_and_file_existence() {
        let views = [
            ready(A, 1000),
            view(B, UplStatus::Failed, 2000, 500, true, true),
            view(
                "33333333-4444-5555-6666-777777777777",
                UplStatus::Uploading,
                4000,
                1000,
                false,
                true,
            ),
            view(
                "44444444-5555-6666-7777-888888888888",
                UplStatus::Failed,
                8000,
                0,
                true,
                false,
            ),
            view(
                "55555555-6666-7777-8888-999999999999",
                UplStatus::ReadyForUpload,
                16000,
                0,
                false,
                true,
            ),
        ];

        // Non-resumable: A (1000) + uploading C remainder (3000);
        // the unauthenticated Ready E is excluded.
        assert_eq!(get_remaining_bytes_of_files_to_upload(&views, &[]), 4000);
        assert_eq!(get_total_bytes_of_files_to_upload(&views, &[]), 5000);
        // Resumable remaining also counts Failed B (1500) but not the
        // missing-file D; resumable total adds B's full length.
        assert_eq!(
            get_remaining_bytes_of_files_to_upload_including_resumable(&views, &[]),
            5500
        );
        // The total-including variant has no File.Exists filter in
        // C# (UploadList.cs:130-145), so the missing-file D counts
        // here even though it was excluded from the remaining sum.
        assert_eq!(
            get_total_bytes_of_files_to_upload_including_resumable(&views, &[]),
            15000
        );
        // Ignored guids (already processed uploads) drop out entirely.
        assert_eq!(
            get_remaining_bytes_of_files_to_upload(&views, &[uid(A)]),
            3000
        );
    }

    #[test]
    fn update_keeps_progress_after_rollover() {
        let stats = UploadStats::new();
        let mut views = [ready(A, 1000), ready(B, 1000)];
        stats.initialize(&views, false);
        stats.new_upload(views[0]);
        stats.update_current_bytes_sent(300);
        stats.new_upload(views[1]);

        views[0].status = UplStatus::Finished;
        views[1].status = UplStatus::Uploading;
        stats.update(&views);

        let progress = stats.total_progress_percentage();
        assert!((progress - 0.15).abs() < 0.001, "{progress}");
        assert_eq!(stats.total_mb_left(), 0);
    }

    #[test]
    fn speed_and_time_left_getters() {
        let stats = UploadStats::new();
        let views = [ready(A, 2 * 1024 * 1024)];
        stats.initialize(&views, false);
        stats.new_upload(views[0]);
        stats.update(&views);
        stats.set_current_speed_in_bytes_per_second(1024 * 1024);

        assert_eq!(stats.current_speed_in_kilo_bytes_per_second(), 1024);
        assert_eq!(stats.current_file_mb_left(), 2);
        let file_left = stats.current_file_time_left().expect("speed > 0");
        assert_eq!(file_left, Duration::seconds(2));
        let total_left = stats.total_time_left().expect("speed > 0");
        assert_eq!(total_left, Duration::seconds(2));

        // Zero speed: no time estimates (C# null), never a divide.
        stats.set_current_speed_in_bytes_per_second(0);
        assert_eq!(stats.current_file_time_left(), None);
        assert_eq!(stats.total_time_left(), None);
    }

    #[test]
    fn concurrent_update_and_new_upload_never_deadlock() {
        use std::sync::Arc;
        use std::thread;

        let stats = Arc::new(UploadStats::new());
        let views = [ready(A, 1000), ready(B, 2000)];
        stats.initialize(&views, false);
        stats.new_upload(views[0]);

        let mut handles = Vec::new();
        for _ in 0..4 {
            let stats = Arc::clone(&stats);
            handles.push(thread::spawn(move || {
                for _ in 0..200 {
                    stats.update(&views);
                    stats.update_current_bytes_sent(10);
                    let _ = stats.snapshot();
                }
            }));
        }
        for handle in handles {
            handle.join().expect("stats worker must not panic");
        }
    }
}
