//! Domain enumerations mirroring the .NET enums, with dual name/integer
//! serde: serialization emits the member name, deserialization accepts
//! either the name string or the integer value.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Untagged helper accepting either a name string or an integer value.
#[derive(Deserialize)]
#[serde(untagged)]
enum StringOrInt {
    Text(String),
    Int(i64),
}

/// Generate `name`/`from_name`/`to_u32`/`from_u32`, `Display`, and dual
/// (name-or-integer) serde for a fieldless enum whose members are listed
/// with their .NET integer values.
macro_rules! dual_serde_enum {
    ($ty:ident, $( $variant:ident = $number:literal ),+ $(,)?) => {
        impl $ty {
            /// The .NET member name, as emitted by serialization.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant)),+
                }
            }

            /// Look up a member by its .NET name.
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($variant) => Some(Self::$variant)),+,
                    _ => None,
                }
            }

            /// The .NET integer value of the member.
            pub const fn to_u32(self) -> u32 {
                self as u32
            }

            /// Look up a member by its .NET integer value.
            pub fn from_u32(value: u32) -> Option<Self> {
                match value {
                    $($number => Some(Self::$variant)),+,
                    _ => None,
                }
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.name())
            }
        }

        impl Serialize for $ty {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(&self.name())
            }
        }

        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let value = StringOrInt::deserialize(deserializer)?;
                let parsed = match value {
                    StringOrInt::Text(name) => Self::from_name(&name),
                    StringOrInt::Int(number) => {
                        u32::try_from(number).ok().and_then(Self::from_u32)
                    }
                };
                parsed.ok_or_else(|| {
                    de::Error::custom(format!(
                        "invalid {} value: expected a member name or integer",
                        stringify!($ty)
                    ))
                })
            }
        }
    };
}

/// .NET `ScheduleFrequency`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum ScheduleFrequency {
    SpecificDate = 0,
    Daily = 1,
    Weekly = 2,
    Monthly = 3,
}
dual_serde_enum!(
    ScheduleFrequency,
    SpecificDate = 0,
    Daily = 1,
    Weekly = 2,
    Monthly = 3
);

/// .NET `DayPosition`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum DayPosition {
    First = 0,
    Second = 1,
    Third = 2,
    Fourth = 3,
    Fifth = 4,
    Last = 5,
    LastMinus1 = 6,
    LastMinus2 = 7,
    LastMinus3 = 8,
    LastMinus4 = 9,
}
dual_serde_enum!(
    DayPosition,
    First = 0,
    Second = 1,
    Third = 2,
    Fourth = 3,
    Fifth = 4,
    Last = 5,
    LastMinus1 = 6,
    LastMinus2 = 7,
    LastMinus3 = 8,
    LastMinus4 = 9
);

/// .NET `Visibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum Visibility {
    Public = 0,
    Unlisted = 1,
    Private = 2,
}
dual_serde_enum!(Visibility, Public = 0, Unlisted = 1, Private = 2);

/// .NET `UplStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum UplStatus {
    ReadyForUpload = 0,
    Paused = 1,
    Uploading = 2,
    Stopped = 3,
    Finished = 4,
    Failed = 5,
}
dual_serde_enum!(
    UplStatus,
    ReadyForUpload = 0,
    Paused = 1,
    Uploading = 2,
    Stopped = 3,
    Finished = 4,
    Failed = 5
);

/// .NET `TemplateMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum TemplateMode {
    FolderBased = 0,
    FileNameBased = 1,
}
dual_serde_enum!(TemplateMode, FolderBased = 0, FileNameBased = 1);

/// .NET `TraceLevel` (VidUp.Utils).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum TraceLevel {
    Normal = 0,
    Detailed = 1,
}
dual_serde_enum!(TraceLevel, Normal = 0, Detailed = 1);

