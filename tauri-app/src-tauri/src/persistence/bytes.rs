//! Byte/text representation helpers for persisted timestamps.
//!
//! The timestamp parse/format/serde helpers live in the domain
//! layer (`domain::wall_time`, so `Schedule`'s own serde can use
//! them without inverting the dependency) and are re-exported here
//! for the DTO layer. This module additionally hosts the
//! collection null-normalization helper.

pub use crate::domain::wall_time::{
    default_min, deserialize_opt_wall_clock, deserialize_wall_clock, format_wall_clock,
    parse_wall_clock, serialize_opt_wall_clock, serialize_wall_clock,
};

use serde::{Deserialize, Deserializer};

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

    #[test]
    fn null_as_empty_maps_null_and_missing_to_empty_vec() {
        // The wall-clock helpers are re-exports of the domain
        // implementations (their own tests live in
        // `domain::wall_time`); pin the re-export surface here.
        assert_eq!(
            format_wall_clock(&parse_wall_clock("2020-08-12T00:18:03.420888+02:00").unwrap()),
            "2020-08-12T00:18:03.420888"
        );

        #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        struct Probe {
            #[serde(default, deserialize_with = "deserialize_null_as_empty")]
            items: Vec<String>,
        }

        assert_eq!(
            serde_json::from_str::<Probe>(r#"{"items":null}"#)
                .unwrap()
                .items,
            Vec::<String>::new()
        );
        assert_eq!(
            serde_json::from_str::<Probe>("{}").unwrap().items,
            Vec::<String>::new()
        );
        assert_eq!(
            serde_json::from_str::<Probe>(r#"{"items":["a"]}"#)
                .unwrap()
                .items,
            vec!["a".to_string()]
        );
    }
}
