//! Schedule time-of-day and month-relative combination key.

use crate::domain::enums::{DayPosition, Weekday};
use chrono::{NaiveTime, Timelike};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Time of day serialized as `"HH:mm:ss"` (the .NET `TimeSpan` form for
/// values under 24h). Valid values are `00:00:00` ..= `23:59:59`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScheduleTime {
    hour: u8,
    minute: u8,
    second: u8,
}

impl ScheduleTime {
    /// Build a time of day, or `None` if any component is out of range
    /// (hour >= 24, minute >= 60, or second >= 60).
    pub const fn from_hms(hour: u8, minute: u8, second: u8) -> Option<Self> {
        if hour < 24 && minute < 60 && second < 60 {
            Some(Self {
                hour,
                minute,
                second,
            })
        } else {
            None
        }
    }

    pub const fn hour(&self) -> u8 {
        self.hour
    }

    pub const fn minute(&self) -> u8 {
        self.minute
    }

    pub const fn second(&self) -> u8 {
        self.second
    }

    /// Alias of [`ScheduleTime::from_hms`], mirroring `NaiveTime::from_hms_opt`.
    pub const fn from_hms_opt(hour: u8, minute: u8, second: u8) -> Option<Self> {
        Self::from_hms(hour, minute, second)
    }

    /// Build from a `NaiveTime`, dropping sub-second precision;
    /// `None` for leap-second times (second component 60), which chrono
    /// represents with a nanosecond component >= 1s.
    pub fn from_naive_time(time: NaiveTime) -> Option<Self> {
        if time.nanosecond() >= 1_000_000_000 {
            return None;
        }
        Self::from_hms(
            u8::try_from(time.hour()).ok()?,
            u8::try_from(time.minute()).ok()?,
            u8::try_from(time.second()).ok()?,
        )
    }

    /// The equivalent `NaiveTime`. Panic-free for every constructible
    /// value: fields are private and only validated values can be
    /// built, and the components are additionally clamped before
    /// conversion so no path can panic.
    pub fn to_naive_time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(
            u32::from(self.hour).min(23),
            u32::from(self.minute).min(59),
            u32::from(self.second).min(59),
        )
        .unwrap_or_default()
    }
}

impl std::fmt::Display for ScheduleTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

impl Serialize for ScheduleTime {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ScheduleTime {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        // Parse with NaiveTime (rejecting e.g. "24:00:00" and negatives),
        // then require the exact "HH:mm:ss" spelling of the result so
        // fractional seconds, leap seconds, single-digit fields, and
        // stray whitespace are rejected.
        let schedule_time = NaiveTime::parse_from_str(&text, "%H:%M:%S")
            .ok()
            .and_then(Self::from_naive_time)
            .filter(|time| time.to_string() == text);
        schedule_time.ok_or_else(|| {
            de::Error::custom(format!(
                "invalid ScheduleTime value {text:?}: expected HH:mm:ss within 00:00:00..=23:59:59"
            ))
        })
    }
}