/// Weekday in .NET `DayOfWeek` numbering (Sunday=0 .. Saturday=6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u32)]
pub enum Weekday {
    Sunday = 0,
    Monday = 1,
    Tuesday = 2,
    Wednesday = 3,
    Thursday = 4,
    Friday = 5,
    Saturday = 6,
}
dual_serde_enum!(
    Weekday,
    Sunday = 0,
    Monday = 1,
    Tuesday = 2,
    Wednesday = 3,
    Thursday = 4,
    Friday = 5,
    Saturday = 6
);

/// .NET `DayOfWeek` number for `weekday` (Sunday=0 .. Saturday=6).
pub fn dotnet_day_of_week_number(weekday: Weekday) -> u32 {
    weekday.to_u32()
}

/// Weekday for a .NET `DayOfWeek` number (Sunday=0 .. Saturday=6);
/// `None` for values outside `0..=6`.
pub fn weekday_from_dotnet_number(number: u32) -> Option<Weekday> {
    Weekday::from_u32(number)
}

/// Monday-first index used by schedule day arrays (Monday=0 .. Sunday=6).
pub fn monday_first_index(weekday: Weekday) -> usize {
    // Sunday (dotnet 0) -> 6; Monday (1) -> 0; Tuesday (2) -> 1; ...
    ((dotnet_day_of_week_number(weekday) + 6) % 7) as usize
}

/// .NET `[Flags]` `StatusInformationType`.
///
/// Serializes as the member name, or (for combinations) the `", "`-joined
/// member names — the Newtonsoft `StringEnumConverter` flags format.
/// The empty value serializes as `"0"` (no named zero member), matching
/// .NET flags `ToString()`. Deserialization accepts a single name,
/// comma-joined names, a numeric string, or a JSON number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub struct StatusInformationType(u32);

impl StatusInformationType {
    #[allow(non_upper_case_globals)]
    pub const QuotaError: Self = Self(1);
    #[allow(non_upper_case_globals)]
    pub const AuthenticationError: Self = Self(2);
    #[allow(non_upper_case_globals)]
    pub const AuthenticationApiResponseError: Self = Self(4);
    #[allow(non_upper_case_globals)]
    pub const Other: Self = Self(8);

    const ALL_BITS: u32 = 0b1111;

    /// The empty flags value (no bits set).
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All named bits set.
    pub const fn all() -> Self {
        Self(Self::ALL_BITS)
    }

    /// Build from raw bits; `None` if any unnamed bit is set.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if bits & !Self::ALL_BITS == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// The raw bit values.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Whether every bit in `other` is set in `self`.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether no bits are set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Look up a single flag by its .NET member name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "QuotaError" => Some(Self::QuotaError),
            "AuthenticationError" => Some(Self::AuthenticationError),
            "AuthenticationApiResponseError" => Some(Self::AuthenticationApiResponseError),
            "Other" => Some(Self::Other),
            _ => None,
        }
    }

    fn parse_str(value: &str) -> Option<Self> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Ok(number) = trimmed.parse::<u32>() {
            return Self::from_bits(number);
        }
        let mut result = Self::empty();
        for part in trimmed.split(',') {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            result |= Self::from_name(part)?;
        }
        Some(result)
    }
}

impl std::ops::BitOr for StatusInformationType {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for StatusInformationType {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl std::fmt::Display for StatusInformationType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_empty() {
            return f.write_str("0");
        }
        let named = [
            (Self::QuotaError, "QuotaError"),
            (Self::AuthenticationError, "AuthenticationError"),
            (
                Self::AuthenticationApiResponseError,
                "AuthenticationApiResponseError",
            ),
            (Self::Other, "Other"),
        ];
        let mut first = true;
        for (flag, name) in named {
            if self.contains(flag) {
                if !first {
                    f.write_str(", ")?;
                }
                first = false;
                f.write_str(name)?;
            }
        }
        Ok(())
    }
}

