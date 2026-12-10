//! Byte/text representation helpers for persisted timestamps.
//!
//! The C# app writes `DateTime` values with a UTC offset
//! (`2020-08-12T00:18:03.420888+02:00`, from its local timezone). The
//! Rust domain stores wall-clock `NaiveDateTime`s, so DTO fields use
//! these helpers: parsing drops any offset suffix and keeps the
//! wall-clock fields, serialization emits the offset-less form
//! (documented deviation from the C# text, same local wall clock).

use chrono::{NaiveDateTime, Timelike};
use serde::{Deserialize, Deserializer, Serializer, de};

/// .NET `DateTime.MinValue` as a naive value (`0001-01-01T00:00:00`).
pub fn default_min() -> NaiveDateTime {
    crate::domain::schedule::dotnet_min_naive()
}

/// Parse a persisted timestamp, dropping any UTC-offset suffix
/// (`+02:00`, `-0500`, `Z`) and keeping the wall-clock fields.
/// Accepts `T` or space separators and optional fractional seconds.
pub fn parse_wall_clock(text: &str) -> Option<NaiveDateTime> {
    let trimmed = text.trim();
    // Find the offset sign after the time separator (index > 10
    // skips the date's own '-' separators at positions 4 and 7).
    let mut end = trimmed.len();
    if let Some(rest) = trimmed.get(10..) {
        for (offset, ch) in rest.char_indices() {
            if ch == '+' || ch == '-' || ch == 'Z' || ch == 'z' {
                end = 10 + offset;
                break;
            }
        }
    }
    let core = &trimmed[..end];
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(parsed) = NaiveDateTime::parse_from_str(core, format) {
            return Some(parsed);
        }
    }
    None
}

/// Format a wall-clock timestamp the way Newtonsoft writes .NET
/// `DateTime`s: `yyyy-MM-ddTHH:mm:ss` plus fractional seconds with
/// trailing zeros trimmed (omitted entirely when zero).
pub fn format_wall_clock(value: &NaiveDateTime) -> String {
    let mut text = value.format("%Y-%m-%dT%H:%M:%S").to_string();
    let nanos = value.nanosecond();
    if nanos > 0 {
        let fraction = format!("{nanos:09}");
        text.push('.');
        text.push_str(fraction.trim_end_matches('0'));
    }
    text
}

/// Serde `serialize_with` for a required wall-clock timestamp.
pub fn serialize_wall_clock<S>(value: &NaiveDateTime, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&format_wall_clock(value))
}

/// Serde `deserialize_with` for a required wall-clock timestamp:
/// `null`/missing handled by callers' `default`; an explicit `null`
/// maps to .NET `DateTime.MinValue` (Newtonsoft's null-to-default).
pub fn deserialize_wall_clock<'de, D>(deserializer: D) -> Result<NaiveDateTime, D::Error>
where
    D: Deserializer<'de>,
{
    let text = Option::<String>::deserialize(deserializer)?;
    match text {
        None => Ok(default_min()),
        Some(text) => parse_wall_clock(&text).ok_or_else(|| {
            de::Error::custom(format!(
                "invalid timestamp {text:?}: expected ISO 8601 date-time"
            ))
        }),
    }
}

/// Serde `serialize_with` for an optional wall-clock timestamp.
pub fn serialize_opt_wall_clock<S>(
    value: &Option<NaiveDateTime>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(value) => serializer.serialize_str(&format_wall_clock(value)),
        None => serializer.serialize_none(),
    }
}

/// Serde `deserialize_with` for an optional wall-clock timestamp.
pub fn deserialize_opt_wall_clock<'de, D>(
    deserializer: D,
) -> Result<Option<NaiveDateTime>, D::Error>
where
    D: Deserializer<'de>,
{
    let text = Option::<String>::deserialize(deserializer)?;
    match text {
        None => Ok(None),
        Some(text) => parse_wall_clock(&text)
            .map(Some)
            .ok_or_else(|| de::Error::custom(format!("invalid timestamp {text:?}"))),
    }
}

