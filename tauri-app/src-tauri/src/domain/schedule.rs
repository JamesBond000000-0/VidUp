//! `Schedule` mirroring .NET `Drexel.VidUp.Business.Schedule`
//! (`VidUp.Business/Schedule.cs`): exactly the 23 `[JsonProperty]` fields,
//! in declaration order, serialized under the same camelCase JSON keys.
//!
//! Representation choices:
//! - `weekly_day_times` uses `BTreeMap<Weekday, _>` with the domain
//!   [`Weekday`] enum (it already derives `Ord`; Sunday-first key order).
//!   Map keys accept a weekday name (`"Monday"`) or a numeric string in
//!   .NET `DayOfWeek` numbering (`"1"`), and are written as names. This is
//!   handled explicitly in the map (de)serializer below because serde map
//!   keys arrive as strings, which the enum's regular deserializer would
//!   reject when numeric.
//! - `monthly_month_relative_based_day_times` is
//!   `Option<Vec<(MonthRelativeCombination, [Option<ScheduleTime>; 3])>>`:
//!   `None` when the JSON key is absent or `null` (preserving the C#
//!   null-dictionary distinction), `Some(vec)` when present (empty vec for
//!   `[]`). Custom serde presents/absents the
//!   `[{"Key": {...}, "Value": [...]}]` list form. The `Vec` preserves
//!   entry order, including dormant entries whose combination is not in
//!   `monthly_month_relative_based_combinations`.

use crate::domain::enums::{DayPosition, ScheduleFrequency, Weekday, weekday_from_dotnet_number};
use crate::domain::quarter_hour::rounded_to_next_quarter_hour;
use crate::domain::schedule_time::{MonthRelativeCombination, ScheduleTime};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::BTreeMap;
use thiserror::Error;

/// Errors from schedule validation (mirrors .NET `InvalidScheduleException`).
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScheduleError {
    #[error("invalid schedule: {0}")]
    InvalidSchedule(String),
}

/// .NET `DateTime.MinValue` as a naive value (`0001-01-01T00:00:00`).
fn dotnet_min_naive() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .expect("year 1 is a valid chrono date")
        .and_hms_opt(0, 0, 0)
        .expect("midnight is a valid chrono time")
}

/// `.NET` default for a missing `scheduleFrequency` field is the zero
/// member, `SpecificDate`.
fn default_schedule_frequency() -> ScheduleFrequency {
    ScheduleFrequency::SpecificDate
}

/// `.NET` `TimeSpan` zero (`00:00:00`) for a missing default-time field.
fn default_schedule_time() -> ScheduleTime {
    ScheduleTime::from_hms(0, 0, 0).expect("00:00:00 is a valid schedule time")
}

macro_rules! bool_array_deserialize {
    ($name:ident, $len:literal) => {
        fn $name<'de, D>(deserializer: D) -> Result<[bool; $len], D::Error>
        where
            D: Deserializer<'de>,
        {
            // Pad short arrays with `false`, truncate overlong ones; a
            // `null` array loads as all-`false` (C# field-default shape).
            let values = Option::<Vec<bool>>::deserialize(deserializer)?;
            let mut out = [false; $len];
            if let Some(values) = values {
                for (index, value) in values.into_iter().take($len).enumerate() {
                    out[index] = value;
                }
            }
            Ok(out)
        }
    };
}

bool_array_deserialize!(deserialize_bool_array_3, 3);
bool_array_deserialize!(deserialize_bool_array_7, 7);
bool_array_deserialize!(deserialize_bool_array_31, 31);

/// Raw slot list as read from JSON: absent/`null` means no slots.
type RawSlots = Option<Vec<Option<ScheduleTime>>>;

/// Pad/truncate a raw slot list to exactly 3 slots (mirrors the C# setters,
/// which iterate indices 0..3 and treat a missing/`null` value as unset).
fn slots_from_raw(raw: RawSlots) -> [Option<ScheduleTime>; 3] {
    let mut out = [None; 3];
    if let Some(values) = raw {
        for (index, slot) in out.iter_mut().enumerate() {
            *slot = values.get(index).copied().unwrap_or(None);
        }
    }
    out
}

