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

use crate::domain::enums::{
    DayPosition, ScheduleFrequency, Weekday, dotnet_day_of_week_number, monday_first_index,
    weekday_from_dotnet_number,
};
use crate::domain::quarter_hour::rounded_to_next_quarter_hour;
use crate::domain::schedule_time::{MonthRelativeCombination, ScheduleTime};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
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
pub(crate) fn dotnet_min_naive() -> NaiveDateTime {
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
/// The four datetime fields use the wall-clock serde helpers
/// (`domain::wall_time`): real .NET files carry UTC offsets there,
/// which are dropped on read and never written back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    #[serde(default = "default_schedule_frequency")]
    pub schedule_frequency: ScheduleFrequency,
    #[serde(
        default,
        serialize_with = "crate::domain::wall_time::serialize_opt_wall_clock",
        deserialize_with = "crate::domain::wall_time::deserialize_opt_wall_clock"
    )]
    pub ignore_uploads_before: Option<NaiveDateTime>,
    #[serde(
        default = "dotnet_min_naive",
        serialize_with = "crate::domain::wall_time::serialize_wall_clock",
        deserialize_with = "crate::domain::wall_time::deserialize_wall_clock"
    )]
    pub start_date: NaiveDateTime,
    #[serde(
        default = "dotnet_min_naive",
        serialize_with = "crate::domain::wall_time::serialize_wall_clock",
        deserialize_with = "crate::domain::wall_time::deserialize_wall_clock"
    )]
    pub uploaded_until: NaiveDateTime,
    #[serde(
        default = "dotnet_min_naive",
        serialize_with = "crate::domain::wall_time::serialize_wall_clock",
        deserialize_with = "crate::domain::wall_time::deserialize_wall_clock"
    )]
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

    /// Next publish datetime strictly after `after`, mirroring .NET
    /// `Schedule.GetNextDateTime(dateTimeAfter, ignoreStartDateLimitations)`.
    ///
    /// `now` stands in for the C# `DateTime.Now` reads (the +24h lower
    /// bound and the SpecificDate tomorrow logic), which keeps the
    /// calculation deterministic and testable. `SpecificDate` ignores
    /// `after` entirely, exactly as in C#.
    ///
    /// Deviations forced by the Rust representation, all reported as
    /// [`ScheduleError::InvalidSchedule`] instead of the C# exception:
    /// - a frequency (`daily_day_frequency` etc.) that is not positive:
    ///   C# would divide by zero (zero) or misbehave (negative). An
    ///   out-of-range `schedule_frequency` cannot occur because it is an
    ///   enum.
    /// - a missing advanced day-times entry or an unset first slot: C#
    ///   throws `KeyNotFoundException` / complains about `.Value` on null.
    /// - a search date before `start_date` in the week/month index
    ///   helpers (unreachable after the lower-bound clamp): C# throws
    ///   `ArgumentException`.
    pub fn get_next_date_time(
        &self,
        after: NaiveDateTime,
        ignore_start_date_limitations: bool,
        now: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        let after = self.get_date_time_after(after, ignore_start_date_limitations, now)?;
        match self.schedule_frequency {
            ScheduleFrequency::SpecificDate => self.specific_date_get_next_date_time(now),
            ScheduleFrequency::Daily => self.daily_get_next_date_time(after),
            ScheduleFrequency::Weekly => self.weekly_get_next_date_time(after),
            ScheduleFrequency::Monthly => {
                if self.monthly_month_date_based {
                    self.monthly_get_next_date_time_month_date_based(after)
                } else {
                    self.monthly_get_next_date_time_month_relative_based(after)
                }
            }
        }
    }

    /// C# `getDateTimeAfter`: clamp `after` up to `now + 24h` and to
    /// `uploaded_until` (both skipped when ignoring start-date
    /// limitations), and always up to `start_date`.
    fn get_date_time_after(
        &self,
        mut after: NaiveDateTime,
        ignore_start_date_limitations: bool,
        now: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        if !ignore_start_date_limitations {
            // Newly scheduled uploads shall be at least 24 hours in the future.
            let in24_hours = add_days_datetime(now, 1)?;
            if in24_hours > after {
                after = in24_hours;
            }
        }
        if self.start_date > after {
            after = self.start_date;
        }
        if !ignore_start_date_limitations && self.uploaded_until > after {
            after = self.uploaded_until;
        }
        Ok(after)
    }

    /// C# `specificDateGetNextDateTime`: based on `now`, ignoring `after`.
    fn specific_date_get_next_date_time(
        &self,
        now: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        let in24_hours = add_days_datetime(now, 1)?;
        if self.specific_date_date_time >= in24_hours {
            return Ok(self.specific_date_date_time);
        }
        let tomorrow_date = add_days_date(now.date(), 1)?;
        let tomorrow = tomorrow_date.and_time(self.specific_date_date_time.time());
        if tomorrow >= in24_hours {
            Ok(tomorrow)
        } else {
            add_days_datetime(tomorrow, 1)
        }
    }

    fn daily_get_next_date_time(
        &self,
        after: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        let mut potential = self.daily_get_next_date(after.date())?;
        if self.daily_has_advanced_schedule {
            let mut day_index = self.daily_get_day_index(potential)?;
            if potential == after.date() {
                let slots = self.daily_slots(day_index)?;
                if let Some(slot) = try_get_time_span_after(slots, after.time()) {
                    return Ok(potential.and_time(slot.to_naive_time()));
                }
                potential = self.daily_get_next_date(add_days_date(potential, 1)?)?;
                day_index = self.daily_get_day_index(potential)?;
            }
            let slot = require_first_slot(self.daily_slots(day_index)?)?;
            return Ok(potential.and_time(slot.to_naive_time()));
        }
        if potential == after.date() && self.daily_default_time.to_naive_time() <= after.time() {
            potential = self.daily_get_next_date(add_days_date(potential, 1)?)?;
        }
        Ok(potential.and_time(self.daily_default_time.to_naive_time()))
    }

    fn daily_slots(&self, day_index: usize) -> Result<&[Option<ScheduleTime>; 3], ScheduleError> {
        self.daily_day_times
            .get(&(day_index as i32))
            .ok_or_else(|| {
                invalid_schedule(format!(
                    "No daily day times found for day index {day_index}."
                ))
            })
    }

    /// C# `dailyGetNextDate`.
    fn daily_get_next_date(&self, date: NaiveDate) -> Result<NaiveDate, ScheduleError> {
        let frequency = positive_frequency(self.daily_day_frequency, "Daily day frequency")?;
        let remainder = (date - self.start_date.date()).num_days() % frequency;
        if remainder > 0 {
            return add_days_date(date, frequency - remainder);
        }
        Ok(date)
    }

    /// C# `dailyGetDayIndex`.
    fn daily_get_day_index(&self, date: NaiveDate) -> Result<usize, ScheduleError> {
        let frequency = positive_frequency(self.daily_day_frequency, "Daily day frequency")?;
        let mut day_indexes: i64 = 1;
        if self.daily_days[1] {
            day_indexes = 2;
        }
        if self.daily_days[2] {
            day_indexes = 3;
        }
        let index = (date - self.start_date.date()).num_days() / frequency % day_indexes;
        usize::try_from(index)
            .map_err(|_| invalid_schedule("Daily day index is before the start date.".to_string()))
    }

    fn weekly_get_next_date_time(
        &self,
        after: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        let mut potential = self.weekly_get_next_date(after)?;
        if self.weekly_has_advanced_schedule {
            if potential == after.date() {
                let weekday = weekday_of(potential);
                let slots = self.weekly_slots(weekday)?;
                if let Some(slot) = try_get_time_span_after(slots, after.time()) {
                    return Ok(potential.and_time(slot.to_naive_time()));
                }
                potential = self.weekly_get_next_date(midnight(add_days_date(potential, 1)?))?;
            }
            let slot = require_first_slot(self.weekly_slots(weekday_of(potential))?)?;
            return Ok(potential.and_time(slot.to_naive_time()));
        }
        if potential == after.date() && self.weekly_default_time.to_naive_time() <= after.time() {
            potential = self.weekly_get_next_date(midnight(add_days_date(potential, 1)?))?;
        }
        Ok(potential.and_time(self.weekly_default_time.to_naive_time()))
    }

    fn weekly_slots(&self, weekday: Weekday) -> Result<&[Option<ScheduleTime>; 3], ScheduleError> {
        self.weekly_day_times
            .get(&weekday)
            .ok_or_else(|| invalid_schedule(format!("No weekly day times found for {weekday}.")))
    }

    /// C# `weeklyGetNextDate` (BUG-07: an advanced search restarts at the
    /// beginning of the target week).
    fn weekly_get_next_date(&self, date_time: NaiveDateTime) -> Result<NaiveDate, ScheduleError> {
        let frequency = positive_frequency(self.weekly_week_frequency, "Weekly week frequency")?;
        let mut week_index = weekly_get_week_index(self.start_date, date_time)?;
        let remainder = week_index % frequency;
        let week_advanced = remainder > 0;
        if week_advanced {
            week_index += frequency - remainder;
        }
        let start_day_index = if week_advanced {
            0
        } else {
            monday_first_index(weekday_of(date_time.date())) as i64
        };
        for index in start_day_index..=6 {
            if self.weekly_days[index as usize] {
                return add_days_date(
                    beginning_of_week(self.start_date.date()),
                    week_index * 7 + index,
                );
            }
        }
        let first = self
            .weekly_days
            .iter()
            .position(|&active| active)
            .ok_or_else(|| {
                invalid_schedule("No day of the week is active in this schedule.".to_string())
            })? as i64;
        week_index += frequency;
        add_days_date(
            beginning_of_week(self.start_date.date()),
            week_index * 7 + first,
        )
    }

    fn monthly_get_next_date_time_month_date_based(
        &self,
        after: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        let (corrected, mut potential, original_day) =
            self.monthly_get_next_date_month_date_based(after)?;
        if self.monthly_has_advanced_schedule {
            if potential == after.date() {
                let day = advanced_schedule_day(corrected, potential, original_day);
                let slots = self.monthly_date_based_slots(day)?;
                if let Some(slot) = try_get_time_span_after(slots, after.time()) {
                    return Ok(potential.and_time(slot.to_naive_time()));
                }
                let (corrected, next_potential, next_original) = self
                    .monthly_get_next_date_month_date_based(midnight(add_days_date(
                        potential, 1,
                    )?))?;
                potential = next_potential;
                let day = advanced_schedule_day(corrected, potential, next_original);
                let slot = require_first_slot(self.monthly_date_based_slots(day)?)?;
                return Ok(potential.and_time(slot.to_naive_time()));
            }
            let day = advanced_schedule_day(corrected, potential, original_day);
            let slot = require_first_slot(self.monthly_date_based_slots(day)?)?;
            return Ok(potential.and_time(slot.to_naive_time()));
        }
        if potential == after.date() && self.monthly_default_time.to_naive_time() <= after.time() {
            (_, potential, _) = self
                .monthly_get_next_date_month_date_based(midnight(add_days_date(potential, 1)?))?;
        }
        Ok(potential.and_time(self.monthly_default_time.to_naive_time()))
    }

    fn monthly_date_based_slots(
        &self,
        day: u32,
    ) -> Result<&[Option<ScheduleTime>; 3], ScheduleError> {
        self.monthly_month_date_based_day_times
            .get(&((day - 1) as i32))
            .ok_or_else(|| invalid_schedule(format!("No monthly day times found for day {day}.")))
    }

    /// C# `monthlyGetNextDateMonthDateBased`: slightly different signature
    /// as for daily and weekly, because the original (nominal) day is
    /// needed when the date was corrected to the last day of a shorter
    /// month, to look up the advanced slots under the nominal day
    /// (BUG-12). BUG-07: an advanced search restarts at the beginning of
    /// the target month.
    fn monthly_get_next_date_month_date_based(
        &self,
        date_time: NaiveDateTime,
    ) -> Result<(bool, NaiveDate, u32), ScheduleError> {
        let frequency =
            positive_frequency(self.monthly_month_frequency, "Monthly month frequency")?;
        let mut corrected = false;
        let mut month_index = monthly_get_month_index(self.start_date, date_time)?;
        let remainder = month_index % frequency;
        let month_advanced = remainder > 0;
        if month_advanced {
            month_index += frequency - remainder;
        }
        let target_month =
            add_months_to_first(beginning_of_month(self.start_date.date()), month_index)?;
        let max_days = days_in_month(target_month.year(), target_month.month());

        let start_index = if month_advanced {
            0usize
        } else {
            (date_time.day() - 1) as usize
        };
        for index in start_index..31usize {
            if self.monthly_month_date_based_dates[index] {
                let mut day_index = index;
                if (day_index as u32 + 1) > max_days {
                    corrected = true;
                    day_index = (max_days - 1) as usize;
                }
                let next_date = add_days_date(target_month, day_index as i64)?;
                return Ok((corrected, next_date, (index + 1) as u32));
            }
        }

        let first = self
            .monthly_month_date_based_dates
            .iter()
            .position(|&active| active)
            .ok_or_else(|| {
                invalid_schedule("No day of the month is active in this schedule.".to_string())
            })?;
        month_index += frequency;
        let fallback_month =
            add_months_to_first(beginning_of_month(self.start_date.date()), month_index)?;
        // The end-of-month correction applies in the fallback as well (BUG-12).
        let fallback_max_days = days_in_month(fallback_month.year(), fallback_month.month());
        let mut fallback_day = first;
        if (fallback_day as u32 + 1) > fallback_max_days {
            corrected = true;
            fallback_day = (fallback_max_days - 1) as usize;
        }
        let next_date = add_days_date(fallback_month, fallback_day as i64)?;
        Ok((corrected, next_date, (first + 1) as u32))
    }

    fn monthly_get_next_date_time_month_relative_based(
        &self,
        after: NaiveDateTime,
    ) -> Result<NaiveDateTime, ScheduleError> {
        let (combination, mut potential) =
            self.monthly_get_next_date_month_relative_based(after)?;
        if self.monthly_has_advanced_schedule {
            if potential == after.date() {
                let slots = self.monthly_relative_slots(combination)?;
                if let Some(slot) = try_get_time_span_after(slots, after.time()) {
                    return Ok(potential.and_time(slot.to_naive_time()));
                }
                let (next_combination, next_potential) = self
                    .monthly_get_next_date_month_relative_based(midnight(add_days_date(
                        potential, 1,
                    )?))?;
                potential = next_potential;
                let slot = require_first_slot(self.monthly_relative_slots(next_combination)?)?;
                return Ok(potential.and_time(slot.to_naive_time()));
            }
            let slot = require_first_slot(self.monthly_relative_slots(combination)?)?;
            return Ok(potential.and_time(slot.to_naive_time()));
        }
        if potential == after.date() && self.monthly_default_time.to_naive_time() <= after.time() {
            (_, potential) = self.monthly_get_next_date_month_relative_based(midnight(
                add_days_date(potential, 1)?,
            ))?;
        }
        Ok(potential.and_time(self.monthly_default_time.to_naive_time()))
    }

    /// Value-equality lookup in the relative day-times list. Mirrors the
    /// C# dictionary, where a later assignment for the same combination
    /// replaces the earlier one, hence the reverse search.
    fn monthly_relative_slots(
        &self,
        combination: MonthRelativeCombination,
    ) -> Result<&[Option<ScheduleTime>; 3], ScheduleError> {
        self.monthly_month_relative_based_day_times
            .as_ref()
            .and_then(|entries| {
                entries
                    .iter()
                    .rev()
                    .find(|(key, _)| *key == combination)
                    .map(|(_, slots)| slots)
            })
            .ok_or_else(|| {
                invalid_schedule(format!(
                    "No monthly relative day times found for {combination:?}."
                ))
            })
    }

    /// C# `monthlyGetNextDateMonthRelativeBased`: walk the scheduled
    /// months (bounded at 1200) until one contains a date on/after
    /// `date_time`; combinations landing on the same date are dropped,
    /// first combination wins.
    fn monthly_get_next_date_month_relative_based(
        &self,
        date_time: NaiveDateTime,
    ) -> Result<(MonthRelativeCombination, NaiveDate), ScheduleError> {
        if self.monthly_month_relative_based_combinations.is_empty() {
            return Err(invalid_schedule(
                "No month relative day combinations in this schedule.".to_string(),
            ));
        }
        let frequency =
            positive_frequency(self.monthly_month_frequency, "Monthly month frequency")?;
        let mut month_index = monthly_get_month_index(self.start_date, date_time)?;
        let remainder = month_index % frequency;
        if remainder > 0 {
            month_index += frequency - remainder;
        }
        let mut month_start =
            add_months_to_first(beginning_of_month(self.start_date.date()), month_index)?;

        for _ in 0..1200 {
            let mut month_dates: Vec<(MonthRelativeCombination, NaiveDate)> = Vec::new();
            for combination in &self.monthly_month_relative_based_combinations {
                if let Some(date) = monthly_get_day_of_month(
                    month_start,
                    combination.day_of_week,
                    combination.day_position,
                ) && !month_dates.iter().any(|(_, existing)| *existing == date)
                {
                    month_dates.push((*combination, date));
                }
            }
            month_dates.sort_by_key(|entry| entry.1);
            if let Some(entry) = month_dates
                .iter()
                .find(|(_, date)| *date >= date_time.date())
            {
                return Ok(*entry);
            }
            month_start = add_months_to_first(month_start, frequency)?;
        }
        Err(invalid_schedule(
            "No matching date found in this schedule.".to_string(),
        ))
    }

    // ---- Editing setters (Task 4), mirroring Schedule.cs:136-164,190-262,534-1037 ----
    //
    // Documented unification: C# only range-checks indices in the Daily
    // setters (and even there throws InvalidOperationException); the other
    // modes throw inconsistent exceptions (KeyNotFoundException,
    // IndexOutOfRangeException, ArgumentOutOfRangeException) for bad
    // indices or missing day-times entries. Here every invalid index and
    // every missing entry (for slots 1/2) is an explicit
    // `ScheduleError::InvalidSchedule`, validated before any mutation.

    /// C# `StartDate` setter: also resets `uploadedUntil` to `DateTime.MinValue`.
    pub fn set_start_date(&mut self, value: NaiveDateTime) {
        self.start_date = value;
        self.uploaded_until = dotnet_min_naive();
    }

    /// C# `SpecificDateDateTime` setter, with `now` standing in for
    /// `DateTime.Now`: the value must be at least `now + 24h`.
    pub fn set_specific_date_time(
        &mut self,
        value: NaiveDateTime,
        now: NaiveDateTime,
    ) -> Result<(), ScheduleError> {
        let in_24_hours = add_days_datetime(now, 1)?;
        if value < in_24_hours {
            return Err(invalid_schedule(
                "Specific date must be at least 24 hours in the future.".to_string(),
            ));
        }
        self.specific_date_date_time = value;
        Ok(())
    }

    /// C# `DailyHasAdvancedSchedule` setter (plain toggle, no side effect).
    pub fn set_daily_has_advanced_schedule(&mut self, value: bool) {
        self.daily_has_advanced_schedule = value;
    }

    /// C# `WeeklyHasAdvancedSchedule` setter: activating it fills missing
    /// day-times entries for active days (`weeklyCheckDayTimes`).
    pub fn set_weekly_has_advanced_schedule(&mut self, value: bool) {
        if value {
            self.weekly_check_day_times();
        }
        self.weekly_has_advanced_schedule = value;
    }

    /// C# `MonthlyHasAdvancedSchedule` setter: activating it fills missing
    /// entries for the currently selected monthly mode.
    pub fn set_monthly_has_advanced_schedule(&mut self, value: bool) {
        if value {
            if self.monthly_month_date_based {
                self.monthly_month_date_based_check_day_times();
            } else {
                self.monthly_month_relative_based_check_day_times();
            }
        }
        self.monthly_has_advanced_schedule = value;
    }

    /// C# `MonthlyDateBased` setter: switching mode while an advanced
    /// schedule is active fills missing entries for the new mode.
    pub fn set_monthly_month_date_based(&mut self, value: bool) {
        if self.monthly_has_advanced_schedule {
            if value {
                self.monthly_month_date_based_check_day_times();
            } else {
                self.monthly_month_relative_based_check_day_times();
            }
        }
        self.monthly_month_date_based = value;
    }

    /// C# `DailySetDayTime(dayIndex, timeIndex, time)`.
    pub fn daily_set_day_time(
        &mut self,
        day_index: i32,
        time_index: i32,
        time: Option<ScheduleTime>,
    ) -> Result<(), ScheduleError> {
        if !(0..=2).contains(&day_index) {
            return Err(invalid_schedule(
                "dayIndex must be between 0 and 2.".to_string(),
            ));
        }
        let time_index = validate_time_index(time_index)?;
        let messages = daily_slot_messages(day_index);
        if time_index == 0 {
            let current = self
                .daily_day_times
                .get(&day_index)
                .copied()
                .unwrap_or([None; 3]);
            validate_slot(&current, time_index, time, &messages)?;
            self.daily_day_times.entry(day_index).or_insert([None; 3])[time_index] = time;
        } else {
            let slots = self.daily_day_times.get_mut(&day_index).ok_or_else(|| {
                invalid_schedule(format!(
                    "No daily day times found for day index {day_index}."
                ))
            })?;
            validate_slot(slots, time_index, time, &messages)?;
            slots[time_index] = time;
        }
        Ok(())
    }

    /// C# `WeeklySetDayTime(dayOfWeek, timeIndex, time)`.
    pub fn weekly_set_day_time(
        &mut self,
        day_of_week: Weekday,
        time_index: i32,
        time: Option<ScheduleTime>,
    ) -> Result<(), ScheduleError> {
        let time_index = validate_time_index(time_index)?;
        let messages = weekly_slot_messages(day_of_week);
        if time_index == 0 {
            let current = self
                .weekly_day_times
                .get(&day_of_week)
                .copied()
                .unwrap_or([None; 3]);
            validate_slot(&current, time_index, time, &messages)?;
            self.weekly_day_times
                .entry(day_of_week)
                .or_insert([None; 3])[time_index] = time;
        } else {
            let slots = self.weekly_day_times.get_mut(&day_of_week).ok_or_else(|| {
                invalid_schedule(format!("No weekly day times found for {day_of_week}."))
            })?;
            validate_slot(slots, time_index, time, &messages)?;
            slots[time_index] = time;
        }
        Ok(())
    }

    /// C# `MonthlyMonthDateBasedSetDayTime(dayIndex, timeIndex, time)`.
    /// `day_index` is the 0-based day-of-month index (0 = the 1st).
    pub fn monthly_date_based_set_day_time(
        &mut self,
        day_index: i32,
        time_index: i32,
        time: Option<ScheduleTime>,
    ) -> Result<(), ScheduleError> {
        if !(0..=30).contains(&day_index) {
            return Err(invalid_schedule(
                "dayIndex must be between 0 and 30.".to_string(),
            ));
        }
        let time_index = validate_time_index(time_index)?;
        let messages = monthly_slot_messages();
        if time_index == 0 {
            let current = self
                .monthly_month_date_based_day_times
                .get(&day_index)
                .copied()
                .unwrap_or([None; 3]);
            validate_slot(&current, time_index, time, &messages)?;
            self.monthly_month_date_based_day_times
                .entry(day_index)
                .or_insert([None; 3])[time_index] = time;
        } else {
            let slots = self
                .monthly_month_date_based_day_times
                .get_mut(&day_index)
                .ok_or_else(|| {
                    invalid_schedule(format!(
                        "No monthly day times found for day {}.",
                        day_index + 1
                    ))
                })?;
            validate_slot(slots, time_index, time, &messages)?;
            slots[time_index] = time;
        }
        Ok(())
    }

    /// C# `MonthlyMonthRelativeBasedSetDayTime(dayPosition, dayOfWeek, timeIndex, time)`.
    /// Setting slot 0 creates a day-times entry for the combination
    /// (dormant unless the combination is also active); the active
    /// combination list is not modified.
    pub fn monthly_relative_set_day_time(
        &mut self,
        day_position: DayPosition,
        day_of_week: Weekday,
        time_index: i32,
        time: Option<ScheduleTime>,
    ) -> Result<(), ScheduleError> {
        let time_index = validate_time_index(time_index)?;
        let combination = MonthRelativeCombination {
            day_position,
            day_of_week,
        };
        let messages = monthly_slot_messages();
        let no_entry = || {
            invalid_schedule(format!(
                "No monthly relative day times found for {combination:?}."
            ))
        };
        if time_index == 0 {
            let current = self
                .monthly_month_relative_based_day_times
                .as_ref()
                .and_then(|entries| {
                    entries
                        .iter()
                        .rev()
                        .find(|(key, _)| *key == combination)
                        .map(|(_, slots)| *slots)
                })
                .unwrap_or([None; 3]);
            validate_slot(&current, time_index, time, &messages)?;
            let entries = self
                .monthly_month_relative_based_day_times
                .get_or_insert_default();
            if let Some(entry) = entries
                .iter_mut()
                .rev()
                .find(|(key, _)| *key == combination)
            {
                entry.1[time_index] = time;
            } else {
                let mut slots = [None; 3];
                slots[time_index] = time;
                entries.push((combination, slots));
            }
        } else {
            let entries = self
                .monthly_month_relative_based_day_times
                .as_mut()
                .ok_or_else(no_entry)?;
            let entry = entries
                .iter_mut()
                .rev()
                .find(|(key, _)| *key == combination)
                .ok_or_else(no_entry)?;
            validate_slot(&entry.1, time_index, time, &messages)?;
            entry.1[time_index] = time;
        }
        Ok(())
    }

    /// C# `DailySetDayActive(dayIndex, active)`; `day_index` is 1 or 2
    /// (day 1, index 0, is always active). Activating fills a missing
    /// day-times entry with `[00:00:00, None, None]`.
    pub fn daily_set_day_active(
        &mut self,
        day_index: i32,
        active: bool,
    ) -> Result<(), ScheduleError> {
        if !(1..=2).contains(&day_index) {
            return Err(invalid_schedule(
                "dayIndex must be between 1 and 2.".to_string(),
            ));
        }
        let day_index = day_index as usize;
        if active && day_index == 2 && !self.daily_days[1] {
            return Err(invalid_schedule(
                "Day 3 can't be activated if day 2 isn't active.".to_string(),
            ));
        }
        if !active && day_index == 1 && self.daily_days[2] {
            return Err(invalid_schedule(
                "Day 2 can't be deactivated if day 3 is active.".to_string(),
            ));
        }
        if active {
            self.daily_day_times
                .entry(day_index as i32)
                .or_insert(zero_slot());
        }
        self.daily_days[day_index] = active;
        Ok(())
    }

    /// C# `WeeklySetDayActive(dayIndex, active)` with a Monday-first
    /// `day_index` (0 = Monday .. 6 = Sunday). The last active day cannot
    /// be deactivated. While an advanced schedule is active, a missing
    /// entry for the day is filled with `[00:00:00, None, None]`
    /// regardless of the `active` value (C# :860-868, after the
    /// last-active-day check), so deactivating under an advanced schedule
    /// can create a dormant entry; deactivating never removes an entry.
    pub fn weekly_set_day_active(
        &mut self,
        day_index: i32,
        active: bool,
    ) -> Result<(), ScheduleError> {
        if !(0..=6).contains(&day_index) {
            return Err(invalid_schedule(
                "dayIndex must be between 0 and 6.".to_string(),
            ));
        }
        let day_index = day_index as usize;
        let weekday = weekday_from_monday_first_index(day_index);
        if !active && self.weekly_days.iter().filter(|&&day| day).count() < 2 {
            return Err(invalid_schedule(format!(
                "{weekday} is the last active day and can't be disabled."
            )));
        }
        if self.weekly_has_advanced_schedule {
            self.weekly_day_times.entry(weekday).or_insert(zero_slot());
        }
        self.weekly_days[day_index] = active;
        Ok(())
    }

    /// C# `weeklyCheckDayTimes`: fill `[00:00:00, None, None]` for every
    /// active weekday that has no entry yet.
    fn weekly_check_day_times(&mut self) {
        for (day_index, &active) in self.weekly_days.iter().enumerate() {
            if active {
                let weekday = weekday_from_monday_first_index(day_index);
                self.weekly_day_times.entry(weekday).or_insert(zero_slot());
            }
        }
    }

    /// C# `monthlyMonthDateBasedCheckDayTimes`.
    fn monthly_month_date_based_check_day_times(&mut self) {
        for (day_index, &active) in self.monthly_month_date_based_dates.iter().enumerate() {
            if active {
                let key = i32::try_from(day_index).expect("day index fits in i32");
                self.monthly_month_date_based_day_times
                    .entry(key)
                    .or_insert(zero_slot());
            }
        }
    }

    /// C# `monthlyMonthRelativeBasedCheckDayTimes`.
    fn monthly_month_relative_based_check_day_times(&mut self) {
        let combinations = self.monthly_month_relative_based_combinations.clone();
        if combinations.is_empty() {
            return;
        }
        let entries = self
            .monthly_month_relative_based_day_times
            .get_or_insert_default();
        for combination in combinations {
            if !entries.iter().any(|(key, _)| *key == combination) {
                entries.push((combination, zero_slot()));
            }
        }
    }

    /// C# `MonthlyMonthDateBasedSetDayActive(dayIndex, active)` with a
    /// 0-based `day_index` (0 = the 1st). The last active day cannot be
    /// deactivated. Activating while advanced fills a missing entry;
    /// deactivating keeps any existing entry (dormant).
    pub fn monthly_date_based_set_day_active(
        &mut self,
        day_index: i32,
        active: bool,
    ) -> Result<(), ScheduleError> {
        if !(0..=30).contains(&day_index) {
            return Err(invalid_schedule(
                "dayIndex must be between 0 and 30.".to_string(),
            ));
        }
        let day_index = day_index as usize;
        if !active
            && self
                .monthly_month_date_based_dates
                .iter()
                .filter(|&&day| day)
                .count()
                < 2
        {
            return Err(invalid_schedule(format!(
                "{}. is the last active day and can't be disabled.",
                day_index + 1
            )));
        }
        if active && self.monthly_has_advanced_schedule {
            let key = i32::try_from(day_index).expect("day index fits in i32");
            self.monthly_month_date_based_day_times
                .entry(key)
                .or_insert(zero_slot());
        }
        self.monthly_month_date_based_dates[day_index] = active;
        Ok(())
    }

    /// C# `MonthlyMonthRelativeBasedSetDayActive(dayPosition, dayOfWeek, active)`.
    /// The last combination cannot be deactivated. Deactivating removes
    /// the combination but keeps its day-times entry (dormant), so
    /// reactivating revives the kept times. Activating while advanced
    /// fills a missing entry with `[00:00:00, None, None]`.
    pub fn monthly_relative_set_day_active(
        &mut self,
        day_position: DayPosition,
        day_of_week: Weekday,
        active: bool,
    ) -> Result<(), ScheduleError> {
        let combination = MonthRelativeCombination {
            day_position,
            day_of_week,
        };
        if !active && self.monthly_month_relative_based_combinations.len() < 2 {
            return Err(invalid_schedule(
                "Cannot remove last relative day position.".to_string(),
            ));
        }

        let count = self
            .monthly_month_relative_based_combinations
            .iter()
            .filter(|key| **key == combination)
            .count();
        if count > 1 {
            return Err(invalid_schedule(
                "Unexpected MonthRelativeCombination count.".to_string(),
            ));
        }

        if active {
            if count < 1 {
                // C# reuses the day-times key instance when one exists;
                // value equality makes the distinction unobservable here,
                // but a duplicated day-times key is still an error there.
                let day_times_count = self
                    .monthly_month_relative_based_day_times
                    .as_ref()
                    .map(|entries| {
                        entries
                            .iter()
                            .filter(|(key, _)| *key == combination)
                            .count()
                    })
                    .unwrap_or(0);
                if day_times_count > 1 {
                    return Err(invalid_schedule(
                        "Unexpected MonthRelativeCombination count.".to_string(),
                    ));
                }
                self.monthly_month_relative_based_combinations
                    .push(combination);
            }
        } else if count > 0 {
            let position = self
                .monthly_month_relative_based_combinations
                .iter()
                .position(|key| *key == combination)
                .expect("counted combination is present");
            self.monthly_month_relative_based_combinations
                .remove(position);
            // the day-times entry is intentionally kept (dormant)
        }

        if active && self.monthly_has_advanced_schedule {
            let entries = self
                .monthly_month_relative_based_day_times
                .get_or_insert_default();
            if !entries.iter().any(|(key, _)| *key == combination) {
                entries.push((combination, zero_slot()));
            }
        }
        Ok(())
    }

    /// Structural validation of a whole received schedule (Phase 5b
    /// design §4.3), used by `update_template_impl` before a schedule
    /// replacement is stored. Unlike the setters this never mutates or
    /// auto-fills: it checks the incoming value as-is, including dormant
    /// day-times entries, and returns the first violation found.
    ///
    /// Rules, in check order:
    /// 1. The active frequency (daily/weekly/monthly, per
    ///    `schedule_frequency`) is `> 0`; `SpecificDate` has none and
    ///    non-active frequencies are not checked.
    /// 2. Every entry present in the day-times maps satisfies the slot
    ///    rules (existing `validate_slot` messages), daily keys are
    ///    `0..=2`, monthly-date keys are `0..=30`, and monthly-relative
    ///    active combinations and day-times keys are not duplicated.
    /// 3. Daily pair rule: day 3 active requires day 2 active.
    /// 4. Weekly has at least one active day (regardless of the active
    ///    frequency); monthly zero-active checks follow the selected
    ///    monthly mode only (date-based dates when
    ///    `monthly_month_date_based`, relative combinations when not).
    /// 5. Advanced schedule on + an active day/combination whose
    ///    day-times entry is missing is invalid. Monthly is
    ///    mode-conditional: only the selected mode's missing entries
    ///    are checked, mirroring the setters / TS `validateScheduleDraft`.
    ///    This rule uses the one new structural-validation message
    ///    `Missing day-times entry for an active advanced-schedule day.`
    ///    (C# auto-fills such entries, so there is no setter precedent).
    ///
    /// The `SpecificDate` future (+24h) check is deliberately not
    /// applied: a past `specific_date_date_time` is legitimate.
    pub fn validate_structure(&self) -> Result<(), ScheduleError> {
        // 1. Active frequency > 0.
        let active_frequency = match self.schedule_frequency {
            ScheduleFrequency::SpecificDate => None,
            ScheduleFrequency::Daily => Some(self.daily_day_frequency),
            ScheduleFrequency::Weekly => Some(self.weekly_week_frequency),
            ScheduleFrequency::Monthly => Some(self.monthly_month_frequency),
        };
        if let Some(frequency) = active_frequency
            && frequency <= 0
        {
            return Err(invalid_schedule(
                "Only numbers > 0 allowed.".to_string(),
            ));
        }

        // 2. All day-times entries (dormant included): slot rules, key
        // ranges, and monthly-relative duplicates.
        for (day_index, slots) in &self.daily_day_times {
            if !(0..=2).contains(day_index) {
                return Err(invalid_schedule(
                    "dayIndex must be between 0 and 2.".to_string(),
                ));
            }
            validate_slot_triple(slots, &daily_slot_messages(*day_index))?;
        }
        for (weekday, slots) in &self.weekly_day_times {
            validate_slot_triple(slots, &weekly_slot_messages(*weekday))?;
        }
        for (day_index, slots) in &self.monthly_month_date_based_day_times {
            if !(0..=30).contains(day_index) {
                return Err(invalid_schedule(
                    "dayIndex must be between 0 and 30.".to_string(),
                ));
            }
            validate_slot_triple(slots, &monthly_slot_messages())?;
        }
        let mut seen_combinations: Vec<MonthRelativeCombination> = Vec::new();
        for combination in &self.monthly_month_relative_based_combinations {
            if seen_combinations.contains(combination) {
                return Err(invalid_schedule(
                    "Unexpected MonthRelativeCombination count.".to_string(),
                ));
            }
            seen_combinations.push(*combination);
        }
        if let Some(entries) = &self.monthly_month_relative_based_day_times {
            let mut seen_keys: Vec<MonthRelativeCombination> = Vec::new();
            for (combination, slots) in entries {
                if seen_keys.contains(combination) {
                    return Err(invalid_schedule(
                        "Unexpected MonthRelativeCombination count.".to_string(),
                    ));
                }
                seen_keys.push(*combination);
                validate_slot_triple(slots, &monthly_slot_messages())?;
            }
        }

        // 3. Daily pair rule on the incoming booleans (the single-error
        // form of both setter directions).
        if self.daily_days[2] && !self.daily_days[1] {
            return Err(invalid_schedule(
                "Day 3 can't be activated if day 2 isn't active.".to_string(),
            ));
        }

        // 4. Zero-active checks. Weekly applies regardless of the active
        // frequency; monthly follows the selected mode only.
        if !self.weekly_days.iter().any(|&active| active) {
            return Err(invalid_schedule(
                "No day of the week is active in this schedule.".to_string(),
            ));
        }
        if self.monthly_month_date_based {
            if !self
                .monthly_month_date_based_dates
                .iter()
                .any(|&active| active)
            {
                return Err(invalid_schedule(
                    "No day of the month is active in this schedule.".to_string(),
                ));
            }
        } else if self.monthly_month_relative_based_combinations.is_empty() {
            return Err(invalid_schedule(
                "No month relative day combinations in this schedule.".to_string(),
            ));
        }

        // 5. Advanced on + active day/combination with a missing entry.
        // Monthly checks only the selected mode (see doc comment).
        if self.daily_has_advanced_schedule {
            for (day_index, &active) in self.daily_days.iter().enumerate() {
                let key = i32::try_from(day_index).expect("daily day index fits in i32");
                if active && !self.daily_day_times.contains_key(&key) {
                    return Err(missing_day_times_entry_error());
                }
            }
        }
        if self.weekly_has_advanced_schedule {
            for (day_index, &active) in self.weekly_days.iter().enumerate() {
                if active {
                    let weekday = weekday_from_monday_first_index(day_index);
                    if !self.weekly_day_times.contains_key(&weekday) {
                        return Err(missing_day_times_entry_error());
                    }
                }
            }
        }
        if self.monthly_has_advanced_schedule {
            if self.monthly_month_date_based {
                for (day_index, &active) in
                    self.monthly_month_date_based_dates.iter().enumerate()
                {
                    let key = i32::try_from(day_index).expect("day index fits in i32");
                    if active
                        && !self
                            .monthly_month_date_based_day_times
                            .contains_key(&key)
                    {
                        return Err(missing_day_times_entry_error());
                    }
                }
            } else {
                for combination in &self.monthly_month_relative_based_combinations {
                    let present = self
                        .monthly_month_relative_based_day_times
                        .as_ref()
                        .is_some_and(|entries| {
                            entries.iter().any(|(key, _)| key == combination)
                        });
                    if !present {
                        return Err(missing_day_times_entry_error());
                    }
                }
            }
        }

        Ok(())
    }
}

