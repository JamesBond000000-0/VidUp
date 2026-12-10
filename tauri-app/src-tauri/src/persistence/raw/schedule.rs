//! Schedule raw shape.
//!
//! The domain [`Schedule`](crate::domain::Schedule) serde (Task 2)
//! is the single source of truth for the schedule JSON shape —
//! including the monthly-relative `[{"Key":..,"Value":..}]` list
//! form — so the raw layer aliases it instead of duplicating its
//! 23 fields. Conversions between domain and raw are therefore the
//! identity (a clone) inside `convert.rs`.

/// Raw schedule = the domain schedule's own serde shape.
pub type ScheduleRaw = crate::domain::Schedule;