fn deserialize_int_day_times<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<i32, [Option<ScheduleTime>; 3]>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<BTreeMap<String, RawSlots>>::deserialize(deserializer)?;
    let mut out = BTreeMap::new();
    if let Some(raw) = raw {
        for (key, slots) in raw {
            let key = key.parse::<i32>().map_err(de::Error::custom)?;
            out.insert(key, slots_from_raw(slots));
        }
    }
    Ok(out)
}

fn serialize_int_day_times<S>(
    map: &BTreeMap<i32, [Option<ScheduleTime>; 3]>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.collect_map(map.iter().map(|(key, value)| (key.to_string(), value)))
}

fn parse_weekday_key(key: &str) -> Option<Weekday> {
    Weekday::from_name(key).or_else(|| key.parse::<u32>().ok().and_then(weekday_from_dotnet_number))
}

fn deserialize_weekday_day_times<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<Weekday, [Option<ScheduleTime>; 3]>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<BTreeMap<String, RawSlots>>::deserialize(deserializer)?;
    let mut out = BTreeMap::new();
    if let Some(raw) = raw {
        for (key, slots) in raw {
            let weekday = parse_weekday_key(&key).ok_or_else(|| {
                de::Error::custom(format!(
                    "invalid weeklyDayTimes key {key:?}: expected a weekday name or a numeric string in .NET DayOfWeek numbering (Sunday=0..Saturday=6)"
                ))
            })?;
            out.insert(weekday, slots_from_raw(slots));
        }
    }
    Ok(out)
}

fn serialize_weekday_day_times<S>(
    map: &BTreeMap<Weekday, [Option<ScheduleTime>; 3]>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.collect_map(map.iter().map(|(key, value)| (key.name(), value)))
}

fn deserialize_combinations<'de, D>(
    deserializer: D,
) -> Result<Vec<MonthRelativeCombination>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<Vec<MonthRelativeCombination>>::deserialize(deserializer)?.unwrap_or_default())
}

/// One `{"Key": ..., "Value": [...]}` entry of the monthly-relative
/// day-times list form (the JSON shape of .NET `KeyValuePair`).
#[derive(Serialize)]
struct MonthlyRelativeDayTimesEntry<'a> {
    #[serde(rename = "Key")]
    key: MonthRelativeCombination,
    #[serde(rename = "Value")]
    value: &'a [Option<ScheduleTime>; 3],
}

#[derive(Deserialize)]
struct MonthlyRelativeDayTimesEntryRaw {
    #[serde(rename = "Key", alias = "key")]
    key: MonthRelativeCombination,
    #[serde(rename = "Value", alias = "value", default)]
    value: RawSlots,
}

type RelativeDayTimes = Option<Vec<(MonthRelativeCombination, [Option<ScheduleTime>; 3])>>;

fn deserialize_monthly_relative_day_times<'de, D>(
    deserializer: D,
) -> Result<RelativeDayTimes, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<Vec<MonthlyRelativeDayTimesEntryRaw>>::deserialize(deserializer)?;
    Ok(raw.map(|entries| {
        entries
            .into_iter()
            .map(|entry| (entry.key, slots_from_raw(entry.value)))
            .collect()
    }))
}

fn serialize_monthly_relative_day_times<S>(
    value: &RelativeDayTimes,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        None => serializer.serialize_none(),
        Some(entries) => {
            let proxy: Vec<MonthlyRelativeDayTimesEntry<'_>> = entries
                .iter()
                .map(|(key, slots)| MonthlyRelativeDayTimesEntry {
                    key: *key,
                    value: slots,
                })
                .collect();
            proxy.serialize(serializer)
        }
    }
}