/// The `[00:00:00, None, None]` entry auto-filled by activation and by
/// the `check_day_times` helpers (C# `new TimeSpan()` in slot 0).
fn zero_slot() -> [Option<ScheduleTime>; 3] {
    [Some(default_schedule_time()), None, None]
}

/// Unified time-index validation (see the editing-setters note on `Schedule`).
fn validate_time_index(time_index: i32) -> Result<usize, ScheduleError> {
    usize::try_from(time_index)
        .ok()
        .filter(|index| *index <= 2)
        .ok_or_else(|| invalid_schedule("timeIndex must be between 0 and 2.".to_string()))
}

/// Weekday at a Monday-first index (0 = Monday .. 6 = Sunday), mirroring
/// C# `GetDayOfWeekFromDayIndex`.
fn weekday_from_monday_first_index(day_index: usize) -> Weekday {
    match day_index {
        0 => Weekday::Monday,
        1 => Weekday::Tuesday,
        2 => Weekday::Wednesday,
        3 => Weekday::Thursday,
        4 => Weekday::Friday,
        5 => Weekday::Saturday,
        6 => Weekday::Sunday,
        _ => unreachable!("Monday-first day index is validated to 0..=6 by callers"),
    }
}

/// The six C# slot-rule messages for one mode, in rule order.
struct SlotMessages {
    slot0_unset: String,
    slot0_smaller_than_slot1: String,
    slot1_unset_if_slot2_set: String,
    slot1_order: String,
    slot2_needs_slot1: String,
    slot2_greater_than_slot1: String,
}

