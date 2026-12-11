use chrono::{DateTime, Duration, LocalResult, NaiveDateTime, Offset, TimeZone, Timelike};

/// Resolve a naive wall-clock time into `Tz` without panicking.
///
/// All arithmetic in this module is wall-clock arithmetic on naive local
/// fields, matching C# `DateTime` tick semantics (incl. `AddMinutes`).
/// Resolution rules, shared by both public functions:
/// - Unambiguous wall time: itself.
/// - Ambiguous wall time (fall-back repeated hour): the candidate whose
///   offset equals `preferred_offset_secs` (the input's offset) when one
///   exists; otherwise the earliest candidate.
/// - Nonexistent wall time (spring-forward gap): step the wall clock
///   forward minute-by-minute to the earliest valid time after the gap
///   (documented gap resolution; e.g. 02:00 on spring-forward day resolves
///   to 03:00 with the post-transition offset).
///
/// `fallback` (the untouched input) is returned only if no valid wall time
/// exists within 48h after `naive`, which does not occur in real zones.
fn resolve_wall_time<Tz: TimeZone>(
    tz: &Tz,
    naive: NaiveDateTime,
    preferred_offset_secs: i32,
    fallback: DateTime<Tz>,
) -> DateTime<Tz> {
    fn pick<Tz: TimeZone>(
        tz: &Tz,
        naive: &NaiveDateTime,
        preferred_offset_secs: i32,
    ) -> Option<DateTime<Tz>> {
        match tz.from_local_datetime(naive) {
            LocalResult::Single(dt) => Some(dt),
            LocalResult::Ambiguous(first, second) => {
                if first.offset().fix().local_minus_utc() == preferred_offset_secs {
                    Some(first)
                } else if second.offset().fix().local_minus_utc() == preferred_offset_secs {
                    Some(second)
                } else {
                    Some(first)
                }
            }
            LocalResult::None => None,
        }
    }

    let mut cursor = naive;
    for _ in 0..2 * 24 * 60 {
        if let Some(dt) = pick(tz, &cursor, preferred_offset_secs) {
            return dt;
        }
        cursor += Duration::minutes(1);
    }
    fallback
}

/// Naive wall time with seconds/nanoseconds dropped.
fn truncate_naive(naive: NaiveDateTime) -> NaiveDateTime {
    naive
        - Duration::seconds(i64::from(naive.second()))
        - Duration::nanoseconds(i64::from(naive.nanosecond()))
}

pub fn rounded_to_next_quarter_hour<Tz: TimeZone>(
    dt: DateTime<Tz>,
) -> DateTime<Tz>
where
    Tz::Offset: std::fmt::Display,
{
    // Mirror C# QuarterHourCalculator.GetRoundedToNextQuarterHour on naive
    // wall-clock fields: floor to the quarter hour with zeroed seconds,
    // then add 15 wall-clock minutes if that floor is before the input
    // wall time (so 10:15:37 rounds up to 10:30:00, while exactly 10:15:00
    // stays). The resulting wall time is resolved back into `Tz` by
    // `resolve_wall_time` (see its DST rules).
    let naive = dt.naive_local();
    let preferred_offset_secs = dt.offset().fix().local_minus_utc();
    let tz = dt.timezone().clone();
    let floor = truncate_naive(naive) - Duration::minutes(i64::from(naive.minute() % 15));
    let result = if floor < naive {
        floor + Duration::minutes(15)
    } else {
        floor
    };
    resolve_wall_time(&tz, result, preferred_offset_secs, dt)
}