/// Monthly month-relative schedule key: e.g. "second Friday of the month".
/// Serialized as `{"dayPosition":..,"dayOfWeek":..}` with dual name/integer
/// reads for both fields (via the enums' serde impls).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthRelativeCombination {
    pub day_position: DayPosition,
    pub day_of_week: Weekday,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{DayPosition, Weekday};
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn schedule_time_parses_hh_mm_ss_and_serializes_back() {
        let parsed: ScheduleTime = serde_json::from_value(json!("08:30:00")).unwrap();
        assert_eq!(parsed, ScheduleTime::from_hms(8, 30, 0).unwrap());
        assert_eq!(parsed.hour(), 8);
        assert_eq!(parsed.minute(), 30);
        assert_eq!(parsed.second(), 0);
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!("08:30:00"));
        let midnight: ScheduleTime = serde_json::from_value(json!("00:00:00")).unwrap();
        assert_eq!(midnight, ScheduleTime::from_hms(0, 0, 0).unwrap());
        let last: ScheduleTime = serde_json::from_value(json!("23:59:59")).unwrap();
        assert_eq!(last, ScheduleTime::from_hms(23, 59, 59).unwrap());
    }

    #[test]
    fn schedule_time_rejects_out_of_range_negative_and_fractional() {
        for bad in [
            "24:00:00",
            "-01:00:00",
            "08:30:00.5",
            "08:60:00",
            "08:30:60",
            "08:30",
            "8:30:00",
            " 08:30:00",
            "08:30:00 ",
            "abc",
            "",
        ] {
            assert!(
                serde_json::from_value::<ScheduleTime>(json!(bad)).is_err(),
                "expected {bad:?} to be rejected"
            );
        }
        assert!(serde_json::from_value::<ScheduleTime>(json!(83000)).is_err());
        assert!(serde_json::from_value::<ScheduleTime>(json!(null)).is_err());
    }

    #[test]
    fn schedule_time_from_hms_validates_ranges() {
        assert_eq!(
            ScheduleTime::from_hms(8, 30, 0),
            Some(ScheduleTime::from_hms(8, 30, 0).unwrap())
        );
        assert_eq!(ScheduleTime::from_hms(24, 0, 0), None);
        assert_eq!(ScheduleTime::from_hms(8, 60, 0), None);
        assert_eq!(ScheduleTime::from_hms(8, 30, 60), None);
    }

    #[test]
    fn schedule_time_to_naive_time_and_ordering() {
        let time = ScheduleTime::from_hms(8, 30, 0).unwrap();
        assert_eq!(
            time.to_naive_time(),
            chrono::NaiveTime::from_hms_opt(8, 30, 0).unwrap()
        );
        assert!(
            ScheduleTime::from_hms(8, 30, 0).unwrap() < ScheduleTime::from_hms(9, 0, 0).unwrap()
        );
        assert!(
            ScheduleTime::from_hms(8, 30, 0).unwrap() < ScheduleTime::from_hms(8, 30, 1).unwrap()
        );
        assert_eq!(
            ScheduleTime::from_hms(8, 30, 0).unwrap(),
            ScheduleTime::from_hms(8, 30, 0).unwrap()
        );
    }

    #[test]
    fn month_relative_combination_value_equality_and_hash_lookup() {
        let key = MonthRelativeCombination {
            day_position: DayPosition::LastMinus2,
            day_of_week: Weekday::Friday,
        };
        let distinct_equal = MonthRelativeCombination {
            day_position: DayPosition::LastMinus2,
            day_of_week: Weekday::Friday,
        };
        assert_eq!(key, distinct_equal);
        assert_ne!(
            key,
            MonthRelativeCombination {
                day_position: DayPosition::First,
                day_of_week: Weekday::Friday,
            }
        );

        let mut map: HashMap<MonthRelativeCombination, &str> = HashMap::new();
        map.insert(key, "hit");
        assert_eq!(map.get(&distinct_equal), Some(&"hit"));
        assert_eq!(map.get(&key.clone()), Some(&"hit"));
    }

    #[test]
    fn month_relative_combination_json_dual_read_and_camel_case_names() {
        let combination = MonthRelativeCombination {
            day_position: DayPosition::LastMinus2,
            day_of_week: Weekday::Friday,
        };
        assert_eq!(
            serde_json::to_value(combination).unwrap(),
            json!({"dayPosition": "LastMinus2", "dayOfWeek": "Friday"})
        );
        assert_eq!(
            serde_json::from_value::<MonthRelativeCombination>(
                json!({"dayPosition": "LastMinus2", "dayOfWeek": "Friday"})
            )
            .unwrap(),
            combination
        );
        // Dual-read: numeric enum values are also accepted.
        assert_eq!(
            serde_json::from_value::<MonthRelativeCombination>(
                json!({"dayPosition": 7, "dayOfWeek": 5})
            )
            .unwrap(),
            combination
        );
        assert!(
            serde_json::from_value::<MonthRelativeCombination>(
                json!({"dayPosition": "Nope", "dayOfWeek": "Friday"})
            )
            .is_err()
        );
    }
}