fn daily_slot_messages(day_index: i32) -> SlotMessages {
    let day = day_index + 1;
    SlotMessages {
        slot0_unset: format!("Day {day} Time 1 must not be unset."),
        slot0_smaller_than_slot1: format!(
            "Day {day} Time 1 must be smaller than Day {day} Time 2."
        ),
        slot1_unset_if_slot2_set: format!(
            "Day {day} Time 2 can't be unset if Day {day} Time 3 has a value."
        ),
        slot1_order: format!(
            "Day {day} Time 2 must be greater than Day {day} Time 1 and smaller than Day {day} Time 3."
        ),
        slot2_needs_slot1: format!(
            "Day {day} Time 3 can't be set if Day {day} Time 2 has no value."
        ),
        slot2_greater_than_slot1: format!(
            "Day {day} Time 3 must be greater than Day {day} Time 2."
        ),
    }
}

fn weekly_slot_messages(day_of_week: Weekday) -> SlotMessages {
    SlotMessages {
        slot0_unset: "Weekly Time 1 must not be unset.".to_string(),
        slot0_smaller_than_slot1: format!(
            "{day_of_week} Time 1 must be smaller than {day_of_week} Time 2."
        ),
        slot1_unset_if_slot2_set: format!(
            "{day_of_week} Time 2 can't be unset if {day_of_week} Time 3 has a value."
        ),
        slot1_order: format!(
            "{day_of_week} Time 2 must be greater than {day_of_week} Time 1 and smaller than {day_of_week} Time 3."
        ),
        slot2_needs_slot1: format!(
            "{day_of_week} Time 3 can't be set if {day_of_week} Time 2 has no value."
        ),
        slot2_greater_than_slot1: format!(
            "{day_of_week} Time 3 must be greater than {day_of_week} Time 2."
        ),
    }
}