/// Publish-at schedule, mirroring .NET `Schedule` field-for-field.
///
/// Missing JSON keys fall back to the C# field defaults (zero values,
/// empty collections, `uploadedUntil` = `DateTime.MinValue`,
/// `ignoreUploadsBefore` = `null`); the monthly-relative day-times use
/// `None` for absent/`null` vs `Some(vec![])` for a present empty list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    #[serde(default = "default_schedule_frequency")]
    pub schedule_frequency: ScheduleFrequency,
    #[serde(default)]
    pub ignore_uploads_before: Option<NaiveDateTime>,
    #[serde(default = "dotnet_min_naive")]
    pub start_date: NaiveDateTime,
    #[serde(default = "dotnet_min_naive")]
    pub uploaded_until: NaiveDateTime,
    #[serde(default = "dotnet_min_naive")]
    pub specific_date_date_time: NaiveDateTime,

    #[serde(default)]
    pub daily_day_frequency: i32,
    #[serde(default = "default_schedule_time")]
    pub daily_default_time: ScheduleTime,
    #[serde(default)]
    pub daily_has_advanced_schedule: bool,
    #[serde(default, deserialize_with = "deserialize_bool_array_3")]
    pub daily_days: [bool; 3],
    #[serde(
        default,
        deserialize_with = "deserialize_int_day_times",
        serialize_with = "serialize_int_day_times"
    )]
    pub daily_day_times: BTreeMap<i32, [Option<ScheduleTime>; 3]>,

    #[serde(default)]
    pub weekly_week_frequency: i32,
    #[serde(default = "default_schedule_time")]
    pub weekly_default_time: ScheduleTime,
    #[serde(default, deserialize_with = "deserialize_bool_array_7")]
    pub weekly_days: [bool; 7],
    #[serde(default)]
    pub weekly_has_advanced_schedule: bool,
    #[serde(
        default,
        deserialize_with = "deserialize_weekday_day_times",
        serialize_with = "serialize_weekday_day_times"
    )]
    pub weekly_day_times: BTreeMap<Weekday, [Option<ScheduleTime>; 3]>,

    #[serde(default)]
    pub monthly_month_frequency: i32,
    #[serde(default = "default_schedule_time")]
    pub monthly_default_time: ScheduleTime,
    #[serde(default)]
    pub monthly_month_date_based: bool,
    #[serde(default, deserialize_with = "deserialize_bool_array_31")]
    pub monthly_month_date_based_dates: [bool; 31],
    #[serde(default, deserialize_with = "deserialize_combinations")]
    pub monthly_month_relative_based_combinations: Vec<MonthRelativeCombination>,
    #[serde(default)]
    pub monthly_has_advanced_schedule: bool,
    #[serde(
        default,
        deserialize_with = "deserialize_int_day_times",
        serialize_with = "serialize_int_day_times"
    )]
    pub monthly_month_date_based_day_times: BTreeMap<i32, [Option<ScheduleTime>; 3]>,
    #[serde(
        default,
        deserialize_with = "deserialize_monthly_relative_day_times",
        serialize_with = "serialize_monthly_relative_day_times"
    )]
    pub monthly_month_relative_based_day_times: RelativeDayTimes,
}

impl Schedule {
    /// Defaults mirroring the .NET parameterless constructor, which sets
    /// `scheduleFrequency = Daily` and calls `resetAllSchedules()`:
    /// daily/weekly/monthly frequencies 1 with the first day active and a
    /// `00:00:00` default time, no advanced schedules, a single
    /// `(First, Monday)` monthly-relative combination with its day-times
    /// entry, `specificDateDateTime` = `now + 1 day` rounded up to the
    /// next quarter hour, `uploadedUntil` = `DateTime.MinValue`, and
    /// `ignoreUploadsBefore` = `None`.
    pub fn new(now: NaiveDateTime) -> Self {
        let zero = ScheduleTime::from_hms(0, 0, 0).expect("00:00:00 is a valid schedule time");
        let first_slot = [Some(zero), None, None];
        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };

        // `rounded_to_next_quarter_hour` works on offset-aware DateTimes;
        // naive wall-clock arithmetic is preserved by going through UTC
        // and back to the naive value.
        let specific_base = now + chrono::Duration::days(1);
        let specific_utc = chrono::TimeZone::from_utc_datetime(&chrono::Utc, &specific_base);
        let specific_date_date_time = rounded_to_next_quarter_hour(specific_utc).naive_utc();

        let mut monthly_month_date_based_dates = [false; 31];
        monthly_month_date_based_dates[0] = true;

