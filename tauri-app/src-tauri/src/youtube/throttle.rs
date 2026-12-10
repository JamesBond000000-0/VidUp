//! Pre-send upload throttle (ported from C# `ThrottledBufferedStream`
//! ring/throttle/speed logic; the streaming/producer-consumer parts of
//! the C# class are not ported — the chunked sender in
//! [`super::upload`] reads 1 MiB chunks itself).
//!
//! History accounting: the sender records chunk bytes when a chunk
//! is *attempted* (after reading, before the PUT), so a resend
//! after a failure or partial resync counts the same bytes twice
//! in the ring. That double-count is intentional C# parity for the
//! limiter (the C# stream likewise accounted attempted bytes), but
//! it means the displayed current speed derived from this history
//! is approximate and can overstate the server-confirmed rate
//! after resends.
//!
//! Tests first (TDD): pure-logic tests for the 3-second window sums,
//! the cap, zero-limit, and the 15-second speed stats.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

use crate::youtube::error::YoutubeError;

/// Duration of one ring slot: 31.25 ms (C# `tickDivider` = 312500
/// 100-ns ticks; 32 slots per second).
pub const SLOT_DURATION: Duration = Duration::from_nanos(31_250_000);
/// Ring slots per second (C# `timeSlotMultiplierForSeconds` = 32).
pub const SLOTS_PER_SECOND: i64 = 32;
/// Ring size: 17 s × 32 slots/s = 544 (C# `ringSize`).
pub const RING_SIZE: usize = 544;
/// Upload-throttle history window: 3 s = 96 slots.
pub const UPLOAD_HISTORY_SLOTS: i64 = 3 * SLOTS_PER_SECOND;
/// Speed-stats history window: 15 s = 480 slots.
pub const STATS_HISTORY_SLOTS: i64 = 15 * SLOTS_PER_SECOND;
/// Maximum single pre-send wait slice (C# caps `throttleDelay`
/// at 2000 ms and the sender re-checks after each slice).
pub const MAX_DELAY: Duration = Duration::from_secs(2);

/// Absolute slot index for `now` relative to `start` (31.25 ms slots).
/// A `now` before `start` saturates to slot 0.
pub fn slot_at(start: Instant, now: Instant) -> i64 {
    (now.saturating_duration_since(start).as_nanos()
        / SLOT_DURATION.as_nanos()) as i64
}

/// Pure port of C# `throttleDelayMilliseconds`: how long to pause
/// before sending more so the last-3-seconds history stays at or
/// below `max_bytes_per_second * 3`. `history` is `(slot, bytes)`
/// pairs for non-empty ring slots. Limit 0 means unlimited; a
/// window with at most one entry never delays (C# quirk); the
/// result is capped at [`MAX_DELAY`].
pub fn should_delay(
    now_slot: i64,
    history: &[(i64, u64)],
    max_bytes_per_second: u64,
) -> Duration {
    if max_bytes_per_second == 0 {
        return Duration::ZERO;
    }
    let min_history_slot = now_slot - UPLOAD_HISTORY_SLOTS;
    let mut byte_count: u64 = 0;
    let mut entries: u64 = 0;
    for &(key, value) in history {
        if key > min_history_slot {
            byte_count = byte_count.saturating_add(value);
            entries += 1;
        }
    }
    if entries <= 1 {
        return Duration::ZERO;
    }
    let target = max_bytes_per_second.saturating_mul(3);
    if byte_count <= target {
        return Duration::ZERO;
    }
    let too_much = byte_count - target;
    // C#: (int)((float)tooMuch / max * 1000), then <= 1 -> 0.
    // Integer arithmetic: floor(too_much * 1000 / max).
    let sleep_ms = ((too_much as u128) * 1000 / max_bytes_per_second as u128) as u64;
    if sleep_ms <= 1 {
        return Duration::ZERO;
    }
    Duration::from_millis(sleep_ms).min(MAX_DELAY)
}

