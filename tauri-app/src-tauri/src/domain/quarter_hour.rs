use chrono::{DateTime, Duration, TimeZone, Timelike};

pub fn rounded_to_next_quarter_hour<Tz: TimeZone>(
    dt: DateTime<Tz>,
) -> DateTime<Tz>
where
    Tz::Offset: std::fmt::Display,
{
    // Mirror C# QuarterHourCalculator.GetRoundedToNextQuarterHour: floor to
    // the quarter hour with zeroed seconds, then add 15 minutes if that
    // floor is before the input (so 10:15:37 rounds up to 10:30:00, while
    // exactly 10:15:00 stays).
    let truncated = truncate_to_minute(dt.clone());
    let quarter_minute = truncated.minute() / 15 * 15;
    let quarter_hour = truncated.with_minute(quarter_minute).unwrap();
    if quarter_hour < dt {
        quarter_hour + Duration::minutes(15)
    } else {
        quarter_hour
    }
}

pub fn truncate_to_minute<Tz: TimeZone>(dt: DateTime<Tz>) -> DateTime<Tz>
where
    Tz::Offset: std::fmt::Display,
{
    dt.with_second(0).unwrap().with_nanosecond(0).unwrap()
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
}