        Self {
            schedule_frequency: ScheduleFrequency::Daily,
            ignore_uploads_before: None,
            start_date: now,
            uploaded_until: dotnet_min_naive(),
            specific_date_date_time,

            daily_day_frequency: 1,
            daily_default_time: zero,
            daily_has_advanced_schedule: false,
            daily_days: [true, false, false],
            daily_day_times: BTreeMap::from([(0, first_slot)]),

            weekly_week_frequency: 1,
            weekly_default_time: zero,
            weekly_days: [true, false, false, false, false, false, false],
            weekly_has_advanced_schedule: false,
            weekly_day_times: BTreeMap::from([(Weekday::Monday, first_slot)]),

            monthly_month_frequency: 1,
            monthly_default_time: zero,
            monthly_month_date_based: true,
            monthly_month_date_based_dates,
            monthly_month_relative_based_combinations: vec![combination],
            monthly_has_advanced_schedule: false,
            monthly_month_date_based_day_times: BTreeMap::from([(0, first_slot)]),
            monthly_month_relative_based_day_times: Some(vec![(combination, first_slot)]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{DayPosition, ScheduleFrequency, Weekday};
    use crate::domain::schedule_time::{MonthRelativeCombination, ScheduleTime};
    use chrono::{NaiveDate, NaiveDateTime};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    fn fixture_dir(name: &str) -> PathBuf {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../VidUp.Test/TestConfigs"
        ))
        .join(name)
    }

    fn zero_time() -> ScheduleTime {
        ScheduleTime::from_hms(0, 0, 0).unwrap()
    }

    fn time(hour: u8, minute: u8) -> ScheduleTime {
        ScheduleTime::from_hms(hour, minute, 0).unwrap()
    }

    fn dotnet_min() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(1, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    fn first_slot(hour: u8, minute: u8) -> [Option<ScheduleTime>; 3] {
        [Some(time(hour, minute)), None, None]
    }

    fn sample_now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_opt(10, 16, 37)
            .unwrap()
    }