pub fn truncate_to_minute<Tz: TimeZone>(dt: DateTime<Tz>) -> DateTime<Tz>
where
    Tz::Offset: std::fmt::Display,
{
    // Wall-clock truncation via naive fields, resolved back into `Tz` by
    // `resolve_wall_time`; on a repeated (ambiguous) wall time this keeps
    // the input's offset instead of panicking like `with_second` would.
    let naive = dt.naive_local();
    let preferred_offset_secs = dt.offset().fix().local_minus_utc();
    let tz = dt.timezone().clone();
    resolve_wall_time(&tz, truncate_naive(naive), preferred_offset_secs, dt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_quarter_hour_with_seconds_rounds_up_to_next_quarter_hour() {
        use chrono::TimeZone;
        let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 37).unwrap();
        assert_eq!(rounded_to_next_quarter_hour(input), chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 30, 0).unwrap());
    }

    #[test]
    fn exactly_on_quarter_hour_stays() {
        use chrono::TimeZone;
        let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 0).unwrap();
        assert_eq!(rounded_to_next_quarter_hour(input), input);
    }

    #[test]
    fn off_quarter_hour_rounds_up_with_zeroed_seconds() {
        use chrono::TimeZone;
        let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 16, 37).unwrap();
        assert_eq!(rounded_to_next_quarter_hour(input), chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 30, 0).unwrap());
    }

    #[test]
    fn last_quarter_of_day_rolls_to_next_day() {
        use chrono::TimeZone;
        let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 23, 46, 0).unwrap();
        assert_eq!(rounded_to_next_quarter_hour(input), chrono::Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap());
    }

    #[test]
    fn timezone_offset_is_preserved() {
        use chrono::TimeZone;
        let tokyo = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        let input = tokyo.with_ymd_and_hms(2026, 1, 1, 10, 15, 37).unwrap();
        let result = rounded_to_next_quarter_hour(input);
        assert_eq!(result.offset().local_minus_utc(), 9 * 3600);
        assert_eq!(result, tokyo.with_ymd_and_hms(2026, 1, 1, 10, 30, 0).unwrap());
    }

    #[test]
    fn truncate_to_minute_drops_seconds_and_preserves_offset() {
        use chrono::TimeZone;
        let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 59).unwrap();
        assert_eq!(truncate_to_minute(input), chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 0).unwrap());
    }

    // --- DST transition tests (America/New_York, deterministic via chrono-tz) ---
    // 2026-11-01: clocks fall back 02:00 EDT -> 01:00 EST, so wall times
    // 01:00..=01:59 occur twice (ambiguous). 2026-03-08: clocks spring
    // forward 02:00 EST -> 03:00 EDT, so wall times 02:00..=02:59 do not
    // exist (gap).

    fn new_york() -> chrono_tz::Tz {
        "America/New_York".parse().expect("valid IANA zone name")
    }

    fn fall_back_ambiguous_pair() -> (chrono::DateTime<chrono_tz::Tz>, chrono::DateTime<chrono_tz::Tz>) {
        use chrono::TimeZone;
        let tz = new_york();
        let naive = chrono::NaiveDate::from_ymd_opt(2026, 11, 1)
            .unwrap()
            .and_hms_opt(1, 15, 37)
            .unwrap();
        match tz.from_local_datetime(&naive) {
            chrono::LocalResult::Ambiguous(first, second) => (first, second),
            _ => panic!("2026-11-01 01:15:37 must be ambiguous in America/New_York"),
        }
    }

    #[test]
    fn fall_back_ambiguous_truncate_preserves_input_offset() {
        use chrono::{Offset, Timelike};
        let (first_edt, second_est) = fall_back_ambiguous_pair();
        assert_eq!(first_edt.offset().fix().local_minus_utc(), -4 * 3600);
        assert_eq!(second_est.offset().fix().local_minus_utc(), -5 * 3600);

        let truncated_first = truncate_to_minute(first_edt.clone());
        assert_eq!(truncated_first.naive_local().hour(), 1);
        assert_eq!(truncated_first.naive_local().minute(), 15);
        assert_eq!(truncated_first.naive_local().second(), 0);
        assert_eq!(truncated_first.offset().fix().local_minus_utc(), -4 * 3600);
        assert_eq!(truncated_first.timestamp(), first_edt.timestamp() - 37);

        let truncated_second = truncate_to_minute(second_est.clone());
        assert_eq!(truncated_second.naive_local().hour(), 1);
        assert_eq!(truncated_second.naive_local().minute(), 15);
        assert_eq!(truncated_second.naive_local().second(), 0);
        assert_eq!(truncated_second.offset().fix().local_minus_utc(), -5 * 3600);
        assert_eq!(truncated_second.timestamp(), second_est.timestamp() - 37);
    }

    #[test]
    fn fall_back_ambiguous_rounded_preserves_input_offset() {
        use chrono::{Offset, Timelike};
        let (first_edt, second_est) = fall_back_ambiguous_pair();

        // 01:15:37 (either occurrence) -> wall floor 01:15 + 15 min = 01:30,
        // resolved to the occurrence matching the input's offset.
        let rounded_first = rounded_to_next_quarter_hour(first_edt.clone());
        assert_eq!(rounded_first.naive_local().minute(), 30);
        assert_eq!(rounded_first.naive_local().second(), 0);
        assert_eq!(rounded_first.offset().fix().local_minus_utc(), -4 * 3600);
        assert_eq!(rounded_first.timestamp() - first_edt.timestamp(), 14 * 60 + 23);

        let rounded_second = rounded_to_next_quarter_hour(second_est.clone());
        assert_eq!(rounded_second.naive_local().minute(), 30);
        assert_eq!(rounded_second.naive_local().second(), 0);
        assert_eq!(rounded_second.offset().fix().local_minus_utc(), -5 * 3600);
        assert_eq!(rounded_second.timestamp() - second_est.timestamp(), 14 * 60 + 23);
    }

    #[test]
    fn spring_forward_gap_rounded_lands_on_first_valid_time_after_gap() {
        use chrono::{LocalResult, Offset, TimeZone, Timelike};
        let tz = new_york();
        // Last valid wall time before the gap: 01:46:00 EST.
        let naive = chrono::NaiveDate::from_ymd_opt(2026, 3, 8)
            .unwrap()
            .and_hms_opt(1, 46, 0)
            .unwrap();
        let input = match tz.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt,
            _ => panic!("2026-03-08 01:46:00 must be a single EST time"),
        };
        assert_eq!(input.offset().fix().local_minus_utc(), -5 * 3600);

        // Wall floor 01:45 + 15 min = 02:00, which is inside the gap.
        // Documented resolution: earliest valid time after the gap,
        // 03:00:00 EDT. Must not panic.
        let result = rounded_to_next_quarter_hour(input.clone());
        assert_eq!(result.naive_local().hour(), 3);
        assert_eq!(result.naive_local().minute(), 0);
        assert_eq!(result.naive_local().second(), 0);
        assert_eq!(result.offset().fix().local_minus_utc(), -4 * 3600);
        assert_eq!(result.timestamp() - input.timestamp(), 14 * 60);
    }

    #[test]
    fn spring_forward_truncate_at_gap_end_boundary_does_not_panic() {
        use chrono::{LocalResult, Offset, TimeZone, Timelike};
        let tz = new_york();
        // First wall times after the gap: 03:00:30 EDT truncates to 03:00:00 EDT.
        let naive = chrono::NaiveDate::from_ymd_opt(2026, 3, 8)
            .unwrap()
            .and_hms_opt(3, 0, 30)
            .unwrap();
        let input = match tz.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt,
            _ => panic!("2026-03-08 03:00:30 must be a single EDT time"),
        };
        assert_eq!(input.offset().fix().local_minus_utc(), -4 * 3600);

        let result = truncate_to_minute(input.clone());
        assert_eq!(result.naive_local().hour(), 3);
        assert_eq!(result.naive_local().minute(), 0);
        assert_eq!(result.naive_local().second(), 0);
        assert_eq!(result.offset().fix().local_minus_utc(), -4 * 3600);
        assert_eq!(result.timestamp(), input.timestamp() - 30);
    }
}