/// Pure port of C# `CurrentSpeedInBytesPerSecond` over the ring
/// history of the last 15 seconds. `start` is the throttle epoch
/// (slot 0's instant) used to convert the earliest slot back to a
/// duration for the short-history branch.
pub fn speed_at(
    now_slot: i64,
    now: Instant,
    start: Instant,
    history: &[(i64, u64)],
) -> u64 {
    let history_slot = now_slot - STATS_HISTORY_SLOTS;
    let mut sum: u128 = 0;
    let mut min_slot: Option<i64> = None;
    for &(key, value) in history {
        min_slot = Some(min_slot.map_or(key, |m: i64| m.min(key)));
        if key > history_slot {
            sum += value as u128;
        }
    }
    let Some(min_slot) = min_slot else {
        return 0;
    };
    if min_slot > history_slot {
        let first_instant = start
            + Duration::from_nanos(
                ((min_slot.max(0) as u128) * SLOT_DURATION.as_nanos()) as u64,
            );
        let duration_ms = now.saturating_duration_since(first_instant).as_millis();
        if duration_ms == 0 {
            return 0;
        }
        // C#: (int)((sum / duration.TotalMilliseconds) * 1000).
        (sum * 1000 / duration_ms) as u64
    } else {
        // C# divides by historyForStatsInSeconds (15), not slots.
        (sum / 15) as u64
    }
}

struct Ring {
    keys: [i64; RING_SIZE],
    values: [u64; RING_SIZE],
}

impl Ring {
    fn new() -> Self {
        Self {
            keys: [i64::MIN; RING_SIZE],
            values: [0; RING_SIZE],
        }
    }

    fn record(&mut self, slot: i64, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let index = slot.rem_euclid(RING_SIZE as i64) as usize;
        if self.keys[index] != slot {
            self.keys[index] = slot;
            self.values[index] = 0;
        }
        self.values[index] = self.values[index].saturating_add(bytes);
    }

    fn snapshot(&self) -> Vec<(i64, u64)> {
        let mut out = Vec::new();
        for index in 0..RING_SIZE {
            let key = self.keys[index];
            if key != i64::MIN {
                out.push((key, self.values[index]));
            }
        }
        out
    }
}

/// Pre-send throttle with the C# 544-slot ring. The byte-per-second
/// limit lives in a shared [`Arc<AtomicU64>`] so the engine can
/// change it at runtime while an upload runs (limit 0 = unlimited,
/// C# `MaximumBytesPerSecond` semantics).
pub struct Throttle {
    limit: Arc<AtomicU64>,
    start: Instant,
    ring: Mutex<Ring>,
}

impl Throttle {
    /// Creates a throttle whose limit is read from the shared
    /// handle on every check; the ring epoch starts now.
    pub fn new(limit: Arc<AtomicU64>) -> Self {
        Self::new_with_start(limit, Instant::now())
    }

    /// Creates a throttle with an explicit ring epoch (tests).
    pub fn new_with_start(limit: Arc<AtomicU64>, start: Instant) -> Self {
        Self {
            limit,
            start,
            ring: Mutex::new(Ring::new()),
        }
    }