    #[test]
    fn new_now_defaults_match_reset_all_schedules() {
        let now = sample_now();
        let schedule = Schedule::new(now);

        assert_eq!(schedule.schedule_frequency, ScheduleFrequency::Daily);
        assert_eq!(schedule.ignore_uploads_before, None);
        assert_eq!(schedule.start_date, now);
        assert_eq!(schedule.uploaded_until, dotnet_min());
        // now + 1 day = 2026-01-03T10:16:37, rounded up to the next quarter hour.
        assert_eq!(
            schedule.specific_date_date_time,
            NaiveDate::from_ymd_opt(2026, 1, 3)
                .unwrap()
                .and_hms_opt(10, 30, 0)
                .unwrap()
        );

        assert_eq!(schedule.daily_day_frequency, 1);
        assert_eq!(schedule.daily_default_time, zero_time());
        assert!(!schedule.daily_has_advanced_schedule);
        assert_eq!(schedule.daily_days, [true, false, false]);
        assert_eq!(
            schedule.daily_day_times,
            BTreeMap::from([(0, first_slot(0, 0))])
        );

        assert_eq!(schedule.weekly_week_frequency, 1);
        assert_eq!(schedule.weekly_default_time, zero_time());
        assert_eq!(
            schedule.weekly_days,
            [true, false, false, false, false, false, false]
        );
        assert!(!schedule.weekly_has_advanced_schedule);
        assert_eq!(
            schedule.weekly_day_times,
            BTreeMap::from([(Weekday::Monday, first_slot(0, 0))])
        );

        assert_eq!(schedule.monthly_month_frequency, 1);
        assert_eq!(schedule.monthly_default_time, zero_time());
        assert!(schedule.monthly_month_date_based);
        let mut expected_dates = [false; 31];
        expected_dates[0] = true;
        assert_eq!(schedule.monthly_month_date_based_dates, expected_dates);
        assert!(!schedule.monthly_has_advanced_schedule);
        assert_eq!(
            schedule.monthly_month_date_based_day_times,
            BTreeMap::from([(0, first_slot(0, 0))])
        );

        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        assert_eq!(
            schedule.monthly_month_relative_based_combinations,
            vec![combination]
        );
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![(combination, first_slot(0, 0))])
        );
    }

    #[test]
    fn broken_json_monthly_relative_no_combinations_fixture_round_trips() {
        let path =
            fixture_dir("BrokenJson_MonthlyRelativeNoCombinations").join("templatelist.json");
        let file: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let original = file["templates"][0]["publishAtSchedule"].clone();

        let schedule: Schedule = serde_json::from_value(original.clone()).unwrap();
        assert_eq!(schedule.schedule_frequency, ScheduleFrequency::Monthly);
        assert!(
            schedule
                .monthly_month_relative_based_combinations
                .is_empty()
        );
        assert_eq!(schedule.monthly_month_relative_based_day_times, None);
        // The fixture's 7-element dailyDays is truncated to the first 3.
        assert_eq!(schedule.daily_days, [true, true, true]);

        // Re-serialization is semantically equal to the original modulo the
        // documented normalizations: dailyDays truncated to 3, and the two
        // absent monthly-relative keys materialized ([] / null).
        let mut expected = original;
        expected["dailyDays"] = json!([true, true, true]);
        expected.as_object_mut().unwrap().insert(
            "monthlyMonthRelativeBasedCombinations".to_string(),
            json!([]),
        );
        expected
            .as_object_mut()
            .unwrap()
            .insert("monthlyMonthRelativeBasedDayTimes".to_string(), Value::Null);
        let written = serde_json::to_value(&schedule).unwrap();
        assert_eq!(written, expected);

        // And the written form round-trips stably.
        let reloaded: Schedule = serde_json::from_value(written.clone()).unwrap();
        assert_eq!(serde_json::to_value(&reloaded).unwrap(), written);
        assert_eq!(reloaded, schedule);
    }

    #[test]
    fn numeric_schedule_frequency_loads_and_writes_name() {
        let schedule: Schedule = serde_json::from_value(json!({"scheduleFrequency": 2})).unwrap();
        assert_eq!(schedule.schedule_frequency, ScheduleFrequency::Weekly);
        assert_eq!(
            serde_json::to_value(&schedule).unwrap()["scheduleFrequency"],
            json!("Weekly")
        );
        let by_name: Schedule =
            serde_json::from_value(json!({"scheduleFrequency": "Weekly"})).unwrap();
        assert_eq!(by_name.schedule_frequency, ScheduleFrequency::Weekly);
        // Missing keys fall back to the C# field defaults.
        assert_eq!(schedule.uploaded_until, dotnet_min());
        assert_eq!(schedule.ignore_uploads_before, None);
        assert!(
            schedule
                .monthly_month_relative_based_combinations
                .is_empty()
        );
        assert_eq!(schedule.monthly_month_relative_based_day_times, None);
    }

    #[test]
    fn monthly_relative_kv_list_round_trips_and_keeps_dormant_entry() {
        let mut value = serde_json::to_value(Schedule::new(sample_now())).unwrap();
        let active = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let dormant = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        value["monthlyMonthRelativeBasedCombinations"] =
            json!([{"dayPosition": "Second", "dayOfWeek": "Friday"}]);
        value["monthlyMonthRelativeBasedDayTimes"] = json!([
            {
                "Key": {"dayPosition": "Second", "dayOfWeek": "Friday"},
                "Value": ["08:30:00", null, null]
            },
            {
                "Key": {"dayPosition": "First", "dayOfWeek": "Monday"},
                "Value": ["07:15:00", "09:00:00", null]
            }
        ]);

        let schedule: Schedule = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            schedule.monthly_month_relative_based_combinations,
            vec![active]
        );
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![
                (active, [Some(time(8, 30)), None, None]),
                (dormant, [Some(time(7, 15)), Some(time(9, 0)), None]),
            ])
        );
        assert_eq!(serde_json::to_value(&schedule).unwrap(), value);

        // Clone preserves the dormant entry and the progress fields.
        let mut schedule = schedule;
        schedule.uploaded_until = NaiveDate::from_ymd_opt(2026, 2, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        schedule.ignore_uploads_before = Some(schedule.uploaded_until);
        let cloned = schedule.clone();
        assert_eq!(cloned, schedule);
        assert_eq!(
            cloned.monthly_month_relative_based_day_times,
            schedule.monthly_month_relative_based_day_times
        );
        assert_eq!(cloned.uploaded_until, schedule.uploaded_until);
        assert_eq!(cloned.ignore_uploads_before, schedule.ignore_uploads_before);
    }

    #[test]
    fn seven_element_daily_days_loads_truncated_to_three() {
        let schedule: Schedule = serde_json::from_value(
            json!({"dailyDays": [true, true, true, true, true, true, true]}),
        )
        .unwrap();
        assert_eq!(schedule.daily_days, [true, true, true]);

        // Shorter arrays are padded with false.
        let schedule: Schedule = serde_json::from_value(json!({"weeklyDays": [true]})).unwrap();
        assert_eq!(
            schedule.weekly_days,
            [true, false, false, false, false, false, false]
        );
    }

    #[test]
    fn weekly_day_times_keys_accept_name_or_numeric_string_and_write_names() {
        let schedule: Schedule = serde_json::from_value(json!({
            "weeklyDayTimes": {
                "1": ["08:00:00"],
                "Tuesday": ["09:00:00", "10:00:00"]
            }
        }))
        .unwrap();
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Monday],
            first_slot(8, 0)
        );
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Tuesday],
            [Some(time(9, 0)), Some(time(10, 0)), None]
        );
        let written = serde_json::to_value(&schedule).unwrap();
        assert_eq!(
            written["weeklyDayTimes"],
            json!({
                "Monday": ["08:00:00", null, null],
                "Tuesday": ["09:00:00", "10:00:00", null]
            })
        );
    }

    #[test]
    fn short_slot_arrays_are_padded_and_int_keys_round_trip() {
        let schedule: Schedule = serde_json::from_value(json!({
            "dailyDayTimes": {"2": ["08:00:00"]},
            "monthlyMonthRelativeBasedDayTimes": [
                {
                    "Key": {"dayPosition": "First", "dayOfWeek": "Monday"},
                    "Value": ["07:00:00"]
                }
            ]
        }))
        .unwrap();
        assert_eq!(schedule.daily_day_times[&2], first_slot(8, 0));
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![(
                MonthRelativeCombination {
                    day_position: DayPosition::First,
                    day_of_week: Weekday::Monday,
                },
                first_slot(7, 0)
            )])
        );
        let written = serde_json::to_value(&schedule).unwrap();
        assert_eq!(
            written["dailyDayTimes"],
            json!({"2": ["08:00:00", null, null]})
        );
    }

    #[test]
    fn monthly_relative_day_times_absent_null_and_empty_are_distinct() {
        let absent: Schedule = serde_json::from_value(json!({})).unwrap();
        assert_eq!(absent.monthly_month_relative_based_day_times, None);
        assert_eq!(
            serde_json::to_value(&absent).unwrap()["monthlyMonthRelativeBasedDayTimes"],
            Value::Null
        );

        let explicit_null: Schedule =
            serde_json::from_value(json!({"monthlyMonthRelativeBasedDayTimes": null})).unwrap();
        assert_eq!(explicit_null.monthly_month_relative_based_day_times, None);

        let empty: Schedule =
            serde_json::from_value(json!({"monthlyMonthRelativeBasedDayTimes": []})).unwrap();
        assert_eq!(empty.monthly_month_relative_based_day_times, Some(vec![]));
        assert_eq!(
            serde_json::to_value(&empty).unwrap()["monthlyMonthRelativeBasedDayTimes"],
            json!([])
        );
    }

    #[test]
    fn serialized_keys_are_the_23_csharp_keys_in_declaration_order() {
        let text = serde_json::to_string(&Schedule::new(sample_now())).unwrap();
        let expected_keys = [
            "scheduleFrequency",
            "ignoreUploadsBefore",
            "startDate",
            "uploadedUntil",
            "specificDateDateTime",
            "dailyDayFrequency",
            "dailyDefaultTime",
            "dailyHasAdvancedSchedule",
            "dailyDays",
            "dailyDayTimes",
            "weeklyWeekFrequency",
            "weeklyDefaultTime",
            "weeklyDays",
            "weeklyHasAdvancedSchedule",
            "weeklyDayTimes",
            "monthlyMonthFrequency",
            "monthlyDefaultTime",
            "monthlyMonthDateBased",
            "monthlyMonthDateBasedDates",
            "monthlyMonthRelativeBasedCombinations",
            "monthlyHasAdvancedSchedule",
            "monthlyMonthDateBasedDayTimes",
            "monthlyMonthRelativeBasedDayTimes",
        ];
        assert_eq!(expected_keys.len(), 23);
        let mut previous = 0;
        for key in expected_keys {
            let needle = format!("\"{key}\"");
            let position = text
                .find(&needle)
                .unwrap_or_else(|| panic!("key {key} missing from {text}"));
            assert!(
                position >= previous,
                "key {key} out of declaration order in {text}"
            );
            previous = position + needle.len();
        }
    }
}