fn monthly_slot_messages() -> SlotMessages {
    SlotMessages {
        slot0_unset: "Monthly Time 1 must not be unset.".to_string(),
        slot0_smaller_than_slot1: "Monthly Time 1 must be smaller than monthly Time 2.".to_string(),
        slot1_unset_if_slot2_set: "Monthly Time 2 can't be unset if Monthly Time 3 has a value."
            .to_string(),
        slot1_order:
            "Monthly Time 2 must be greater than monthly Time 1 and smaller than monthly Time 3."
                .to_string(),
        slot2_needs_slot1: "Monthly Time 3 can't be set if Monthly Time 2 has no value."
            .to_string(),
        slot2_greater_than_slot1: "Monthly Time 3 must be greater than Monthly Time 2.".to_string(),
    }
}

/// The shared slot rules of the four C# `*SetDayTime` methods, validated
/// against the current slots before any mutation. Comparisons against an
/// unset neighbour do not fire (the C# lifted `TimeSpan?` comparisons),
/// except that slot 2 requires slot 1 to be set.
fn validate_slot(
    slots: &[Option<ScheduleTime>; 3],
    time_index: usize,
    time: Option<ScheduleTime>,
    messages: &SlotMessages,
) -> Result<(), ScheduleError> {
    match time_index {
        0 => {
            let Some(time) = time else {
                return Err(invalid_schedule(messages.slot0_unset.clone()));
            };
            if let Some(slot1) = slots[1]
                && time >= slot1
            {
                return Err(invalid_schedule(messages.slot0_smaller_than_slot1.clone()));
            }
        }
        1 => match time {
            None => {
                if slots[2].is_some() {
                    return Err(invalid_schedule(messages.slot1_unset_if_slot2_set.clone()));
                }
            }
            Some(time) => {
                if slots[0].is_some_and(|slot0| time <= slot0)
                    || slots[2].is_some_and(|slot2| time >= slot2)
                {
                    return Err(invalid_schedule(messages.slot1_order.clone()));
                }
            }
        },
        2 => {
            if let Some(time) = time {
                let Some(slot1) = slots[1] else {
                    return Err(invalid_schedule(messages.slot2_needs_slot1.clone()));
                };
                if time <= slot1 {
                    return Err(invalid_schedule(messages.slot2_greater_than_slot1.clone()));
                }
            }
        }
        _ => {
            return Err(invalid_schedule(
                "timeIndex must be between 0 and 2.".to_string(),
            ));
        }
    }
    Ok(())
}

/// Whole-triple slot validation for `validate_structure`: replays
/// `validate_slot` over slots 0, 1, 2 with their current values, so the
/// first violation and its setter message match the TS
/// `firstSlotViolation` precedence exactly (slot 0 rules, then slot 1
/// rules, then slot 2 rules) without duplicating the slot logic.
fn validate_slot_triple(
    slots: &[Option<ScheduleTime>; 3],
    messages: &SlotMessages,
) -> Result<(), ScheduleError> {
    for (time_index, time) in slots.iter().enumerate() {
        validate_slot(slots, time_index, *time, messages)?;
    }
    Ok(())
}

/// The single new structural-validation message (design §4.3 rule 5):
/// an advanced schedule is on but an active day/combination has no
/// day-times entry. C# auto-fills such entries, so no setter precedent
/// exists for this string.
fn missing_day_times_entry_error() -> ScheduleError {
    invalid_schedule(
        "Missing day-times entry for an active advanced-schedule day.".to_string(),
    )
}

fn invalid_schedule(message: String) -> ScheduleError {
    ScheduleError::InvalidSchedule(message)
}

fn positive_frequency(value: i32, name: &str) -> Result<i64, ScheduleError> {
    let value = i64::from(value);
    if value > 0 {
        Ok(value)
    } else {
        Err(invalid_schedule(format!("{name} must be positive.")))
    }
}

fn midnight(date: NaiveDate) -> NaiveDateTime {
    date.and_hms_opt(0, 0, 0)
        .expect("midnight is a valid chrono time")
}

fn add_days_date(date: NaiveDate, days: i64) -> Result<NaiveDate, ScheduleError> {
    date.checked_add_signed(chrono::Duration::days(days))
        .ok_or_else(|| invalid_schedule("date arithmetic out of range".to_string()))
}

fn add_days_datetime(date_time: NaiveDateTime, days: i64) -> Result<NaiveDateTime, ScheduleError> {
    date_time
        .checked_add_signed(chrono::Duration::days(days))
        .ok_or_else(|| invalid_schedule("date arithmetic out of range".to_string()))
}

/// C# `getDayForAdvancedSchedule`.
fn advanced_schedule_day(corrected: bool, potential: NaiveDate, original_day: u32) -> u32 {
    if corrected {
        original_day
    } else {
        potential.day()
    }
}

/// The first advanced slot, mirroring the C# `.Value` on slot 0.
fn require_first_slot(slots: &[Option<ScheduleTime>; 3]) -> Result<ScheduleTime, ScheduleError> {
    slots[0].ok_or_else(|| invalid_schedule("First advanced schedule time is not set.".to_string()))
}

/// C# `*TryGetTimeSpanAfter`: slots are probed in reverse order (2, 1, 0),
/// each hit overwriting the previous candidate, so with ascending slots
/// this is the smallest slot strictly after `time_of_day`; an exact-equal
/// slot is skipped. Returns `None` when no slot qualifies.
fn try_get_time_span_after(
    slots: &[Option<ScheduleTime>; 3],
    time_of_day_after: NaiveTime,
) -> Option<ScheduleTime> {
    let mut result = None;
    for slot in slots.iter().rev() {
        if let Some(slot) = slot
            && slot.to_naive_time() > time_of_day_after
        {
            result = Some(*slot);
        }
    }
    result
}

fn weekday_of(date: NaiveDate) -> Weekday {
    match date.weekday() {
        chrono::Weekday::Mon => Weekday::Monday,
        chrono::Weekday::Tue => Weekday::Tuesday,
        chrono::Weekday::Wed => Weekday::Wednesday,
        chrono::Weekday::Thu => Weekday::Thursday,
        chrono::Weekday::Fri => Weekday::Friday,
        chrono::Weekday::Sat => Weekday::Saturday,
        chrono::Weekday::Sun => Weekday::Sunday,
    }
}

/// C# `weeklyGetBeginningOfWeek` (Monday-first).
fn beginning_of_week(date: NaiveDate) -> NaiveDate {
    let day_index = monday_first_index(weekday_of(date)) as i64;
    date.checked_add_signed(chrono::Duration::days(-day_index))
        .expect("beginning of week stays within the calendar")
}

/// C# `weeklyGetWeekIndex`.
fn weekly_get_week_index(
    start_date: NaiveDateTime,
    end_date: NaiveDateTime,
) -> Result<i64, ScheduleError> {
    if end_date < start_date {
        return Err(invalid_schedule(
            "endDate cannot be less than startDate".to_string(),
        ));
    }
    Ok((beginning_of_week(end_date.date()) - beginning_of_week(start_date.date())).num_days() / 7)
}

/// C# `monthlyGetBeginningOfMonth`.
fn beginning_of_month(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), date.month(), 1)
        .expect("the first of a month is a valid chrono date")
}

/// Add `months` to a first-of-month date (C# `AddMonths` on the 1st).
fn add_months_to_first(date: NaiveDate, months: i64) -> Result<NaiveDate, ScheduleError> {
    debug_assert_eq!(date.day(), 1);
    let total = i64::from(date.year()) * 12 + i64::from(date.month()) - 1 + months;
    let year = i32::try_from(total.div_euclid(12))
        .map_err(|_| invalid_schedule("date arithmetic out of range".to_string()))?;
    let month = (total.rem_euclid(12) + 1) as u32;
    NaiveDate::from_ymd_opt(year, month, 1)
        .ok_or_else(|| invalid_schedule("date arithmetic out of range".to_string()))
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => unreachable!("chrono month is within 1..=12"),
    }
}

/// C# `monthlyGetMonthIndex`.
fn monthly_get_month_index(
    start_date: NaiveDateTime,
    end_date: NaiveDateTime,
) -> Result<i64, ScheduleError> {
    if end_date < start_date {
        return Err(invalid_schedule(
            "endDate cannot be less than startDate".to_string(),
        ));
    }
    Ok(i64::from(
        (end_date.year() - start_date.year()) * 12 + end_date.month() as i32
            - start_date.month() as i32,
    ))
}