    /// The shared limit handle (0 = unlimited bytes/second).
    pub fn limit_handle(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.limit)
    }

    /// Current limit in bytes/second (0 = unlimited).
    pub fn max_bytes_per_second(&self) -> u64 {
        self.limit.load(Ordering::SeqCst)
    }

    /// Sets the shared limit, visible to every throttle holding the
    /// same handle (C# `MaximumBytesPerSecond` setter).
    pub fn set_max_bytes_per_second(&self, value: u64) {
        self.limit.store(value, Ordering::SeqCst);
    }

    /// Records `bytes` sent at `now` into its ring slot.
    pub fn record_at(&self, now: Instant, bytes: u64) {
        let slot = slot_at(self.start, now);
        self.ring
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .record(slot, bytes);
    }

    /// Records `bytes` sent now.
    pub fn record(&self, bytes: u64) {
        self.record_at(Instant::now(), bytes);
    }

    /// Non-empty `(slot, bytes)` history pairs.
    pub fn snapshot(&self) -> Vec<(i64, u64)> {
        self.ring
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .snapshot()
    }

    /// Pre-send delay computed at `now` (see [`should_delay`]).
    pub fn delay_at(&self, now: Instant) -> Duration {
        should_delay(
            slot_at(self.start, now),
            &self.snapshot(),
            self.max_bytes_per_second(),
        )
    }

    /// Current speed in bytes/second at `now` (see [`speed_at`]).
    pub fn current_speed_at(&self, now: Instant) -> u64 {
        speed_at(
            slot_at(self.start, now),
            now,
            self.start,
            &self.snapshot(),
        )
    }

    /// Current speed in bytes/second now.
    pub fn current_speed(&self) -> u64 {
        self.current_speed_at(Instant::now())
    }

    /// Waits until [`Throttle::delay_at`] is zero, sleeping in
    /// slices of at most [`MAX_DELAY`] and re-checking after each
    /// slice. Cancellation during a slice returns
    /// [`YoutubeError::Cancelled`] immediately.
    pub async fn wait_before_send(
        &self,
        cancel: &CancellationToken,
    ) -> Result<(), YoutubeError> {
        loop {
            if cancel.is_cancelled() {
                return Err(YoutubeError::Cancelled);
            }
            let delay = self.delay_at(Instant::now());
            if delay.is_zero() {
                return Ok(());
            }
            let slice = delay.min(MAX_DELAY);
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(YoutubeError::Cancelled),
                _ = tokio::time::sleep(slice) => {}
            }
        }
    }
}