/// Serde `deserialize_with` for collection fields: an explicit
/// JSON `null` (or a missing key, via `#[serde(default)]`) becomes
/// an empty `Vec` — the C# `[OnDeserialized]` null-to-empty
/// normalization (BUG-23) applied at the DTO layer.
pub fn deserialize_null_as_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn stamp(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
        nano: u32,
    ) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_nano_opt(hour, minute, second, nano)
            .unwrap()
    }

    #[test]
    fn parse_drops_offset_and_keeps_wall_clock() {
        // Fixture value (templatelist.json created).
        let parsed = parse_wall_clock("2020-08-12T00:18:03.420888+02:00").unwrap();
        assert_eq!(parsed, stamp(2020, 8, 12, 0, 18, 3, 420_888_000));
        assert_eq!(format_wall_clock(&parsed), "2020-08-12T00:18:03.420888");

        // 7-digit (.NET tick) fraction.
        let parsed = parse_wall_clock("2020-08-12T00:47:45.7617164+02:00").unwrap();
        assert_eq!(parsed, stamp(2020, 8, 12, 0, 47, 45, 761_716_400));
        assert_eq!(format_wall_clock(&parsed), "2020-08-12T00:47:45.7617164");
    }

    #[test]
    fn parse_accepts_z_and_offsetless_and_rejects_garbage() {
        let expected = stamp(2020, 8, 12, 0, 18, 3, 0);
        assert_eq!(parse_wall_clock("2020-08-12T00:18:03Z"), Some(expected));
        assert_eq!(parse_wall_clock("2020-08-12T00:18:03"), Some(expected));
        assert_eq!(
            parse_wall_clock("2020-08-12T00:18:03-05:00"),
            Some(expected)
        );
        assert_eq!(parse_wall_clock("not-a-date"), None);
        assert_eq!(parse_wall_clock(""), None);
        assert_eq!(parse_wall_clock("2020-13-12T00:18:03"), None);
    }

    #[test]
    fn format_matches_dotnet_tick_trimming() {
        assert_eq!(
            format_wall_clock(&stamp(1, 1, 1, 0, 0, 0, 0)),
            "0001-01-01T00:00:00"
        );
        assert_eq!(
            format_wall_clock(&stamp(2020, 8, 12, 8, 49, 11, 589_907_600)),
            "2020-08-12T08:49:11.5899076"
        );
        assert_eq!(
            format_wall_clock(&stamp(2020, 8, 12, 8, 49, 11, 500_000_000)),
            "2020-08-12T08:49:11.5"
        );
    }

    #[test]
    fn serde_helpers_round_trip_and_null_maps_to_min_or_none() {
        #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        struct Probe {
            #[serde(
                serialize_with = "serialize_wall_clock",
                deserialize_with = "deserialize_wall_clock",
                default = "crate::persistence::bytes::default_min"
            )]
            at: NaiveDateTime,
            #[serde(
                serialize_with = "serialize_opt_wall_clock",
                deserialize_with = "deserialize_opt_wall_clock",
                default
            )]
            maybe: Option<NaiveDateTime>,
        }
        fn default_min() -> NaiveDateTime {
            stamp(1, 1, 1, 0, 0, 0, 0)
        }

        let probe: Probe =
            serde_json::from_str(r#"{"at":"2020-08-12T00:18:03.420888+02:00","maybe":null}"#)
                .unwrap();
        assert_eq!(probe.at, stamp(2020, 8, 12, 0, 18, 3, 420_888_000));
        assert_eq!(probe.maybe, None);
        assert_eq!(
            serde_json::to_value(&probe).unwrap(),
            serde_json::json!({"at": "2020-08-12T00:18:03.420888", "maybe": null})
        );

        // Missing keys: required field falls back to the default fn,
        // optional field to None; explicit null required field -> min.
        let probe: Probe = serde_json::from_str("{}").unwrap();
        assert_eq!(probe.at, default_min());
        let probe: Probe = serde_json::from_str(r#"{"at":null}"#).unwrap();
        assert_eq!(probe.at, default_min());
    }
}