impl Serialize for StatusInformationType {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for StatusInformationType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = StringOrInt::deserialize(deserializer)?;
        let parsed = match value {
            StringOrInt::Text(text) => Self::parse_str(&text),
            StringOrInt::Int(number) => u32::try_from(number).ok().and_then(Self::from_bits),
        };
        parsed.ok_or_else(|| {
            de::Error::custom(
                "invalid StatusInformationType value: expected a flag name, \
                 comma-joined flag names, or an integer of known flag bits",
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn from_name<T: for<'de> serde::Deserialize<'de>>(name: &str) -> T {
        serde_json::from_value(json!(name)).unwrap()
    }

    fn from_number<T: for<'de> serde::Deserialize<'de>>(number: i64) -> T {
        serde_json::from_value(json!(number)).unwrap()
    }

    fn to_name<T: serde::Serialize>(value: &T) -> String {
        serde_json::to_value(value)
            .unwrap()
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn schedule_frequency_dual_reads_name_and_number_and_writes_name() {
        let cases = [
            (ScheduleFrequency::SpecificDate, "SpecificDate", 0),
            (ScheduleFrequency::Daily, "Daily", 1),
            (ScheduleFrequency::Weekly, "Weekly", 2),
            (ScheduleFrequency::Monthly, "Monthly", 3),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<ScheduleFrequency>(name), value);
            assert_eq!(from_number::<ScheduleFrequency>(number), value);
            assert_eq!(to_name(&value), name);
            assert_eq!(value.name(), name);
            assert_eq!(value.to_u32(), number as u32);
            assert_eq!(ScheduleFrequency::from_name(name), Some(value));
            assert_eq!(ScheduleFrequency::from_u32(number as u32), Some(value));
        }
        assert_eq!(
            from_name::<ScheduleFrequency>("Monthly"),
            ScheduleFrequency::Monthly
        );
        assert_eq!(
            from_number::<ScheduleFrequency>(3),
            ScheduleFrequency::Monthly
        );
    }

    #[test]
    fn day_position_dual_reads_name_and_number_and_writes_name() {
        let cases = [
            (DayPosition::First, "First", 0),
            (DayPosition::Second, "Second", 1),
            (DayPosition::Third, "Third", 2),
            (DayPosition::Fourth, "Fourth", 3),
            (DayPosition::Fifth, "Fifth", 4),
            (DayPosition::Last, "Last", 5),
            (DayPosition::LastMinus1, "LastMinus1", 6),
            (DayPosition::LastMinus2, "LastMinus2", 7),
            (DayPosition::LastMinus3, "LastMinus3", 8),
            (DayPosition::LastMinus4, "LastMinus4", 9),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<DayPosition>(name), value);
            assert_eq!(from_number::<DayPosition>(number), value);
            assert_eq!(to_name(&value), name);
            assert_eq!(value.to_u32(), number as u32);
        }
        assert_eq!(
            from_name::<DayPosition>("LastMinus2"),
            DayPosition::LastMinus2
        );
        assert_eq!(from_number::<DayPosition>(7), DayPosition::LastMinus2);
    }

    #[test]
    fn visibility_dual_reads_name_and_number_and_writes_name() {
        let cases = [
            (Visibility::Public, "Public", 0),
            (Visibility::Unlisted, "Unlisted", 1),
            (Visibility::Private, "Private", 2),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<Visibility>(name), value);
            assert_eq!(from_number::<Visibility>(number), value);
            assert_eq!(to_name(&value), name);
        }
    }

    #[test]
    fn upl_status_dual_reads_name_and_number_and_writes_name() {
        let cases = [
            (UplStatus::ReadyForUpload, "ReadyForUpload", 0),
            (UplStatus::Paused, "Paused", 1),
            (UplStatus::Uploading, "Uploading", 2),
            (UplStatus::Stopped, "Stopped", 3),
            (UplStatus::Finished, "Finished", 4),
            (UplStatus::Failed, "Failed", 5),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<UplStatus>(name), value);
            assert_eq!(from_number::<UplStatus>(number), value);
            assert_eq!(to_name(&value), name);
        }
    }