impl std::fmt::Debug for Throttle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Throttle")
            .field("max_bytes_per_second", &self.max_bytes_per_second())
            .field("history_entries", &self.snapshot().len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::time::{Duration, Instant};

    fn at_slot(base: Instant, slot: i64) -> Instant {
        base + Duration::from_nanos((slot * 31_250_000) as u64)
    }

    #[test]
    fn slot_at_maps_31_25ms_slots() {
        let base = Instant::now();
        assert_eq!(slot_at(base, base), 0);
        assert_eq!(slot_at(base, at_slot(base, 1)), 1);
        assert_eq!(slot_at(base, at_slot(base, 32)), 32);
        assert_eq!(slot_at(base, base + Duration::from_secs(1)), 32);
        assert_eq!(RING_SIZE, 544);
    }

    #[test]
    fn should_delay_zero_limit_is_unlimited() {
        let history = [(100, 10_000_000), (101, 10_000_000)];
        assert_eq!(should_delay(101, &history, 0), Duration::ZERO);
    }

    #[test]
    fn should_delay_empty_history_is_zero() {
        assert_eq!(should_delay(101, &[], 1000), Duration::ZERO);
    }

    #[test]
    fn should_delay_single_window_entry_never_delays() {
        // C# `historyEntries <= 1` quirk (ThrottledBufferedStream.cs:541).
        let history = [(100, 100_000_000)];
        assert_eq!(should_delay(100, &history, 1000), Duration::ZERO);
    }

    #[test]
    fn should_delay_at_or_below_target_is_zero() {
        // limit 1000 B/s -> 3 s target 3000 bytes.
        let at_target = [(100, 1500), (101, 1500)];
        assert_eq!(should_delay(101, &at_target, 1000), Duration::ZERO);
        let below = [(100, 1000), (101, 1000)];
        assert_eq!(should_delay(101, &below, 1000), Duration::ZERO);
    }

    #[test]
    fn should_delay_above_target_computes_excess_over_limit() {
        // sum 4000, target 3000, excess 1000 at 1000 B/s -> 1 s.
        let history = [(100, 2000), (101, 2000)];
        assert_eq!(
            should_delay(101, &history, 1000),
            Duration::from_millis(1000)
        );
    }

    #[test]
    fn should_delay_is_capped_at_two_seconds() {
        let history = [(100, 10_000_000), (101, 10_000_000)];
        assert_eq!(
            should_delay(101, &history, 1000),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn should_delay_tiny_excess_rounding_to_zero_or_1ms_is_zero() {
        // excess 2 bytes at 1_000_000 B/s -> 0 ms (C#: toSleep <= 1 -> 0
        // is unreachable here since integer truncation yields 0 first).
        let history = [(100, 3_000_001), (101, 1)];
        assert_eq!(should_delay(101, &history, 1_000_000), Duration::ZERO);
    }

    #[test]
    fn should_delay_window_boundary_is_strictly_greater_than_now_minus_96() {
        // now_slot 1000: window is keys > 904. Slot 904 excluded,
        // slot 905 included.
        let excluded = [(904, 10_000), (905, 10), (906, 10)];
        assert_eq!(should_delay(1000, &excluded, 1000), Duration::ZERO);
        let included = [(905, 10_000), (906, 10)];
        assert_eq!(should_delay(1000, &included, 1000), Duration::from_secs(2));
    }

    #[test]
    fn speed_empty_history_is_zero() {
        let base = Instant::now();
        assert_eq!(speed_at(64, at_slot(base, 64), base, &[]), 0);
    }

    #[test]
    fn speed_long_history_divides_sum_by_15() {
        let base = Instant::now();
        let now = at_slot(base, 640);
        // Old entry at slot 0 forces the /15 branch (min <= now-480=160)
        // and is itself excluded from the sum.
        let history = [(0, 999_999), (500, 1500), (600, 1500)];
        assert_eq!(speed_at(640, now, base, &history), 200);
    }

    #[test]
    fn speed_short_history_divides_by_elapsed_since_first_slot() {
        let base = Instant::now();
        let now = at_slot(base, 64); // 2 s after base
        // First slot at 32 (1 s), so duration is 1 s: 4000 bytes / 1 s.
        let history = [(32, 3000), (33, 1000)];
        assert_eq!(speed_at(64, now, base, &history), 4000);
    }

    #[test]
    fn speed_short_history_zero_duration_is_zero() {
        let base = Instant::now();
        let now = at_slot(base, 64);
        let history = [(64, 1000)];
        assert_eq!(speed_at(64, now, base, &history), 0);
    }

    #[test]
    fn record_accumulates_same_slot_and_replaces_after_ring_wrap() {
        let base = Instant::now();
        let limit = Arc::new(AtomicU64::new(0));
        let throttle = Throttle::new_with_start(limit, base);
        throttle.record_at(base, 100);
        throttle.record_at(base + Duration::from_millis(10), 50);
        assert_eq!(throttle.snapshot(), vec![(0, 150)]);
        // Same ring index 544 slots later replaces the stale entry.
        throttle.record_at(at_slot(base, 544), 7);
        assert_eq!(throttle.snapshot(), vec![(544, 7)]);
    }

    #[test]
    fn record_zero_bytes_is_noop() {
        let base = Instant::now();
        let throttle = Throttle::new_with_start(Arc::new(AtomicU64::new(0)), base);
        throttle.record_at(base, 0);
        assert!(throttle.snapshot().is_empty());
    }

    #[test]
    fn shared_limit_handle_changes_apply_at_runtime() {
        let base = Instant::now();
        let limit = Arc::new(AtomicU64::new(1000));
        let throttle = Throttle::new_with_start(Arc::clone(&limit), base);
        throttle.record_at(base, 5000);
        throttle.record_at(at_slot(base, 1), 5000);
        // sum 10000 > target 3000 -> capped 2 s delay at 1 s mark.
        assert_eq!(
            throttle.delay_at(at_slot(base, 1)),
            Duration::from_secs(2)
        );
        limit.store(0, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(throttle.delay_at(at_slot(base, 1)), Duration::ZERO);
        throttle.set_max_bytes_per_second(1_000_000);
        assert_eq!(limit.load(std::sync::atomic::Ordering::SeqCst), 1_000_000);
        assert_eq!(throttle.max_bytes_per_second(), 1_000_000);
        assert_eq!(throttle.delay_at(at_slot(base, 1)), Duration::ZERO);
    }
}