/// C# `monthlyGetDayOfMonth`.
fn monthly_get_day_of_month(
    month: NaiveDate,
    day: Weekday,
    day_position: DayPosition,
) -> Option<NaiveDate> {
    let month_first = beginning_of_month(month);
    let searched_day = i64::from(dotnet_day_of_week_number(day));
    let day_position_int = i64::from(day_position.to_u32());
    if day_position_int <= 4 {
        let first_day = i64::from(dotnet_day_of_week_number(weekday_of(month_first)));
        let adjusted_searched = if searched_day < first_day {
            searched_day + 7
        } else {
            searched_day
        };
        let result = month_first.checked_add_signed(chrono::Duration::days(
            (adjusted_searched - first_day) + 7 * day_position_int,
        ))?;
        return (result.month() == month_first.month()).then_some(result);
    }
    let from_last = day_position_int - 5;
    let days_in = days_in_month(month_first.year(), month_first.month());
    let month_last =
        month_first.checked_add_signed(chrono::Duration::days(i64::from(days_in) - 1))?;
    let mut last_day = i64::from(dotnet_day_of_week_number(weekday_of(month_last)));
    if searched_day > last_day {
        last_day += 7;
    }
    let result = month_last.checked_add_signed(chrono::Duration::days(
        (searched_day - last_day) - 7 * from_last,
    ))?;
    (result.month() == month_first.month()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::{DayPosition, ScheduleFrequency, Weekday, monday_first_index};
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

    // ---- get_next_date_time builders (mirror `ScheduleTestData`) ----

    fn dt(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    fn weekly_start() -> NaiveDateTime {
        dt(2026, 1, 5, 0, 0) // a Monday
    }

    fn monthly_start() -> NaiveDateTime {
        dt(2026, 1, 1, 0, 0)
    }

    fn next(schedule: &Schedule, after: NaiveDateTime) -> Result<NaiveDateTime, ScheduleError> {
        schedule.get_next_date_time(after, true, sample_now())
    }

    fn create_weekly(week_frequency: i32, active_days: &[Weekday]) -> Schedule {
        let mut schedule = Schedule::new(sample_now());
        schedule.schedule_frequency = ScheduleFrequency::Weekly;
        schedule.start_date = weekly_start();
        schedule.weekly_week_frequency = week_frequency;
        schedule.weekly_default_time = time(12, 0);
        schedule.weekly_days = [false; 7];
        for weekday in active_days {
            schedule.weekly_days[monday_first_index(*weekday)] = true;
        }
        schedule
    }

    fn create_monthly_date_based(month_frequency: i32, active_days: &[i32]) -> Schedule {
        let mut schedule = Schedule::new(sample_now());
        schedule.schedule_frequency = ScheduleFrequency::Monthly;
        schedule.start_date = monthly_start();
        schedule.monthly_month_frequency = month_frequency;
        schedule.monthly_month_date_based = true;
        schedule.monthly_default_time = time(12, 0);
        schedule.monthly_month_date_based_dates = [false; 31];
        for day in active_days {
            schedule.monthly_month_date_based_dates[(*day - 1) as usize] = true;
        }
        schedule
    }

    fn create_monthly_relative(
        month_frequency: i32,
        day_position: DayPosition,
        day_of_week: Weekday,
    ) -> Schedule {
        let mut schedule = Schedule::new(sample_now());
        let combination = MonthRelativeCombination {
            day_position,
            day_of_week,
        };
        schedule.schedule_frequency = ScheduleFrequency::Monthly;
        schedule.start_date = monthly_start();
        schedule.monthly_month_frequency = month_frequency;
        schedule.monthly_month_date_based = false;
        schedule.monthly_default_time = time(12, 0);
        schedule.monthly_month_relative_based_combinations = vec![combination];
        schedule.monthly_month_relative_based_day_times =
            Some(vec![(combination, first_slot(12, 0))]);
        schedule
    }

    // ---- ScheduleNextDateTests (BUG-07) ----

    #[test]
    fn weekly_every_other_week_monday_cases() {
        let schedule = create_weekly(2, &[Weekday::Monday]);
        for (after, expected) in [
            ((2026, 1, 7, 9, 0), (2026, 1, 19, 12, 0)), // target week, Monday already passed
            ((2026, 1, 14, 9, 0), (2026, 1, 19, 12, 0)), // off week
            ((2026, 1, 19, 11, 0), (2026, 1, 19, 12, 0)), // target Monday before default time
            ((2026, 1, 19, 13, 0), (2026, 2, 2, 12, 0)), // target Monday after default time
        ] {
            assert_eq!(
                next(&schedule, dt(after.0, after.1, after.2, after.3, after.4)),
                Ok(dt(
                    expected.0, expected.1, expected.2, expected.3, expected.4
                ))
            );
        }
    }

    #[test]
    fn weekly_every_third_week_friday_asked_on_saturday_of_off_week() {
        // target weeks start 2026-01-05, 2026-01-26, ...; Fridays: 2026-01-09, 2026-01-30
        let schedule = create_weekly(3, &[Weekday::Friday]);
        assert_eq!(
            next(&schedule, dt(2026, 1, 17, 9, 0)),
            Ok(dt(2026, 1, 30, 12, 0))
        );
    }

    #[test]
    fn weekly_every_week_monday_and_thursday_asked_on_tuesday() {
        let schedule = create_weekly(1, &[Weekday::Monday, Weekday::Thursday]);
        assert_eq!(
            next(&schedule, dt(2026, 1, 6, 9, 0)),
            Ok(dt(2026, 1, 8, 12, 0))
        );
    }

    #[test]
    fn monthly_every_other_month_on_5th_cases() {
        let schedule = create_monthly_date_based(2, &[5]);
        for (after, expected) in [
            ((2026, 2, 20, 9, 0), (2026, 3, 5, 12, 0)), // off month
            ((2026, 1, 20, 9, 0), (2026, 3, 5, 12, 0)), // target month, day already passed
            ((2026, 3, 5, 11, 0), (2026, 3, 5, 12, 0)), // target day before default time
        ] {
            assert_eq!(
                next(&schedule, dt(after.0, after.1, after.2, after.3, after.4)),
                Ok(dt(
                    expected.0, expected.1, expected.2, expected.3, expected.4
                ))
            );
        }
    }

    #[test]
    fn monthly_every_other_month_on_10th_and_20th_asked_in_off_month() {
        let schedule = create_monthly_date_based(2, &[10, 20]);
        assert_eq!(
            next(&schedule, dt(2026, 2, 15, 9, 0)),
            Ok(dt(2026, 3, 10, 12, 0))
        );
    }

    #[test]
    fn monthly_relative_first_monday_asked_after_january_date() {
        let schedule = create_monthly_relative(1, DayPosition::First, Weekday::Monday);
        assert_eq!(
            next(&schedule, dt(2026, 1, 20, 9, 0)),
            Ok(dt(2026, 2, 2, 12, 0))
        );
    }

    #[test]
    fn monthly_relative_second_friday_every_other_month_asked_in_off_month() {
        let schedule = create_monthly_relative(2, DayPosition::Second, Weekday::Friday);
        assert_eq!(
            next(&schedule, dt(2026, 2, 10, 9, 0)),
            Ok(dt(2026, 3, 13, 12, 0))
        );
    }

    // ---- ScheduleEdgeCaseTests (BUG-12) ----

    #[test]
    fn monthly_on_31st_asked_after_january_31st_clamps_to_end_of_february() {
        let schedule = create_monthly_date_based(1, &[31]);
        assert_eq!(
            next(&schedule, dt(2026, 1, 31, 13, 0)),
            Ok(dt(2026, 2, 28, 12, 0))
        );
    }

    #[test]
    fn monthly_on_30th_asked_after_january_31st_clamps_to_end_of_february() {
        // the fallback into the next month must clamp as well
        let schedule = create_monthly_date_based(1, &[30]);
        assert_eq!(
            next(&schedule, dt(2026, 1, 31, 13, 0)),
            Ok(dt(2026, 2, 28, 12, 0))
        );
    }

    #[test]
    fn weekly_no_active_day_errors_invalid_schedule() {
        let schedule: Schedule = serde_json::from_value(json!({
            "scheduleFrequency": 2,
            "startDate": "2026-01-05T00:00:00",
            "weeklyWeekFrequency": 1,
            "weeklyDefaultTime": "12:00:00",
            "weeklyDays": [false, false, false, false, false, false, false]
        }))
        .unwrap();
        assert_eq!(
            next(&schedule, dt(2026, 1, 7, 0, 0)),
            Err(ScheduleError::InvalidSchedule(
                "No day of the week is active in this schedule.".to_string()
            ))
        );
    }

    #[test]
    fn monthly_date_based_no_active_day_errors_invalid_schedule() {
        let schedule: Schedule = serde_json::from_value(json!({
            "scheduleFrequency": 3,
            "startDate": "2026-01-01T00:00:00",
            "monthlyMonthFrequency": 1,
            "monthlyMonthDateBased": true,
            "monthlyDefaultTime": "12:00:00",
            "monthlyMonthDateBasedDates": vec![false; 31]
        }))
        .unwrap();
        assert_eq!(
            next(&schedule, dt(2026, 1, 7, 0, 0)),
            Err(ScheduleError::InvalidSchedule(
                "No day of the month is active in this schedule.".to_string()
            ))
        );
    }

    #[test]
    fn monthly_relative_no_combinations_errors_invalid_schedule() {
        let schedule: Schedule = serde_json::from_value(json!({
            "scheduleFrequency": 3,
            "startDate": "2026-01-01T00:00:00",
            "monthlyMonthFrequency": 1,
            "monthlyMonthDateBased": false,
            "monthlyDefaultTime": "12:00:00",
            "monthlyMonthRelativeBasedCombinations": []
        }))
        .unwrap();
        assert_eq!(
            next(&schedule, dt(2026, 1, 7, 0, 0)),
            Err(ScheduleError::InvalidSchedule(
                "No month relative day combinations in this schedule.".to_string()
            ))
        );
    }

    // ---- ScheduleCopyTests (calculation part; JSON equality is Task 4) ----

    #[test]
    fn copy_keeps_uploaded_until_and_ignore_uploads_before_and_calculates_same() {
        let mut schedule = create_weekly(1, &[Weekday::Monday]);
        schedule.uploaded_until = dt(2026, 3, 1, 10, 30);
        schedule.ignore_uploads_before = Some(dt(2026, 2, 1, 0, 0));

        let copy = schedule.clone();

        assert_eq!(copy.uploaded_until, schedule.uploaded_until);
        assert_eq!(copy.ignore_uploads_before, schedule.ignore_uploads_before);
        let expected = Ok(dt(2026, 1, 12, 12, 0));
        assert_eq!(next(&schedule, dt(2026, 1, 7, 9, 0)), expected);
        assert_eq!(next(&copy, dt(2026, 1, 7, 9, 0)), expected);
    }

    // ---- MonthRelativeCombinationTests (calculation parts, BUG-22) ----

    #[test]
    fn advanced_relative_load_roundtrip_calculates_with_day_times() {
        let combination = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let mut schedule = create_monthly_relative(1, DayPosition::Second, Weekday::Friday);
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_relative_based_day_times =
            Some(vec![(combination, first_slot(8, 30))]);

        let loaded: Schedule =
            serde_json::from_value(serde_json::to_value(&schedule).unwrap()).unwrap();

        let expected = Ok(dt(2026, 2, 13, 8, 30));
        assert_eq!(next(&loaded, dt(2026, 1, 20, 9, 0)), expected);
        assert_eq!(next(&loaded.clone(), dt(2026, 1, 20, 9, 0)), expected);
    }

    #[test]
    fn deactivated_combination_keeps_day_times_and_applies_them_on_reactivation() {
        let first_monday = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        let second_friday = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let mut schedule = create_monthly_relative(1, DayPosition::Second, Weekday::Friday);
        schedule.monthly_has_advanced_schedule = true;
        // Dormant (deactivated) first-Monday entry keeps its day times.
        schedule.monthly_month_relative_based_day_times = Some(vec![
            (second_friday, first_slot(8, 30)),
            (first_monday, first_slot(7, 15)),
        ]);

        let mut loaded: Schedule =
            serde_json::from_value(serde_json::to_value(&schedule).unwrap()).unwrap();

        // still inactive after the roundtrip: the second Friday wins
        assert_eq!(
            next(&loaded, dt(2026, 1, 20, 9, 0)),
            Ok(dt(2026, 2, 13, 8, 30))
        );

        // after reactivation its kept day time applies: the first Monday at 7:15
        loaded
            .monthly_month_relative_based_combinations
            .push(first_monday);
        assert_eq!(
            next(&loaded, dt(2026, 1, 20, 9, 0)),
            Ok(dt(2026, 2, 2, 7, 15))
        );
    }

    // ---- Additional branch coverage (no C# golden cases) ----

    #[test]
    fn specific_date_is_now_based_and_ignores_after() {
        let now = dt(2026, 1, 1, 10, 0);
        let mut schedule = Schedule::new(now);
        schedule.schedule_frequency = ScheduleFrequency::SpecificDate;

        // A specific date at least 24h after `now` is returned unchanged,
        // whatever `after` says.
        schedule.specific_date_date_time = dt(2026, 1, 5, 9, 30);
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 2, 1, 0, 0), true, now),
            Ok(dt(2026, 1, 5, 9, 30))
        );

        // Too soon: tomorrow at the specific time of day (still >= now+24h).
        schedule.specific_date_date_time = dt(2026, 1, 1, 12, 0);
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 2, 1, 0, 0), true, now),
            Ok(dt(2026, 1, 2, 12, 0))
        );

        // Tomorrow at the specific time would precede now+24h: one more day.
        schedule.specific_date_date_time = dt(2026, 1, 1, 9, 0);
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 2, 1, 0, 0), true, now),
            Ok(dt(2026, 1, 3, 9, 0))
        );
    }

    #[test]
    fn daily_every_other_day_default_time_cases() {
        let mut schedule = Schedule::new(sample_now());
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = dt(2026, 1, 1, 0, 0);
        schedule.daily_day_frequency = 2;
        schedule.daily_default_time = time(12, 0);
        schedule.daily_has_advanced_schedule = false;

        for (after, expected) in [
            ((2026, 1, 1, 11, 0), (2026, 1, 1, 12, 0)),
            ((2026, 1, 1, 13, 0), (2026, 1, 3, 12, 0)),
            ((2026, 1, 2, 9, 0), (2026, 1, 3, 12, 0)),
            // exact default time on the day: `<=` pushes to the next scheduled day
            ((2026, 1, 3, 12, 0), (2026, 1, 5, 12, 0)),
        ] {
            assert_eq!(
                next(&schedule, dt(after.0, after.1, after.2, after.3, after.4)),
                Ok(dt(
                    expected.0, expected.1, expected.2, expected.3, expected.4
                ))
            );
        }
    }

    #[test]
    fn daily_advanced_slots_are_strictly_after_and_next_day_uses_slot0() {
        let mut schedule = Schedule::new(sample_now());
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = dt(2026, 1, 1, 0, 0);
        schedule.daily_day_frequency = 1;
        schedule.daily_days = [true, false, false];
        schedule.daily_has_advanced_schedule = true;
        schedule.daily_day_times =
            BTreeMap::from([(0, [Some(time(8, 0)), Some(time(9, 0)), Some(time(10, 0))])]);

        assert_eq!(
            next(&schedule, dt(2026, 1, 1, 8, 30)),
            Ok(dt(2026, 1, 1, 9, 0))
        );
        // exact-equal time is skipped
        assert_eq!(
            next(&schedule, dt(2026, 1, 1, 9, 0)),
            Ok(dt(2026, 1, 1, 10, 0))
        );
        assert_eq!(
            next(&schedule, dt(2026, 1, 1, 10, 0)),
            Ok(dt(2026, 1, 2, 8, 0))
        );
    }

    #[test]
    fn weekly_advanced_slots_are_strictly_after_and_next_week_uses_slot0() {
        let mut schedule = create_weekly(1, &[Weekday::Monday]);
        schedule.weekly_has_advanced_schedule = true;
        schedule.weekly_day_times = BTreeMap::from([(
            Weekday::Monday,
            [Some(time(8, 0)), Some(time(9, 0)), Some(time(10, 0))],
        )]);

        assert_eq!(
            next(&schedule, dt(2026, 1, 5, 8, 30)),
            Ok(dt(2026, 1, 5, 9, 0))
        );
        assert_eq!(
            next(&schedule, dt(2026, 1, 5, 10, 0)),
            Ok(dt(2026, 1, 12, 8, 0))
        );
        assert_eq!(
            next(&schedule, dt(2026, 1, 6, 9, 0)),
            Ok(dt(2026, 1, 12, 8, 0))
        );
    }

    #[test]
    fn lower_bound_clamp_applies_when_not_ignoring_start_date_limitations() {
        let mut schedule = create_weekly(1, &[Weekday::Monday]);
        let now = dt(2026, 1, 6, 11, 0);

        // now + 24h clamps `after` (2026-01-07 09:00) to 2026-01-07 11:00,
        // still landing on the next Monday.
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 1, 7, 9, 0), false, now),
            Ok(dt(2026, 1, 12, 12, 0))
        );

        // uploadedUntil clamps further when not ignoring.
        schedule.uploaded_until = dt(2026, 1, 13, 9, 0);
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 1, 7, 9, 0), false, now),
            Ok(dt(2026, 1, 19, 12, 0))
        );

        // ... but is ignored when ignoring start-date limitations.
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 1, 7, 9, 0), true, now),
            Ok(dt(2026, 1, 12, 12, 0))
        );

        // startDate always clamps, even when ignoring.
        assert_eq!(
            schedule.get_next_date_time(dt(2026, 1, 1, 9, 0), true, now),
            Ok(dt(2026, 1, 5, 12, 0))
        );
    }

    #[test]
    fn monthly_date_based_advanced_clamped_day_uses_nominal_day_slots() {
        let mut schedule = create_monthly_date_based(1, &[31]);
        schedule.monthly_has_advanced_schedule = true;
        // Nominal day 31 (key 30) carries the 08:30 slot; Feb 28 itself
        // (key 27) carries a different one that must not be picked.
        schedule.monthly_month_date_based_day_times = BTreeMap::from([
            (30, [Some(time(8, 30)), Some(time(9, 30)), None]),
            (27, first_slot(7, 15)),
        ]);

        // Same-day clamp: Feb 28 07:00 looks up the nominal day-31 slots.
        assert_eq!(
            next(&schedule, dt(2026, 2, 28, 7, 0)),
            Ok(dt(2026, 2, 28, 8, 30))
        );
        // Future clamp: slot 0 of the nominal day is used.
        assert_eq!(
            next(&schedule, dt(2026, 1, 31, 13, 0)),
            Ok(dt(2026, 2, 28, 8, 30))
        );
    }

    #[test]
    fn monthly_relative_advanced_same_day_slots_are_strictly_after() {
        let combination = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let mut schedule = create_monthly_relative(1, DayPosition::Second, Weekday::Friday);
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_relative_based_day_times = Some(vec![(
            combination,
            [Some(time(8, 30)), Some(time(9, 30)), None],
        )]);

        // 2026-02-13 is the second Friday of February 2026.
        assert_eq!(
            next(&schedule, dt(2026, 2, 13, 7, 0)),
            Ok(dt(2026, 2, 13, 8, 30))
        );
        // exact-equal time is skipped
        assert_eq!(
            next(&schedule, dt(2026, 2, 13, 8, 30)),
            Ok(dt(2026, 2, 13, 9, 30))
        );
        // after the last slot: next month's second Friday (2026-03-13), slot 0
        assert_eq!(
            next(&schedule, dt(2026, 2, 13, 9, 30)),
            Ok(dt(2026, 3, 13, 8, 30))
        );
    }

    #[test]
    fn zero_frequency_returns_invalid_schedule_instead_of_dividing_by_zero() {
        let mut schedule = Schedule::new(sample_now());
        schedule.schedule_frequency = ScheduleFrequency::Daily;
        schedule.start_date = dt(2026, 1, 1, 0, 0);
        schedule.daily_day_frequency = 0;
        assert!(matches!(
            next(&schedule, dt(2026, 1, 7, 9, 0)),
            Err(ScheduleError::InvalidSchedule(_))
        ));
    }

    // ---- Schedule editing: set_day_time slot rules (Task 4) ----

    #[test]
    fn daily_set_day_time_slot_rules() {
        let mut schedule = Schedule::new(sample_now());
        assert_eq!(
            schedule.daily_set_day_time(0, 0, None),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 1 must not be unset.".to_string()
            ))
        );
        assert!(matches!(
            schedule.daily_set_day_time(3, 0, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.daily_set_day_time(-1, 0, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.daily_set_day_time(0, 3, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.daily_set_day_time(0, -1, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        // slot 2 without slot 1
        assert_eq!(
            schedule.daily_set_day_time(0, 2, Some(time(10, 0))),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 3 can't be set if Day 1 Time 2 has no value.".to_string()
            ))
        );

        schedule.daily_set_day_time(0, 0, Some(time(8, 0))).unwrap();
        // slot 1 must be strictly greater than slot 0 (equal counts as violation)
        assert!(schedule.daily_set_day_time(0, 1, Some(time(8, 0))).is_err());
        assert!(schedule.daily_set_day_time(0, 1, Some(time(7, 0))).is_err());
        schedule.daily_set_day_time(0, 1, Some(time(9, 0))).unwrap();
        // slot 0 must stay strictly smaller than slot 1
        assert!(schedule.daily_set_day_time(0, 0, Some(time(9, 0))).is_err());
        assert!(
            schedule
                .daily_set_day_time(0, 0, Some(time(10, 0)))
                .is_err()
        );
        // failed operations did not mutate the entry
        assert_eq!(
            schedule.daily_day_times[&0],
            [Some(time(8, 0)), Some(time(9, 0)), None]
        );

        // slot 2 must be strictly greater than slot 1
        assert!(schedule.daily_set_day_time(0, 2, Some(time(9, 0))).is_err());
        assert!(
            schedule
                .daily_set_day_time(0, 2, Some(time(8, 30)))
                .is_err()
        );
        schedule
            .daily_set_day_time(0, 2, Some(time(10, 0)))
            .unwrap();

        // slot 1 cannot be unset (or moved to/past slot 2) while slot 2 is set
        assert_eq!(
            schedule.daily_set_day_time(0, 1, None),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 2 can't be unset if Day 1 Time 3 has a value.".to_string()
            ))
        );
        assert!(
            schedule
                .daily_set_day_time(0, 1, Some(time(10, 0)))
                .is_err()
        );

        schedule.daily_set_day_time(0, 2, None).unwrap();
        schedule.daily_set_day_time(0, 1, None).unwrap();
        assert_eq!(schedule.daily_day_times[&0], first_slot(8, 0));
    }

    #[test]
    fn daily_set_day_time_creates_entry_for_slot0_and_requires_entry_for_later_slots() {
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.clear();

        assert!(schedule.daily_set_day_time(1, 1, Some(time(9, 0))).is_err());
        assert_eq!(
            schedule.daily_set_day_time(1, 0, None),
            Err(ScheduleError::InvalidSchedule(
                "Day 2 Time 1 must not be unset.".to_string()
            ))
        );
        // the failed slot-0 unset did not create an entry
        assert!(!schedule.daily_day_times.contains_key(&1));

        schedule.daily_set_day_time(1, 0, Some(time(8, 0))).unwrap();
        assert_eq!(schedule.daily_day_times[&1], first_slot(8, 0));
    }

    #[test]
    fn weekly_set_day_time_slot_rules() {
        let mut schedule = Schedule::new(sample_now());
        assert_eq!(
            schedule.weekly_set_day_time(Weekday::Tuesday, 0, None),
            Err(ScheduleError::InvalidSchedule(
                "Weekly Time 1 must not be unset.".to_string()
            ))
        );
        assert!(!schedule.weekly_day_times.contains_key(&Weekday::Tuesday));
        // unified index validation (C# only checks indices for Daily)
        assert!(matches!(
            schedule.weekly_set_day_time(Weekday::Tuesday, 3, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.weekly_set_day_time(Weekday::Tuesday, -1, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        // later slots require an existing entry
        assert!(
            schedule
                .weekly_set_day_time(Weekday::Tuesday, 1, Some(time(9, 0)))
                .is_err()
        );

        schedule
            .weekly_set_day_time(Weekday::Tuesday, 0, Some(time(8, 0)))
            .unwrap();
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Tuesday],
            first_slot(8, 0)
        );
        assert_eq!(
            schedule.weekly_set_day_time(Weekday::Tuesday, 2, Some(time(10, 0))),
            Err(ScheduleError::InvalidSchedule(
                "Tuesday Time 3 can't be set if Tuesday Time 2 has no value.".to_string()
            ))
        );
        assert!(
            schedule
                .weekly_set_day_time(Weekday::Tuesday, 1, Some(time(8, 0)))
                .is_err()
        );
        assert!(
            schedule
                .weekly_set_day_time(Weekday::Tuesday, 1, Some(time(7, 0)))
                .is_err()
        );
        schedule
            .weekly_set_day_time(Weekday::Tuesday, 1, Some(time(9, 0)))
            .unwrap();
        assert!(
            schedule
                .weekly_set_day_time(Weekday::Tuesday, 0, Some(time(9, 0)))
                .is_err()
        );
        assert!(
            schedule
                .weekly_set_day_time(Weekday::Tuesday, 2, Some(time(9, 0)))
                .is_err()
        );
        schedule
            .weekly_set_day_time(Weekday::Tuesday, 2, Some(time(10, 0)))
            .unwrap();
        assert_eq!(
            schedule.weekly_set_day_time(Weekday::Tuesday, 1, None),
            Err(ScheduleError::InvalidSchedule(
                "Tuesday Time 2 can't be unset if Tuesday Time 3 has a value.".to_string()
            ))
        );

        schedule
            .weekly_set_day_time(Weekday::Tuesday, 2, None)
            .unwrap();
        schedule
            .weekly_set_day_time(Weekday::Tuesday, 1, None)
            .unwrap();
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Tuesday],
            first_slot(8, 0)
        );
    }

    #[test]
    fn monthly_date_based_set_day_time_slot_rules() {
        let mut schedule = Schedule::new(sample_now());
        assert_eq!(
            schedule.monthly_date_based_set_day_time(30, 0, None),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 1 must not be unset.".to_string()
            ))
        );
        assert!(
            !schedule
                .monthly_month_date_based_day_times
                .contains_key(&30)
        );
        assert!(matches!(
            schedule.monthly_date_based_set_day_time(31, 0, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.monthly_date_based_set_day_time(-1, 0, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.monthly_date_based_set_day_time(30, 3, Some(time(8, 0))),
            Err(ScheduleError::InvalidSchedule(_))
        ));

        schedule
            .monthly_date_based_set_day_time(30, 0, Some(time(8, 0)))
            .unwrap();
        assert_eq!(
            schedule.monthly_month_date_based_day_times[&30],
            first_slot(8, 0)
        );
        assert_eq!(
            schedule.monthly_date_based_set_day_time(30, 2, Some(time(10, 0))),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 3 can't be set if Monthly Time 2 has no value.".to_string()
            ))
        );
        assert!(
            schedule
                .monthly_date_based_set_day_time(30, 1, Some(time(8, 0)))
                .is_err()
        );
        schedule
            .monthly_date_based_set_day_time(30, 1, Some(time(9, 0)))
            .unwrap();
        assert_eq!(
            schedule.monthly_date_based_set_day_time(30, 0, Some(time(9, 0))),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 1 must be smaller than monthly Time 2.".to_string()
            ))
        );
        assert!(
            schedule
                .monthly_date_based_set_day_time(30, 2, Some(time(9, 0)))
                .is_err()
        );
        schedule
            .monthly_date_based_set_day_time(30, 2, Some(time(10, 0)))
            .unwrap();
        assert_eq!(
            schedule.monthly_date_based_set_day_time(30, 1, None),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 2 can't be unset if Monthly Time 3 has a value.".to_string()
            ))
        );
    }

    #[test]
    fn monthly_relative_set_day_time_slot_rules_and_dormant_creation() {
        let mut schedule = Schedule::new(sample_now());
        let first_monday = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        let second_friday = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };

        assert_eq!(
            schedule.monthly_relative_set_day_time(DayPosition::Second, Weekday::Friday, 0, None),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 1 must not be unset.".to_string()
            ))
        );
        assert_eq!(
            schedule
                .monthly_month_relative_based_day_times
                .as_ref()
                .unwrap()
                .len(),
            1
        );
        assert!(matches!(
            schedule.monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                3,
                Some(time(8, 0))
            ),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(
            schedule
                .monthly_relative_set_day_time(
                    DayPosition::Second,
                    Weekday::Friday,
                    1,
                    Some(time(9, 0))
                )
                .is_err()
        );

        schedule
            .monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                0,
                Some(time(8, 30)),
            )
            .unwrap();
        // slot 0 creates a (dormant) day-times entry without activating the combination
        assert_eq!(
            schedule.monthly_month_relative_based_combinations,
            vec![first_monday]
        );
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![
                (first_monday, first_slot(0, 0)),
                (second_friday, first_slot(8, 30)),
            ])
        );

        assert_eq!(
            schedule.monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                2,
                Some(time(10, 0))
            ),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 3 can't be set if Monthly Time 2 has no value.".to_string()
            ))
        );
        assert!(
            schedule
                .monthly_relative_set_day_time(
                    DayPosition::Second,
                    Weekday::Friday,
                    1,
                    Some(time(8, 30))
                )
                .is_err()
        );
        schedule
            .monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                1,
                Some(time(9, 30)),
            )
            .unwrap();
        assert!(
            schedule
                .monthly_relative_set_day_time(
                    DayPosition::Second,
                    Weekday::Friday,
                    2,
                    Some(time(9, 30))
                )
                .is_err()
        );
        schedule
            .monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                2,
                Some(time(10, 30)),
            )
            .unwrap();
        assert!(
            schedule
                .monthly_relative_set_day_time(DayPosition::Second, Weekday::Friday, 1, None)
                .is_err()
        );
    }

    #[test]
    fn monthly_relative_set_day_time_materializes_none_day_times() {
        let mut schedule: Schedule = serde_json::from_value(json!({})).unwrap();
        assert_eq!(schedule.monthly_month_relative_based_day_times, None);
        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        schedule
            .monthly_relative_set_day_time(DayPosition::First, Weekday::Monday, 0, Some(time(7, 0)))
            .unwrap();
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![(combination, first_slot(7, 0))])
        );
    }

    // ---- Schedule editing: set_day_active rules + auto-fill (Task 4) ----

    #[test]
    fn daily_set_day_active_rules_and_autofill() {
        let mut schedule = Schedule::new(sample_now());
        assert_eq!(
            schedule.daily_set_day_active(0, true),
            Err(ScheduleError::InvalidSchedule(
                "dayIndex must be between 1 and 2.".to_string()
            ))
        );
        assert!(matches!(
            schedule.daily_set_day_active(3, true),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.daily_set_day_active(-1, true),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert_eq!(
            schedule.daily_set_day_active(2, true),
            Err(ScheduleError::InvalidSchedule(
                "Day 3 can't be activated if day 2 isn't active.".to_string()
            ))
        );

        schedule.daily_set_day_active(1, true).unwrap();
        // activation auto-fills [00:00:00, None, None] (daily is not gated on advanced)
        assert!(schedule.daily_days[1]);
        assert_eq!(schedule.daily_day_times[&1], first_slot(0, 0));

        schedule.daily_set_day_active(2, true).unwrap();
        assert_eq!(schedule.daily_day_times[&2], first_slot(0, 0));
        assert_eq!(
            schedule.daily_set_day_active(1, false),
            Err(ScheduleError::InvalidSchedule(
                "Day 2 can't be deactivated if day 3 is active.".to_string()
            ))
        );

        schedule.daily_set_day_active(2, false).unwrap();
        assert!(!schedule.daily_days[2]);
        // deactivation keeps the (dormant) day-times entry
        assert!(schedule.daily_day_times.contains_key(&2));

        schedule.daily_set_day_active(1, false).unwrap();
        assert_eq!(schedule.daily_days, [true, false, false]);
    }

    #[test]
    fn weekly_set_day_active_last_day_and_advanced_autofill() {
        let mut schedule = Schedule::new(sample_now()); // only Monday active
        assert_eq!(
            schedule.weekly_set_day_active(0, false),
            Err(ScheduleError::InvalidSchedule(
                "Monday is the last active day and can't be disabled.".to_string()
            ))
        );
        assert!(matches!(
            schedule.weekly_set_day_active(7, true),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.weekly_set_day_active(-1, true),
            Err(ScheduleError::InvalidSchedule(_))
        ));

        // activating a day without an advanced schedule does not fill an entry
        schedule.weekly_set_day_active(1, true).unwrap();
        assert!(schedule.weekly_days[1]);
        assert!(!schedule.weekly_day_times.contains_key(&Weekday::Tuesday));

        // activating the advanced schedule fills entries for active days only
        schedule.set_weekly_has_advanced_schedule(true);
        assert!(schedule.weekly_has_advanced_schedule);
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Tuesday],
            first_slot(0, 0)
        );
        assert!(!schedule.weekly_day_times.contains_key(&Weekday::Wednesday));

        // activating a day while advanced fills its entry
        schedule.weekly_set_day_active(2, true).unwrap();
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Wednesday],
            first_slot(0, 0)
        );

        // deactivating keeps the dormant entry
        schedule.weekly_set_day_active(2, false).unwrap();
        assert!(!schedule.weekly_days[2]);
        assert!(schedule.weekly_day_times.contains_key(&Weekday::Wednesday));

        schedule.weekly_set_day_active(1, false).unwrap();
        assert_eq!(
            schedule.weekly_set_day_active(0, false),
            Err(ScheduleError::InvalidSchedule(
                "Monday is the last active day and can't be disabled.".to_string()
            ))
        );
    }

    #[test]
    fn weekly_set_day_active_fills_missing_entry_even_when_deactivating() {
        // C# WeeklySetDayActive fills a missing entry whenever the advanced
        // schedule is on, regardless of the `active` value (after the
        // last-active-day check): deactivating creates a dormant entry.
        let mut schedule = Schedule::new(sample_now()); // only Monday active
        schedule.weekly_set_day_active(1, true).unwrap(); // Tuesday, not advanced yet
        assert!(!schedule.weekly_day_times.contains_key(&Weekday::Tuesday));
        // enable advanced directly so the Tuesday entry stays missing
        schedule.weekly_has_advanced_schedule = true;

        schedule.weekly_set_day_active(1, false).unwrap();
        assert!(!schedule.weekly_days[1]);
        assert_eq!(
            schedule.weekly_day_times[&Weekday::Tuesday],
            first_slot(0, 0)
        );
    }

    #[test]
    fn monthly_date_based_set_day_active_last_day_and_advanced_autofill() {
        let mut schedule = Schedule::new(sample_now()); // only day index 0 active
        assert_eq!(
            schedule.monthly_date_based_set_day_active(0, false),
            Err(ScheduleError::InvalidSchedule(
                "1. is the last active day and can't be disabled.".to_string()
            ))
        );
        assert!(matches!(
            schedule.monthly_date_based_set_day_active(31, true),
            Err(ScheduleError::InvalidSchedule(_))
        ));
        assert!(matches!(
            schedule.monthly_date_based_set_day_active(-1, true),
            Err(ScheduleError::InvalidSchedule(_))
        ));

        schedule.monthly_date_based_set_day_active(4, true).unwrap();
        assert!(!schedule.monthly_month_date_based_day_times.contains_key(&4));

        schedule.set_monthly_has_advanced_schedule(true);
        assert_eq!(
            schedule.monthly_month_date_based_day_times[&4],
            first_slot(0, 0)
        );
        assert!(!schedule.monthly_month_date_based_day_times.contains_key(&5));

        schedule.monthly_date_based_set_day_active(5, true).unwrap();
        assert_eq!(
            schedule.monthly_month_date_based_day_times[&5],
            first_slot(0, 0)
        );

        schedule
            .monthly_date_based_set_day_active(5, false)
            .unwrap();
        assert!(schedule.monthly_month_date_based_day_times.contains_key(&5));
    }

    #[test]
    fn monthly_relative_set_day_active_keeps_dormant_entry_and_revives_it() {
        let first_monday = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        let second_friday = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let mut schedule = create_monthly_relative(1, DayPosition::Second, Weekday::Friday);

        // the last remaining combination cannot be deactivated
        assert_eq!(
            schedule.monthly_relative_set_day_active(DayPosition::Second, Weekday::Friday, false),
            Err(ScheduleError::InvalidSchedule(
                "Cannot remove last relative day position.".to_string()
            ))
        );

        schedule
            .monthly_relative_set_day_active(DayPosition::First, Weekday::Monday, true)
            .unwrap();
        assert_eq!(
            schedule.monthly_month_relative_based_combinations,
            vec![second_friday, first_monday]
        );
        // not advanced yet: no entry is created for the newly active combination
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![(second_friday, first_slot(12, 0))])
        );

        // activating the advanced (relative) schedule fills the missing entry
        schedule.set_monthly_has_advanced_schedule(true);
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![
                (second_friday, first_slot(12, 0)),
                (first_monday, first_slot(0, 0)),
            ])
        );

        schedule
            .monthly_relative_set_day_time(
                DayPosition::First,
                Weekday::Monday,
                0,
                Some(time(7, 15)),
            )
            .unwrap();
        schedule
            .monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                0,
                Some(time(8, 30)),
            )
            .unwrap();

        // deactivating keeps the day-times entry (dormant)
        schedule
            .monthly_relative_set_day_active(DayPosition::First, Weekday::Monday, false)
            .unwrap();
        assert_eq!(
            schedule.monthly_month_relative_based_combinations,
            vec![second_friday]
        );
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![
                (second_friday, first_slot(8, 30)),
                (first_monday, first_slot(7, 15)),
            ])
        );
        assert_eq!(
            next(&schedule, dt(2026, 1, 20, 9, 0)),
            Ok(dt(2026, 2, 13, 8, 30))
        );

        // reactivating revives the kept entry and its times apply again
        schedule
            .monthly_relative_set_day_active(DayPosition::First, Weekday::Monday, true)
            .unwrap();
        assert_eq!(
            schedule.monthly_month_relative_based_combinations,
            vec![second_friday, first_monday]
        );
        assert_eq!(
            next(&schedule, dt(2026, 1, 20, 9, 0)),
            Ok(dt(2026, 2, 2, 7, 15))
        );
    }

    #[test]
    fn monthly_relative_set_day_active_rejects_duplicate_combinations() {
        let mut schedule = Schedule::new(sample_now());
        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        schedule
            .monthly_month_relative_based_combinations
            .push(combination);
        assert_eq!(
            schedule.monthly_relative_set_day_active(DayPosition::First, Weekday::Monday, true),
            Err(ScheduleError::InvalidSchedule(
                "Unexpected MonthRelativeCombination count.".to_string()
            ))
        );
    }

    #[test]
    fn monthly_set_month_date_based_fills_relative_day_times_when_advanced() {
        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_relative_based_day_times = Some(vec![]);
        schedule.monthly_has_advanced_schedule = true;
        schedule.set_monthly_month_date_based(false);
        assert!(!schedule.monthly_month_date_based);
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![(combination, first_slot(0, 0))])
        );

        // switching while not advanced does not fill
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_relative_based_day_times = Some(vec![]);
        schedule.set_monthly_month_date_based(false);
        assert_eq!(
            schedule.monthly_month_relative_based_day_times,
            Some(vec![])
        );
    }

    #[test]
    fn daily_set_has_advanced_schedule_is_plain_toggle() {
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.clear();
        schedule.set_daily_has_advanced_schedule(true);
        assert!(schedule.daily_has_advanced_schedule);
        // C# DailyHasAdvancedSchedule has no check_day_times side effect
        assert!(schedule.daily_day_times.is_empty());
    }

    // ---- Schedule editing: start-date / specific-date setters (Task 4) ----

    #[test]
    fn set_start_date_resets_uploaded_until() {
        let mut schedule = Schedule::new(sample_now());
        schedule.uploaded_until = dt(2026, 3, 1, 10, 30);
        schedule.set_start_date(dt(2026, 2, 1, 0, 0));
        assert_eq!(schedule.start_date, dt(2026, 2, 1, 0, 0));
        assert_eq!(schedule.uploaded_until, dotnet_min());
    }

    #[test]
    fn set_specific_date_time_requires_at_least_24_hours_from_now() {
        let mut schedule = Schedule::new(sample_now());
        let now = dt(2026, 1, 2, 10, 0);
        let exact = dt(2026, 1, 3, 10, 0);
        schedule.set_specific_date_time(exact, now).unwrap();
        assert_eq!(schedule.specific_date_date_time, exact);

        let too_soon = NaiveDate::from_ymd_opt(2026, 1, 3)
            .unwrap()
            .and_hms_opt(9, 59, 59)
            .unwrap();
        assert_eq!(
            schedule.set_specific_date_time(too_soon, now),
            Err(ScheduleError::InvalidSchedule(
                "Specific date must be at least 24 hours in the future.".to_string()
            ))
        );
        // unchanged after the rejected value
        assert_eq!(schedule.specific_date_date_time, exact);
    }

    // ---- Schedule copy semantics (Task 4) ----

    #[test]
    fn copy_clone_serializes_identically_including_monthly_relative_advanced() {
        // Transcription of ScheduleCopyTests.Copy_SerializesIdenticallyToOriginal:
        // 2-monthly second-Friday, advanced slot 0 at 08:30,
        // uploadedUntil 2026-03-01 10:30, ignoreUploadsBefore 2026-02-01.
        let mut schedule = create_monthly_relative(2, DayPosition::Second, Weekday::Friday);
        schedule.set_monthly_has_advanced_schedule(true);
        schedule
            .monthly_relative_set_day_time(
                DayPosition::Second,
                Weekday::Friday,
                0,
                Some(time(8, 30)),
            )
            .unwrap();
        schedule.uploaded_until = dt(2026, 3, 1, 10, 30);
        schedule.ignore_uploads_before = Some(dt(2026, 2, 1, 0, 0));

        let copy = schedule.clone();

        assert_eq!(
            serde_json::to_value(&copy).unwrap(),
            serde_json::to_value(&schedule).unwrap()
        );
        assert_eq!(copy, schedule);
    }

    // ---- validate_structure (Phase 5b Task 2, design §4.3) ----

    const MISSING_ENTRY_MESSAGE: &str =
        "Missing day-times entry for an active advanced-schedule day.";

    fn fully_populated_schedule() -> Schedule {
        let mut schedule = Schedule::new(sample_now());
        // Daily: advanced, days 1-2 active, day 3 inactive (dormant entry).
        schedule.daily_day_frequency = 2;
        schedule.daily_days = [true, true, false];
        schedule.daily_has_advanced_schedule = true;
        schedule.daily_day_times = BTreeMap::from([
            (
                0,
                [Some(time(8, 0)), Some(time(9, 0)), Some(time(10, 0))],
            ),
            (1, first_slot(7, 0)),
            (2, first_slot(6, 0)),
        ]);
        // Weekly: advanced, Monday + Wednesday active, Friday dormant entry.
        schedule.weekly_week_frequency = 2;
        schedule.weekly_days = [true, false, true, false, false, false, false];
        schedule.weekly_has_advanced_schedule = true;
        schedule.weekly_day_times = BTreeMap::from([
            (
                Weekday::Monday,
                [Some(time(8, 0)), Some(time(9, 0)), None],
            ),
            (Weekday::Wednesday, first_slot(7, 0)),
            (
                Weekday::Friday,
                [Some(time(6, 0)), Some(time(7, 0)), Some(time(8, 0))],
            ),
        ]);
        // Monthly: relative mode selected, advanced; one active combination
        // plus a dormant combination/entry, plus dormant date-based data.
        schedule.monthly_month_frequency = 3;
        schedule.monthly_month_date_based = false;
        schedule.monthly_month_date_based_dates[4] = true; // day 5
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_date_based_day_times = BTreeMap::from([
            (0, first_slot(9, 0)),
            (4, [Some(time(10, 0)), Some(time(11, 0)), None]),
        ]);
        let second_friday = MonthRelativeCombination {
            day_position: DayPosition::Second,
            day_of_week: Weekday::Friday,
        };
        let first_monday = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        schedule.monthly_month_relative_based_combinations = vec![second_friday];
        schedule.monthly_month_relative_based_day_times = Some(vec![
            (second_friday, first_slot(8, 30)),
            (first_monday, first_slot(7, 15)), // dormant
        ]);
        schedule
    }

    #[test]
    fn validate_structure_accepts_default_fully_populated_and_past_specific() {
        // Server-created default passes.
        assert_eq!(Schedule::new(sample_now()).validate_structure(), Ok(()));
        // Fully populated, internally consistent schedule (dormant entries
        // in every section) passes.
        assert_eq!(fully_populated_schedule().validate_structure(), Ok(()));

        // Past SpecificDate is legitimate server-side (no future check).
        let mut past = fully_populated_schedule();
        past.schedule_frequency = ScheduleFrequency::SpecificDate;
        past.specific_date_date_time = dt(2020, 1, 1, 0, 0);
        assert_eq!(past.validate_structure(), Ok(()));

        // Non-active frequencies are not checked (inline-edit compatibility):
        // weekly/monthly frequencies of 0 pass while Daily is the active
        // frequency (weekly still has Monday active, monthly date-based
        // still has day 1 active, so the zero-active rules do not fire).
        let mut inactive_zero = Schedule::new(sample_now());
        inactive_zero.weekly_week_frequency = 0;
        inactive_zero.monthly_month_frequency = 0;
        assert_eq!(inactive_zero.validate_structure(), Ok(()));

        // Monthly zero-active rules are mode-conditional: date mode
        // selected ignores empty relative combinations, and relative mode
        // selected ignores all-zero date-based dates.
        let mut date_mode_empty_relative = Schedule::new(sample_now());
        date_mode_empty_relative.monthly_month_date_based = true;
        date_mode_empty_relative.monthly_month_relative_based_combinations.clear();
        assert_eq!(date_mode_empty_relative.validate_structure(), Ok(()));
        let mut relative_mode_zero_dates = Schedule::new(sample_now());
        relative_mode_zero_dates.monthly_month_date_based = false;
        relative_mode_zero_dates.monthly_month_date_based_dates = [false; 31];
        assert_eq!(relative_mode_zero_dates.validate_structure(), Ok(()));

        // Advanced OFF: a missing entry for an active day is fine.
        let mut advanced_off_missing = Schedule::new(sample_now());
        advanced_off_missing.weekly_day_times.clear();
        assert_eq!(advanced_off_missing.validate_structure(), Ok(()));
    }

    #[test]
    fn validate_structure_rejects_nonpositive_active_frequency() {
        let mut daily = Schedule::new(sample_now());
        daily.daily_day_frequency = 0;
        assert_eq!(
            daily.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Only numbers > 0 allowed.".to_string()
            ))
        );

        let mut weekly = Schedule::new(sample_now());
        weekly.schedule_frequency = ScheduleFrequency::Weekly;
        weekly.weekly_week_frequency = -1;
        assert_eq!(
            weekly.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Only numbers > 0 allowed.".to_string()
            ))
        );

        let mut monthly = Schedule::new(sample_now());
        monthly.schedule_frequency = ScheduleFrequency::Monthly;
        monthly.monthly_month_frequency = 0;
        assert_eq!(
            monthly.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Only numbers > 0 allowed.".to_string()
            ))
        );
    }

    #[test]
    fn validate_structure_rejects_slot_violations_with_setter_messages() {
        // Daily slot 1 must be smaller than slot 2.
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.insert(
            0,
            [Some(time(10, 0)), Some(time(9, 0)), None],
        );
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 1 must be smaller than Day 1 Time 2.".to_string()
            ))
        );

        // Daily slot 1 unset.
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.insert(0, [None, None, None]);
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 1 must not be unset.".to_string()
            ))
        );

        // Slot 3 set while slot 2 is unset (reported at slot 2, as in TS
        // `firstSlotViolation` and the sequential `validate_slot` reuse).
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.insert(
            0,
            [Some(time(8, 0)), None, Some(time(10, 0))],
        );
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 2 can't be unset if Day 1 Time 3 has a value.".to_string()
            ))
        );

        // Slot 2 not smaller than slot 3.
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.insert(
            0,
            [Some(time(8, 0)), Some(time(10, 0)), Some(time(9, 0))],
        );
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Day 1 Time 2 must be greater than Day 1 Time 1 and smaller than Day 1 Time 3."
                    .to_string()
            ))
        );

        // Dormant weekly entry is validated too.
        let mut schedule = Schedule::new(sample_now());
        schedule.weekly_day_times.insert(
            Weekday::Tuesday,
            [Some(time(10, 0)), Some(time(9, 0)), None],
        );
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Tuesday Time 1 must be smaller than Tuesday Time 2.".to_string()
            ))
        );

        // Monthly date-based and relative entries share the monthly messages.
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based_day_times.insert(
            30,
            [Some(time(10, 0)), Some(time(9, 0)), None],
        );
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 1 must be smaller than monthly Time 2.".to_string()
            ))
        );
        let mut schedule = Schedule::new(sample_now());
        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        schedule.monthly_month_relative_based_day_times =
            Some(vec![(combination, [Some(time(10, 0)), Some(time(9, 0)), None])]);
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Monthly Time 1 must be smaller than monthly Time 2.".to_string()
            ))
        );
    }

    #[test]
    fn validate_structure_rejects_daily_pair_and_zero_active_rules() {
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_days = [true, false, true];
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Day 3 can't be activated if day 2 isn't active.".to_string()
            ))
        );

        let mut schedule = Schedule::new(sample_now());
        schedule.weekly_days = [false; 7];
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "No day of the week is active in this schedule.".to_string()
            ))
        );

        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = true;
        schedule.monthly_month_date_based_dates = [false; 31];
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "No day of the month is active in this schedule.".to_string()
            ))
        );

        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = false;
        schedule.monthly_month_relative_based_combinations.clear();
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "No month relative day combinations in this schedule.".to_string()
            ))
        );
    }

    #[test]
    fn validate_structure_rejects_out_of_range_keys_and_duplicates() {
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.insert(3, first_slot(8, 0));
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "dayIndex must be between 0 and 2.".to_string()
            ))
        );

        let mut schedule = Schedule::new(sample_now());
        schedule.daily_day_times.insert(-1, first_slot(8, 0));
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "dayIndex must be between 0 and 2.".to_string()
            ))
        );

        let mut schedule = Schedule::new(sample_now());
        schedule
            .monthly_month_date_based_day_times
            .insert(31, first_slot(8, 0));
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "dayIndex must be between 0 and 30.".to_string()
            ))
        );

        // Duplicate active relative combinations.
        let mut schedule = Schedule::new(sample_now());
        let combination = MonthRelativeCombination {
            day_position: DayPosition::First,
            day_of_week: Weekday::Monday,
        };
        schedule
            .monthly_month_relative_based_combinations
            .push(combination);
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Unexpected MonthRelativeCombination count.".to_string()
            ))
        );

        // Duplicate relative day-times keys.
        let mut schedule = Schedule::new(sample_now());
        schedule
            .monthly_month_relative_based_day_times
            .as_mut()
            .unwrap()
            .push((combination, first_slot(9, 0)));
        assert_eq!(
            schedule.validate_structure(),
            Err(ScheduleError::InvalidSchedule(
                "Unexpected MonthRelativeCombination count.".to_string()
            ))
        );
    }

    #[test]
    fn validate_structure_rejects_missing_advanced_entries_mode_conditionally() {
        let expected = || {
            Err(ScheduleError::InvalidSchedule(
                MISSING_ENTRY_MESSAGE.to_string(),
            ))
        };

        // Daily: advanced on, day 1 active, entry removed.
        let mut schedule = Schedule::new(sample_now());
        schedule.daily_has_advanced_schedule = true;
        schedule.daily_day_times.remove(&0);
        assert_eq!(schedule.validate_structure(), expected());

        // Weekly: advanced on, Monday active, entry removed.
        let mut schedule = Schedule::new(sample_now());
        schedule.weekly_has_advanced_schedule = true;
        schedule.weekly_day_times.remove(&Weekday::Monday);
        assert_eq!(schedule.validate_structure(), expected());

        // Monthly date mode selected: active date entry removed.
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = true;
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_date_based_day_times.remove(&0);
        assert_eq!(schedule.validate_structure(), expected());

        // Monthly relative mode selected: active combination entry missing.
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = false;
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_relative_based_day_times = Some(vec![]);
        assert_eq!(schedule.validate_structure(), expected());
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = false;
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_relative_based_day_times = None;
        assert_eq!(schedule.validate_structure(), expected());

        // Cross-mode missing entries are NOT flagged (TS parity):
        // date mode selected, relative entry missing.
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = true;
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_relative_based_day_times = Some(vec![]);
        assert_eq!(schedule.validate_structure(), Ok(()));
        // relative mode selected, date entry missing.
        let mut schedule = Schedule::new(sample_now());
        schedule.monthly_month_date_based = false;
        schedule.monthly_has_advanced_schedule = true;
        schedule.monthly_month_date_based_day_times.remove(&0);
        assert_eq!(schedule.validate_structure(), Ok(()));
    }
}