    #[test]
    fn template_mode_dual_reads_name_and_number_and_writes_name() {
        let cases = [
            (TemplateMode::FolderBased, "FolderBased", 0),
            (TemplateMode::FileNameBased, "FileNameBased", 1),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<TemplateMode>(name), value);
            assert_eq!(from_number::<TemplateMode>(number), value);
            assert_eq!(to_name(&value), name);
        }
    }

    #[test]
    fn trace_level_dual_reads_name_and_number_and_writes_name() {
        let cases = [
            (TraceLevel::Normal, "Normal", 0),
            (TraceLevel::Detailed, "Detailed", 1),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<TraceLevel>(name), value);
            assert_eq!(from_number::<TraceLevel>(number), value);
            assert_eq!(to_name(&value), name);
        }
    }

    #[test]
    fn weekday_dual_reads_name_and_number_and_writes_name() {
        // .NET DayOfWeek numbering: Sunday=0 .. Saturday=6.
        let cases = [
            (Weekday::Sunday, "Sunday", 0),
            (Weekday::Monday, "Monday", 1),
            (Weekday::Tuesday, "Tuesday", 2),
            (Weekday::Wednesday, "Wednesday", 3),
            (Weekday::Thursday, "Thursday", 4),
            (Weekday::Friday, "Friday", 5),
            (Weekday::Saturday, "Saturday", 6),
        ];
        for (value, name, number) in cases {
            assert_eq!(from_name::<Weekday>(name), value);
            assert_eq!(from_number::<Weekday>(number), value);
            assert_eq!(to_name(&value), name);
            assert_eq!(value.to_u32(), number as u32);
        }
        assert_eq!(from_name::<Weekday>("Friday"), Weekday::Friday);
        assert_eq!(from_number::<Weekday>(5), Weekday::Friday);
    }

    #[test]
    fn weekday_dotnet_and_monday_first_helpers() {
        let dotnet = [
            (Weekday::Sunday, 0),
            (Weekday::Monday, 1),
            (Weekday::Tuesday, 2),
            (Weekday::Wednesday, 3),
            (Weekday::Thursday, 4),
            (Weekday::Friday, 5),
            (Weekday::Saturday, 6),
        ];
        for (weekday, number) in dotnet {
            assert_eq!(dotnet_day_of_week_number(weekday), number);
            assert_eq!(weekday_from_dotnet_number(number), Some(weekday));
        }
        assert_eq!(weekday_from_dotnet_number(7), None);
        assert_eq!(weekday_from_dotnet_number(u32::MAX), None);

        let monday_first = [
            (Weekday::Monday, 0),
            (Weekday::Tuesday, 1),
            (Weekday::Wednesday, 2),
            (Weekday::Thursday, 3),
            (Weekday::Friday, 4),
            (Weekday::Saturday, 5),
            (Weekday::Sunday, 6),
        ];
        for (weekday, index) in monday_first {
            assert_eq!(monday_first_index(weekday), index);
        }
    }

    #[test]
    fn invalid_enum_names_and_numbers_are_errors_not_panics() {
        assert!(serde_json::from_value::<ScheduleFrequency>(json!("Nope")).is_err());
        assert!(serde_json::from_value::<ScheduleFrequency>(json!(99)).is_err());
        assert!(serde_json::from_value::<ScheduleFrequency>(json!(-1)).is_err());
        assert!(serde_json::from_value::<ScheduleFrequency>(json!(1.5)).is_err());
        assert!(serde_json::from_value::<ScheduleFrequency>(json!(null)).is_err());
        assert!(serde_json::from_value::<DayPosition>(json!("LastMinus5")).is_err());
        assert!(serde_json::from_value::<DayPosition>(json!(10)).is_err());
        assert!(serde_json::from_value::<Visibility>(json!("Hidden")).is_err());
        assert!(serde_json::from_value::<UplStatus>(json!(6)).is_err());
        assert!(serde_json::from_value::<TemplateMode>(json!(2)).is_err());
        assert!(serde_json::from_value::<TraceLevel>(json!("Verbose")).is_err());
        assert!(serde_json::from_value::<Weekday>(json!(7)).is_err());
        assert!(serde_json::from_value::<Weekday>(json!("Fri")).is_err());
        assert_eq!(ScheduleFrequency::from_name("Nope"), None);
        assert_eq!(ScheduleFrequency::from_u32(99), None);
        assert_eq!(Weekday::from_u32(7), None);
    }

    #[test]
    fn status_information_type_single_name_and_number() {
        assert_eq!(
            from_name::<StatusInformationType>("QuotaError"),
            StatusInformationType::QuotaError
        );
        assert_eq!(
            from_number::<StatusInformationType>(1),
            StatusInformationType::QuotaError
        );
        assert_eq!(to_name(&StatusInformationType::QuotaError), "QuotaError");
        assert_eq!(
            from_name::<StatusInformationType>("AuthenticationError"),
            StatusInformationType::AuthenticationError
        );
        assert_eq!(
            from_number::<StatusInformationType>(2),
            StatusInformationType::AuthenticationError
        );
        assert_eq!(
            from_name::<StatusInformationType>("AuthenticationApiResponseError"),
            StatusInformationType::AuthenticationApiResponseError
        );
        assert_eq!(
            from_number::<StatusInformationType>(4),
            StatusInformationType::AuthenticationApiResponseError
        );
        assert_eq!(
            from_name::<StatusInformationType>("Other"),
            StatusInformationType::Other
        );
        assert_eq!(
            from_number::<StatusInformationType>(8),
            StatusInformationType::Other
        );
        assert_eq!(StatusInformationType::QuotaError.bits(), 1);
        assert_eq!(StatusInformationType::AuthenticationError.bits(), 2);
        assert_eq!(
            StatusInformationType::AuthenticationApiResponseError.bits(),
            4
        );
        assert_eq!(StatusInformationType::Other.bits(), 8);
    }

    #[test]
    fn status_information_type_combination_joined_names_and_number() {
        let combination = StatusInformationType::QuotaError | StatusInformationType::Other;
        assert_eq!(combination.bits(), 9);
        assert_eq!(
            from_name::<StatusInformationType>("QuotaError, Other"),
            combination
        );
        assert_eq!(from_number::<StatusInformationType>(9), combination);
        assert_eq!(to_name(&combination), "QuotaError, Other");

        let all = StatusInformationType::from_bits(15).unwrap();
        assert_eq!(
            to_name(&all),
            "QuotaError, AuthenticationError, AuthenticationApiResponseError, Other"
        );
        assert_eq!(
            from_name::<StatusInformationType>(
                "QuotaError, AuthenticationError, AuthenticationApiResponseError, Other"
            ),
            all
        );
        assert!(combination.contains(StatusInformationType::QuotaError));
        assert!(combination.contains(StatusInformationType::Other));
        assert!(!combination.contains(StatusInformationType::AuthenticationError));
        assert!(!combination.is_empty());
    }

    #[test]
    fn status_information_type_empty_and_invalid() {
        let empty = StatusInformationType::from_bits(0).unwrap();
        assert!(empty.is_empty());
        assert_eq!(from_number::<StatusInformationType>(0), empty);
        // Serializing the empty flags value round-trips through "0"
        // (Newtonsoft/.NET flags format for a value with no named member).
        assert_eq!(to_name(&empty), "0");
        assert_eq!(from_name::<StatusInformationType>("0"), empty);

        assert!(serde_json::from_value::<StatusInformationType>(json!("Bogus")).is_err());
        assert!(
            serde_json::from_value::<StatusInformationType>(json!("QuotaError, Bogus")).is_err()
        );
        assert!(serde_json::from_value::<StatusInformationType>(json!("")).is_err());
        assert!(serde_json::from_value::<StatusInformationType>(json!(16)).is_err());
        assert!(serde_json::from_value::<StatusInformationType>(json!(-1)).is_err());
        assert!(serde_json::from_value::<StatusInformationType>(json!(1.5)).is_err());
        assert_eq!(StatusInformationType::from_bits(16), None);
        assert_eq!(StatusInformationType::from_bits(0), Some(empty));
    }
}
