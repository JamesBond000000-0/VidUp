// Golden assertions for the TS schedule draft layer (Phase 5b Task 1).
// Run: node --experimental-strip-types tauri-app/scripts/schedule-draft-assertions.mjs
// Expectations transcribe the Rust setter tests in
// tauri-app/src-tauri/src/domain/schedule.rs (Schedule::new golden and the
// set_day_time / set_day_active tables) plus the ScheduleTestData builders
// in VidUp.Test/ScheduleTestData.cs. Message strings are byte-exact.
import assert from "node:assert/strict";

import {
  QUARTER_HOUR_VALUES,
  QUARTER_HOURS,
  QUARTER_HOURS_WITH_EMPTY,
  applyAdvancedScheduleChange,
  applyDayActiveChange,
  applyMonthlyDateBasedChange,
  applySlotChange,
  cloneSchedule,
  computeEnablement,
  defaultSchedule,
  monthlyRelativeEnablementKey,
  parseFrequencyAttempt,
  resetSchedule,
  validateScheduleDraft,
} from "../src/logic.ts";

let checks = 0;
function eq(actual, expected, label) {
  checks++;
  assert.strictEqual(actual, expected, label);
}
function deq(actual, expected, label) {
  checks++;
  assert.deepStrictEqual(actual, expected, label);
}
function ok(value, label) {
  checks++;
  assert.ok(value, label);
}
function snapshot(value) {
  return JSON.parse(JSON.stringify(value));
}

const NOW = "2026-01-02T10:16:37";
const ZERO = "00:00:00";
const ZERO_SLOT = [ZERO, null, null];
const DOTNET_MIN = "0001-01-01T00:00:00";
const FREQ_ERROR = "Only numbers > 0 allowed.";
const FIRST_MONDAY = { dayPosition: "First", dayOfWeek: "Monday" };

function fresh() {
  return defaultSchedule(NOW);
}

// ---------------------------------------------------------------------------
// A. defaultSchedule == Rust Schedule::new(sample_now) (schedule.rs:1622-1684)
// ---------------------------------------------------------------------------
{
  const expected = {
    scheduleFrequency: "Daily",
    ignoreUploadsBefore: null,
    startDate: NOW,
    uploadedUntil: DOTNET_MIN,
    specificDateDateTime: "2026-01-03T10:30:00",
    dailyDayFrequency: 1,
    dailyDefaultTime: ZERO,
    dailyHasAdvancedSchedule: false,
    dailyDays: [true, false, false],
    dailyDayTimes: { "0": [...ZERO_SLOT] },
    weeklyWeekFrequency: 1,
    weeklyDefaultTime: ZERO,
    weeklyDays: [true, false, false, false, false, false, false],
    weeklyHasAdvancedSchedule: false,
    weeklyDayTimes: { Monday: [...ZERO_SLOT] },
    monthlyMonthFrequency: 1,
    monthlyDefaultTime: ZERO,
    monthlyMonthDateBased: true,
    monthlyMonthDateBasedDates: [true, ...Array(30).fill(false)],
    monthlyMonthRelativeBasedCombinations: [{ ...FIRST_MONDAY }],
    monthlyHasAdvancedSchedule: false,
    monthlyMonthDateBasedDayTimes: { "0": [...ZERO_SLOT] },
    monthlyMonthRelativeBasedDayTimes: [{ Key: { ...FIRST_MONDAY }, Value: [...ZERO_SLOT] }],
  };
  deq(fresh(), expected, "A1 Schedule::new golden");

  // Rounding follows Rust rounded_to_next_quarter_hour on the +1day value:
  // exactly on a quarter hour stays; seconds past it round up.
  eq(defaultSchedule("2026-01-02T10:15:00").specificDateDateTime, "2026-01-03T10:15:00", "A2a exact quarter stays");
  eq(defaultSchedule("2026-01-02T10:15:37").specificDateDateTime, "2026-01-03T10:30:00", "A2b seconds past quarter round up");
  eq(defaultSchedule("2026-01-02T23:46:00").specificDateDateTime, "2026-01-04T00:00:00", "A2c rolls past midnight");

  eq(QUARTER_HOURS.length, 96, "A3a 96 quarter hours");
  eq(QUARTER_HOURS[0], "00:00", "A3b first");
  eq(QUARTER_HOURS[95], "23:45", "A3c last");
  deq(QUARTER_HOURS, QUARTER_HOUR_VALUES, "A3d QUARTER_HOURS reuses QUARTER_HOUR_VALUES");
  eq(QUARTER_HOURS_WITH_EMPTY.length, 97, "A3e 97 with empty");
  eq(QUARTER_HOURS_WITH_EMPTY[0], null, "A3f empty first");
  eq(QUARTER_HOURS_WITH_EMPTY[1], "00:00", "A3g then 00:00");
}

// ---------------------------------------------------------------------------
// B. cloneSchedule: deep copy incl. dormant KV entries (schedule.rs:1749)
// ---------------------------------------------------------------------------
{
  const s = fresh();
  s.monthlyMonthRelativeBasedCombinations = [{ dayPosition: "Second", dayOfWeek: "Friday" }];
  s.monthlyMonthRelativeBasedDayTimes = [
    { Key: { dayPosition: "Second", dayOfWeek: "Friday" }, Value: ["08:30:00", null, null] },
    { Key: { ...FIRST_MONDAY }, Value: ["07:15:00", "09:00:00", null] },
  ];
  s.uploadedUntil = "2026-02-01T12:00:00";
  s.ignoreUploadsBefore = "2026-02-01T12:00:00";
  const before = snapshot(s);
  const c = cloneSchedule(s);
  deq(c, before, "B1 clone preserves dormant entry + progress fields");
  c.monthlyMonthRelativeBasedDayTimes[1].Value[0] = "23:45:00";
  c.monthlyMonthRelativeBasedDayTimes[1].Key.dayPosition = "Third";
  c.dailyDays[1] = true;
  c.weeklyDayTimes.Monday[0] = "01:00:00";
  deq(s, before, "B2 clone is deep (mutating clone leaves original)");
  eq(cloneSchedule({ ...s, monthlyMonthRelativeBasedDayTimes: null }).monthlyMonthRelativeBasedDayTimes, null, "B3 null relative list preserved");
  deq(cloneSchedule({ ...s, monthlyMonthRelativeBasedDayTimes: [] }).monthlyMonthRelativeBasedDayTimes, [], "B4 empty relative list preserved (distinct from null)");
}

// ---------------------------------------------------------------------------
// C. applySlotChange — Daily (schedule.rs:2449-2527, 2529-2546)
// ---------------------------------------------------------------------------
{
  let s = fresh();
  let before = snapshot(s);
  let r = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 0 }, null);
  eq(r.error, "Day 1 Time 1 must not be unset.", "C1 slot0 unset");
  deq(r.draft, before, "C1 failed apply leaves draft unchanged");
  eq(r.draft, s, "C1 failed apply returns original draft");

  r = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 2 }, "10:00:00");
  eq(r.error, "Day 1 Time 3 can't be set if Day 1 Time 2 has no value.", "C2 slot2 without slot1");

  r = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 0 }, "08:00:00");
  eq(r.error, null, "C3a set slot0");
  s = r.draft;
  deq(s.dailyDayTimes["0"], ["08:00:00", null, null], "C3b slot0 stored");
  deq(before.dailyDayTimes["0"], ZERO_SLOT, "C3c original untouched by success");

  const orderMsg = "Day 1 Time 2 must be greater than Day 1 Time 1 and smaller than Day 1 Time 3.";
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 1 }, "08:00:00").error, orderMsg, "C4 slot1 equal to slot0");
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 1 }, "07:00:00").error, orderMsg, "C5 slot1 before slot0");
  s = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 1 }, "09:00:00").draft;
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 0 }, "09:00:00").error,
    "Day 1 Time 1 must be smaller than Day 1 Time 2.", "C6 slot0 reaching slot1");
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 0 }, "10:00:00").error,
    "Day 1 Time 1 must be smaller than Day 1 Time 2.", "C7 slot0 past slot1");
  deq(s.dailyDayTimes["0"], ["08:00:00", "09:00:00", null], "C8 failed applies did not mutate");

  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 2 }, "09:00:00").error,
    "Day 1 Time 3 must be greater than Day 1 Time 2.", "C9 slot2 equal to slot1");
  s = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 2 }, "10:00:00").draft;
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 1 }, null).error,
    "Day 1 Time 2 can't be unset if Day 1 Time 3 has a value.", "C10 slot1 unset while slot2 set");
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 1 }, "10:00:00").error, orderMsg, "C11 slot1 reaching slot2");
  s = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 2 }, null).draft;
  s = applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 1 }, null).draft;
  deq(s.dailyDayTimes["0"], ["08:00:00", null, null], "C12 clearing slot2 then slot1");

  // Slot0 creates a missing entry; slot1 on a missing entry errors by name.
  let s2 = fresh();
  s2.dailyDayTimes = {};
  eq(applySlotChange(s2, { kind: "daily", dayIndex: 1, slot: 1 }, "09:00:00").error,
    "No daily day times found for day index 1.", "C13 slot1 needs entry");
  eq(applySlotChange(s2, { kind: "daily", dayIndex: 1, slot: 0 }, null).error,
    "Day 2 Time 1 must not be unset.", "C14 day2 slot0 unset message");
  ok(!("1" in s2.dailyDayTimes), "C15 failed slot0 unset created no entry");
  const made = applySlotChange(s2, { kind: "daily", dayIndex: 1, slot: 0 }, "08:00");
  eq(made.error, null, "C16 HH:mm input accepted");
  deq(made.draft.dailyDayTimes["1"], ["08:00:00", null, null], "C17 stored as HH:mm:ss wire form");

  eq(applySlotChange(s, { kind: "daily", dayIndex: 3, slot: 0 }, "08:00:00").error,
    "dayIndex must be between 0 and 2.", "C18 dayIndex guard");
  eq(applySlotChange(s, { kind: "daily", dayIndex: 0, slot: 3 }, "08:00:00").error,
    "timeIndex must be between 0 and 2.", "C19 slot guard");

  // Off-quarter legacy strings survive untouched slots.
  let s3 = fresh();
  s3.dailyDayTimes["0"] = ["07:17:00", null, null];
  const r3 = applySlotChange(s3, { kind: "daily", dayIndex: 0, slot: 1 }, "09:00:00");
  eq(r3.error, null, "C20 off-quarter slot0 untouched accepts slot1");
  deq(r3.draft.dailyDayTimes["0"], ["07:17:00", "09:00:00", null], "C21 off-quarter string preserved");
}

// ---------------------------------------------------------------------------
// D. applySlotChange — Weekly (schedule.rs:2548-2630)
// ---------------------------------------------------------------------------
{
  let s = fresh();
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 0 }, null).error,
    "Weekly Time 1 must not be unset.", "D1 weekly slot0 unset (generic prefix)");
  ok(!("Tuesday" in s.weeklyDayTimes), "D2 no entry created by failed unset");
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 1 }, "09:00:00").error,
    "No weekly day times found for Tuesday.", "D3 slot1 needs entry");
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 3 }, "09:00:00").error,
    "timeIndex must be between 0 and 2.", "D4 slot guard");
  s = applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 0 }, "08:00:00").draft;
  deq(s.weeklyDayTimes.Tuesday, ["08:00:00", null, null], "D5 slot0 creates entry");
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 2 }, "10:00:00").error,
    "Tuesday Time 3 can't be set if Tuesday Time 2 has no value.", "D6 slot2 without slot1");
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 1 }, "08:00:00").error,
    "Tuesday Time 2 must be greater than Tuesday Time 1 and smaller than Tuesday Time 3.", "D7 slot1 order");
  s = applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 1 }, "09:00:00").draft;
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 0 }, "09:00:00").error,
    "Tuesday Time 1 must be smaller than Tuesday Time 2.", "D8 slot0 reaching slot1");
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 2 }, "09:00:00").error,
    "Tuesday Time 3 must be greater than Tuesday Time 2.", "D9 slot2 reaching slot1");
  s = applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 2 }, "10:00:00").draft;
  eq(applySlotChange(s, { kind: "weekly", weekday: "Tuesday", slot: 1 }, null).error,
    "Tuesday Time 2 can't be unset if Tuesday Time 3 has a value.", "D10 slot1 unset while slot2 set");
}

// ---------------------------------------------------------------------------
// E. applySlotChange — Monthly date-based (schedule.rs:2632-2700)
// ---------------------------------------------------------------------------
{
  let s = fresh();
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 0 }, null).error,
    "Monthly Time 1 must not be unset.", "E1 slot0 unset");
  ok(!("30" in s.monthlyMonthDateBasedDayTimes), "E2 no entry created");
  eq(applySlotChange(s, { kind: "monthlyDate", day: 32, slot: 0 }, "08:00:00").error,
    "dayIndex must be between 0 and 30.", "E3 day guard");
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 1 }, "09:00:00").error,
    "No monthly day times found for day 31.", "E4 slot1 needs entry (calendar day)");
  s = applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 0 }, "08:00:00").draft;
  deq(s.monthlyMonthDateBasedDayTimes["30"], ["08:00:00", null, null], "E5 key is day-1");
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 2 }, "10:00:00").error,
    "Monthly Time 3 can't be set if Monthly Time 2 has no value.", "E6 slot2 without slot1");
  s = applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 1 }, "09:00:00").draft;
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 0 }, "09:00:00").error,
    "Monthly Time 1 must be smaller than monthly Time 2.", "E7 slot0 smaller (lowercase monthly)");
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 0 }, "07:00:00").error, null, "E8 slot0 smaller ok");
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 2 }, "09:00:00").error,
    "Monthly Time 3 must be greater than Monthly Time 2.", "E9 slot2 greater");
  s = applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 2 }, "10:00:00").draft;
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 1 }, null).error,
    "Monthly Time 2 can't be unset if Monthly Time 3 has a value.", "E10 slot1 unset while slot2 set");
  eq(applySlotChange(s, { kind: "monthlyDate", day: 31, slot: 1 }, "10:00:00").error,
    "Monthly Time 2 must be greater than monthly Time 1 and smaller than monthly Time 3.", "E11 slot1 order");
}

// ---------------------------------------------------------------------------
// F. applySlotChange — Monthly relative (schedule.rs:2702-2838)
// ---------------------------------------------------------------------------
{
  let s = fresh();
  const target = { kind: "monthlyRelative", position: "Second", weekday: "Friday", slot: 0 };
  eq(applySlotChange(s, { ...target, slot: 0 }, null).error,
    "Monthly Time 1 must not be unset.", "F1 slot0 unset");
  eq(s.monthlyMonthRelativeBasedDayTimes.length, 1, "F2 no entry added by failed unset");
  eq(applySlotChange(s, { ...target, slot: 1 }, "09:00:00").error,
    "No monthly relative day times found for MonthRelativeCombination { day_position: Second, day_of_week: Friday }.",
    "F3 slot1 needs entry (Rust Debug form)");
  const r = applySlotChange(s, target, "08:30:00");
  eq(r.error, null, "F4 dormant creation ok");
  s = r.draft;
  deq(s.monthlyMonthRelativeBasedCombinations, [{ ...FIRST_MONDAY }], "F5 combinations unchanged (dormant)");
  deq(s.monthlyMonthRelativeBasedDayTimes, [
    { Key: { ...FIRST_MONDAY }, Value: [...ZERO_SLOT] },
    { Key: { dayPosition: "Second", dayOfWeek: "Friday" }, Value: ["08:30:00", null, null] },
  ], "F6 dormant entry appended");
  eq(applySlotChange(s, { ...target, slot: 2 }, "10:00:00").error,
    "Monthly Time 3 can't be set if Monthly Time 2 has no value.", "F7 slot2 without slot1");
  let s2 = applySlotChange(s, { ...target, slot: 1 }, "09:30:00").draft;
  s2 = applySlotChange(s2, { ...target, slot: 2 }, "10:30:00").draft;
  eq(applySlotChange(s2, { ...target, slot: 1 }, null).error,
    "Monthly Time 2 can't be unset if Monthly Time 3 has a value.", "F8 slot1 unset while slot2 set");

  // null day-times materializes on slot0 set.
  let s3 = fresh();
  s3.monthlyMonthRelativeBasedDayTimes = null;
  const r3 = applySlotChange(s3, { kind: "monthlyRelative", position: "First", weekday: "Monday", slot: 0 }, "07:00:00");
  deq(r3.draft.monthlyMonthRelativeBasedDayTimes,
    [{ Key: { ...FIRST_MONDAY }, Value: ["07:00:00", null, null] }], "F9 null materializes");
}

// ---------------------------------------------------------------------------
// G. applyDayActiveChange (schedule.rs:2842-3111) + auto-fill asymmetries
// ---------------------------------------------------------------------------
{
  // Daily
  let s = fresh();
  eq(applyDayActiveChange(s, { kind: "daily", dayIndex: 0 }, true).error,
    "dayIndex must be between 1 and 2.", "G1 daily day0 not a target");
  eq(applyDayActiveChange(s, { kind: "daily", dayIndex: 2 }, true).error,
    "Day 3 can't be activated if day 2 isn't active.", "G2 day3 needs day2");
  let r = applyDayActiveChange(s, { kind: "daily", dayIndex: 1 }, true);
  eq(r.error, null, "G3 activate day2");
  s = r.draft;
  deq(s.dailyDayTimes["1"], ZERO_SLOT, "G4 daily activate fills even with advanced OFF");
  s = applyDayActiveChange(s, { kind: "daily", dayIndex: 2 }, true).draft;
  deq(s.dailyDayTimes["2"], ZERO_SLOT, "G5 day3 fills");
  eq(applyDayActiveChange(s, { kind: "daily", dayIndex: 1 }, false).error,
    "Day 2 can't be deactivated if day 3 is active.", "G6 day2 blocked by day3");
  s = applyDayActiveChange(s, { kind: "daily", dayIndex: 2 }, false).draft;
  ok("2" in s.dailyDayTimes, "G7 deactivate keeps dormant entry");

  // Weekly
  let w = fresh();
  eq(applyDayActiveChange(w, { kind: "weekly", weekday: "Monday" }, false).error,
    "Monday is the last active day and can't be disabled.", "G8 weekly last active");
  w = applyDayActiveChange(w, { kind: "weekly", weekday: "Tuesday" }, true).draft;
  ok(w.weeklyDays[1], "G9 Tuesday active");
  ok(!("Tuesday" in w.weeklyDayTimes), "G10 no fill while advanced OFF");
  w = applyAdvancedScheduleChange(w, "weekly", true);
  deq(w.weeklyDayTimes.Tuesday, ZERO_SLOT, "G11 advanced ON fills active days");
  ok(!("Wednesday" in w.weeklyDayTimes), "G12 inactive Wednesday not filled");
  w = applyDayActiveChange(w, { kind: "weekly", weekday: "Wednesday" }, true).draft;
  deq(w.weeklyDayTimes.Wednesday, ZERO_SLOT, "G13 activate while advanced fills");
  w = applyDayActiveChange(w, { kind: "weekly", weekday: "Wednesday" }, false).draft;
  ok("Wednesday" in w.weeklyDayTimes, "G14 deactivate keeps dormant entry");
  // Weekly fills even when deactivating (entry missing under advanced ON).
  let w2 = fresh();
  w2 = applyDayActiveChange(w2, { kind: "weekly", weekday: "Tuesday" }, true).draft;
  w2.weeklyHasAdvancedSchedule = true; // direct field flip, entry still missing
  w2 = applyDayActiveChange(w2, { kind: "weekly", weekday: "Tuesday" }, false).draft;
  deq(w2.weeklyDayTimes.Tuesday, ZERO_SLOT, "G15 weekly deactivate also fills (asymmetry)");

  // Monthly date
  let m = fresh();
  eq(applyDayActiveChange(m, { kind: "monthlyDate", day: 1 }, false).error,
    "1. is the last active day and can't be disabled.", "G16 monthly last active");
  m = applyDayActiveChange(m, { kind: "monthlyDate", day: 5 }, true).draft;
  ok(!("4" in m.monthlyMonthDateBasedDayTimes), "G17 no fill while advanced OFF");
  m = applyAdvancedScheduleChange(m, "monthly", true);
  deq(m.monthlyMonthDateBasedDayTimes["4"], ZERO_SLOT, "G18 advanced ON fills active dates");
  m = applyDayActiveChange(m, { kind: "monthlyDate", day: 6 }, true).draft;
  deq(m.monthlyMonthDateBasedDayTimes["5"], ZERO_SLOT, "G19 activate+advanced fills");
  m = applyDayActiveChange(m, { kind: "monthlyDate", day: 6 }, false).draft;
  ok("5" in m.monthlyMonthDateBasedDayTimes, "G20 deactivate keeps dormant entry");
  eq(applyDayActiveChange(m, { kind: "monthlyDate", day: 32 }, true).error,
    "dayIndex must be between 0 and 30.", "G21 monthly day guard");

  // Monthly relative
  let rel = fresh();
  const friday2 = { kind: "monthlyRelative", position: "Second", weekday: "Friday" };
  eq(applyDayActiveChange(rel, { kind: "monthlyRelative", position: "First", weekday: "Monday" }, false).error,
    "Cannot remove last relative day position.", "G22 last combo protected");
  rel = applyDayActiveChange(rel, friday2, true).draft;
  deq(rel.monthlyMonthRelativeBasedCombinations,
    [{ ...FIRST_MONDAY }, { dayPosition: "Second", dayOfWeek: "Friday" }], "G23 combo appended");
  eq(rel.monthlyMonthRelativeBasedDayTimes.length, 1, "G24 no entry while advanced OFF");
  rel.monthlyMonthDateBased = false; // relative mode (Rust builder shape)
  rel = applyAdvancedScheduleChange(rel, "monthly", true);
  deq(rel.monthlyMonthRelativeBasedDayTimes[1].Value, ZERO_SLOT, "G25 advanced ON fills combos");
  rel = applySlotChange(rel, { ...friday2, slot: 0 }, "08:30:00").draft;
  rel = applySlotChange(rel, { kind: "monthlyRelative", position: "First", weekday: "Monday", slot: 0 }, "07:15:00").draft;
  rel = applyDayActiveChange(rel, { kind: "monthlyRelative", position: "First", weekday: "Monday" }, false).draft;
  deq(rel.monthlyMonthRelativeBasedCombinations, [{ dayPosition: "Second", dayOfWeek: "Friday" }], "G26 deactivate removes combo only");
  eq(rel.monthlyMonthRelativeBasedDayTimes.length, 2, "G27 dormant entry kept");
  rel = applyDayActiveChange(rel, { kind: "monthlyRelative", position: "First", weekday: "Monday" }, true).draft;
  deq(rel.monthlyMonthRelativeBasedDayTimes[0].Value, ["07:15:00", null, null], "G28 reactivation revives kept times");

  let dup = fresh();
  dup.monthlyMonthRelativeBasedCombinations.push({ ...FIRST_MONDAY });
  eq(applyDayActiveChange(dup, { kind: "monthlyRelative", position: "First", weekday: "Monday" }, true).error,
    "Unexpected MonthRelativeCombination count.", "G29 duplicate combo rejected");
}

// ---------------------------------------------------------------------------
// H. Advanced-toggle / monthly-mode helpers (extra exports beyond brief)
// ---------------------------------------------------------------------------
{
  let s = fresh();
  s.dailyDayTimes = {};
  const d = applyAdvancedScheduleChange(s, "daily", true);
  eq(d.dailyHasAdvancedSchedule, true, "H1 daily advanced plain toggle");
  deq(d.dailyDayTimes, {}, "H2 daily has NO check-fill");

  let m = fresh();
  m.monthlyMonthRelativeBasedDayTimes = [];
  m.monthlyHasAdvancedSchedule = true;
  const m2 = applyMonthlyDateBasedChange(m, false);
  eq(m2.monthlyMonthDateBased, false, "H3 mode switched");
  deq(m2.monthlyMonthRelativeBasedDayTimes,
    [{ Key: { ...FIRST_MONDAY }, Value: [...ZERO_SLOT] }], "H4 switch while advanced fills relative");

  let m3 = fresh();
  m3.monthlyMonthRelativeBasedDayTimes = [];
  const m4 = applyMonthlyDateBasedChange(m3, false);
  deq(m4.monthlyMonthRelativeBasedDayTimes, [], "H5 switch while not advanced does not fill");
}

// ---------------------------------------------------------------------------
// I. validateScheduleDraft
// ---------------------------------------------------------------------------
{
  const v0 = validateScheduleDraft(fresh(), { now: NOW, touchedSpecific: true });
  eq(v0.valid, true, "I1 default valid");
  deq(v0.errors, {}, "I1b no errors");

  // Specific 24h rule only when touched (design §4.1).
  let past = fresh();
  past.specificDateDateTime = "2026-01-01T00:00:00";
  eq(validateScheduleDraft(past, { now: NOW }).valid, true, "I2 past specific untouched passes");
  const vt = validateScheduleDraft(past, { now: NOW, touchedSpecific: true });
  eq(vt.valid, false, "I3 touched past specific invalid");
  eq(vt.errors.specific, "Specific date must be at least 24 hours in the future.", "I3b message");
  let edge = fresh();
  edge.specificDateDateTime = "2026-01-03T10:16:37"; // exactly now+24h
  eq(validateScheduleDraft(edge, { now: NOW, touchedSpecific: true }).valid, true, "I4 exact boundary passes");
  edge.specificDateDateTime = "2026-01-03T10:16:36";
  eq(validateScheduleDraft(edge, { now: NOW, touchedSpecific: true }).errors.specific,
    "Specific date must be at least 24 hours in the future.", "I5 one second early fails");

  let f = fresh();
  f.dailyDayFrequency = 0;
  f.weeklyWeekFrequency = -1;
  f.monthlyMonthFrequency = 0;
  const vf = validateScheduleDraft(f, { now: NOW });
  eq(vf.errors["daily.frequency"], FREQ_ERROR, "I6 daily frequency key/message");
  eq(vf.errors["weekly.frequency"], FREQ_ERROR, "I7 weekly frequency");
  eq(vf.errors["monthly.frequency"], FREQ_ERROR, "I8 monthly frequency");

  let pair = fresh();
  pair.dailyDays = [true, false, true];
  const vp = validateScheduleDraft(pair, { now: NOW });
  eq(vp.errors["daily.day3Active"], "Day 3 can't be activated if day 2 isn't active.", "I9 pair day3 key");
  eq(vp.errors["daily.day2Active"], "Day 2 can't be deactivated if day 3 is active.", "I10 pair day2 key");

  let bad = fresh();
  bad.dailyDayTimes["0"] = ["10:00:00", "09:00:00", null];
  const vb = validateScheduleDraft(bad, { now: NOW });
  eq(vb.errors["daily.day1.time1"], "Day 1 Time 1 must be smaller than Day 1 Time 2.", "I11 daily slot key/message");

  let wb = fresh();
  wb.weeklyDayTimes.Tuesday = ["08:00:00", "07:00:00", null];
  eq(validateScheduleDraft(wb, { now: NOW }).errors["weekly.Tuesday.time1"],
    "Tuesday Time 1 must be smaller than Tuesday Time 2.", "I12 weekly slot key/message");

  let wz = fresh();
  wz.weeklyDays = Array(7).fill(false);
  eq(validateScheduleDraft(wz, { now: NOW }).errors["weekly.active"],
    "No day of the week is active in this schedule.", "I13 weekly zero active");

  let mz = fresh();
  mz.monthlyMonthDateBasedDates = Array(31).fill(false);
  eq(validateScheduleDraft(mz, { now: NOW }).errors["monthly.active"],
    "No day of the month is active in this schedule.", "I14 monthly date zero active");
  let rz = fresh();
  rz.monthlyMonthDateBased = false;
  rz.monthlyMonthRelativeBasedCombinations = [];
  eq(validateScheduleDraft(rz, { now: NOW }).errors["monthly.active"],
    "No month relative day combinations in this schedule.", "I15 monthly relative zero combos");

  let mb = fresh();
  mb.monthlyMonthDateBasedDayTimes["30"] = ["10:00:00", "09:00:00", null];
  eq(validateScheduleDraft(mb, { now: NOW }).errors["monthly.time1"],
    "Monthly Time 1 must be smaller than monthly Time 2.", "I16 monthly slot collapsed key");

  let miss = fresh();
  miss.weeklyHasAdvancedSchedule = true;
  delete miss.weeklyDayTimes.Monday;
  eq(validateScheduleDraft(miss, { now: NOW }).errors["weekly.Monday.time1"],
    "Weekly Time 1 must not be unset.", "I17 advanced+active missing entry");

  let dorm = fresh();
  dorm.weeklyDayTimes.Wednesday = ["10:00:00", "09:00:00", null]; // dormant day entry
  eq(validateScheduleDraft(dorm, { now: NOW }).errors["weekly.Wednesday.time1"],
    "Wednesday Time 1 must be smaller than Wednesday Time 2.", "I18 dormant entries validated too");

  let offq = fresh();
  offq.dailyDayTimes["0"] = ["07:17:00", "09:00:00", null];
  eq(validateScheduleDraft(offq, { now: NOW }).valid, true, "I19 off-quarter legacy passes (no quarter rule)");

  // Monthly missing-entry validation is mode-conditional (fix round 1):
  // the rule applies only to the selected monthly mode, on both branches.
  const crossA = cloneSchedule(fresh());
  crossA.monthlyMonthDateBased = true; // date mode selected
  crossA.monthlyHasAdvancedSchedule = true;
  crossA.monthlyMonthRelativeBasedDayTimes = []; // active First-Monday combo, entry missing
  const vCrossA = validateScheduleDraft(crossA, { now: NOW });
  eq(vCrossA.errors["monthly.time1"], undefined, "I20 cross-mode A: relative missing entry not flagged in date mode");
  eq(vCrossA.valid, true, "I20b cross-mode A draft valid");

  const crossB = cloneSchedule(fresh());
  crossB.monthlyMonthDateBased = false; // relative mode selected
  crossB.monthlyHasAdvancedSchedule = true;
  delete crossB.monthlyMonthDateBasedDayTimes["0"]; // active date day 1, entry missing
  const vCrossB = validateScheduleDraft(crossB, { now: NOW });
  eq(vCrossB.errors["monthly.time1"], undefined, "I21 cross-mode B: date missing entry not flagged in relative mode");
  eq(vCrossB.valid, true, "I21b cross-mode B draft valid");

  const selDate = cloneSchedule(fresh());
  selDate.monthlyMonthDateBased = true; // date mode selected
  selDate.monthlyHasAdvancedSchedule = true;
  delete selDate.monthlyMonthDateBasedDayTimes["0"]; // active date day 1, entry missing
  const vSelDate = validateScheduleDraft(selDate, { now: NOW });
  eq(vSelDate.errors["monthly.time1"], "Monthly Time 1 must not be unset.", "I22 selected date mode: missing entry flagged");
  eq(vSelDate.valid, false, "I22b selected date mode draft invalid");

  const selRel = cloneSchedule(fresh());
  selRel.monthlyMonthDateBased = false; // relative mode selected
  selRel.monthlyHasAdvancedSchedule = true;
  selRel.monthlyMonthRelativeBasedDayTimes = []; // active combo, entry missing
  const vSelRel = validateScheduleDraft(selRel, { now: NOW });
  eq(vSelRel.errors["monthly.time1"], "Monthly Time 1 must not be unset.", "I23 selected relative mode: missing entry flagged");
  eq(vSelRel.valid, false, "I23b selected relative mode draft invalid");
}

// ---------------------------------------------------------------------------
// J. resetSchedule (C# Reset; uploadedUntil/ignoreUploadsBefore preserved)
// ---------------------------------------------------------------------------
{
  let s = fresh();
  s.uploadedUntil = "2026-03-01T10:30:00";
  s.ignoreUploadsBefore = "2026-02-01T00:00:00";
  s.scheduleFrequency = "Weekly";
  s.weeklyWeekFrequency = 5;
  s.dailyDayTimes["0"] = ["08:00:00", null, null];
  const resetAt = "2026-02-10T08:00:00";
  const r = resetSchedule(s, resetAt);
  const expected = defaultSchedule(resetAt);
  expected.uploadedUntil = "2026-03-01T10:30:00";
  expected.ignoreUploadsBefore = "2026-02-01T00:00:00";
  deq(r, expected, "J1 reset == defaults(now) with preserved progress fields");
  eq(r.startDate, resetAt, "J2 startDate=now");
  eq(r.scheduleFrequency, "Daily", "J3 frequency back to Daily");
}

// ---------------------------------------------------------------------------
// K. computeEnablement (C# PublishAtScheduleViewModel *Enabled rules)
// ---------------------------------------------------------------------------
{
  const e0 = computeEnablement(fresh());
  eq(e0.dailyDefaultTimeEnabled, true, "K1 daily default enabled when not advanced");
  eq(e0.weeklyDefaultTimeEnabled, true, "K2 weekly default enabled");
  eq(e0.monthlyDefaultTimeEnabled, true, "K3 monthly default enabled");
  eq(e0.dailyDay2ActiveEnabled, false, "K4 day2 toggle needs advanced");
  eq(e0.dailyDay3ActiveEnabled, false, "K5 day3 toggle needs advanced");
  deq(e0.dailyDays[0], { time1: false, time2: false, time3: false }, "K6 slots off when not advanced");

  let s = fresh();
  s.dailyHasAdvancedSchedule = true;
  s.dailyDays = [true, true, false];
  s.dailyDayTimes = { "0": ["08:00:00", null, null], "1": ["08:00:00", "09:00:00", null] };
  const e1 = computeEnablement(s);
  eq(e1.dailyDefaultTimeEnabled, false, "K7 default disabled when advanced");
  eq(e1.dailyDay2ActiveEnabled, true, "K8 day2 toggle on");
  deq(e1.dailyDays[0], { time1: true, time2: true, time3: false }, "K9 time3 needs slot2");
  deq(e1.dailyDays[1], { time1: true, time2: true, time3: true }, "K10 slot2 present enables time3");
  deq(e1.dailyDays[2], { time1: false, time2: false, time3: false }, "K11 inactive day slots off");

  let w = fresh();
  w.weeklyHasAdvancedSchedule = true;
  w.weeklyDayTimes.Monday = ["08:00:00", "09:00:00", null];
  const e2 = computeEnablement(w);
  deq(e2.weekly.Monday, { time1: true, time2: true, time3: true }, "K12 weekly Monday");
  deq(e2.weekly.Tuesday, { time1: false, time2: false, time3: false }, "K13 weekly inactive Tuesday");

  let m = fresh();
  m.monthlyHasAdvancedSchedule = true;
  m.monthlyMonthDateBasedDayTimes["0"] = ["08:00:00", "09:00:00", null];
  const e3 = computeEnablement(m);
  deq(e3.monthlyDateDays[0], { time1: true, time2: true, time3: true }, "K14 monthly date day1");
  deq(e3.monthlyDateDays[1], { time1: false, time2: false, time3: false }, "K15 monthly date inactive");
  const key = monthlyRelativeEnablementKey("First", "Monday");
  deq(e3.monthlyRelative[key], { time1: true, time2: true, time3: false }, "K16 relative combo active, slot2 absent");
}

// ---------------------------------------------------------------------------
// L. parseFrequencyAttempt (C# OnlyIntGreaterZeroRule)
// ---------------------------------------------------------------------------
{
  deq(parseFrequencyAttempt("3"), { value: 3 }, "L1 plain");
  deq(parseFrequencyAttempt(" 12 "), { value: 12 }, "L2 surrounding whitespace");
  deq(parseFrequencyAttempt("+4"), { value: 4 }, "L3 explicit plus");
  deq(parseFrequencyAttempt("003"), { value: 3 }, "L4 leading zeros");
  for (const bad of ["0", "-1", "", "abc", "1.5", "9999999999", "  "]) {
    deq(parseFrequencyAttempt(bad), { error: FREQ_ERROR }, `L5 reject ${JSON.stringify(bad)}`);
  }
}

// ---------------------------------------------------------------------------
// M. ScheduleTestData-shaped builders (WeeklyStart/MonthlyStart, 12:00)
// ---------------------------------------------------------------------------
{
  // Weekly builder shape: start Monday 2026-01-05, only Friday active, 12:00.
  let s = fresh();
  s.startDate = "2026-01-05T00:00:00";
  s.weeklyDefaultTime = "12:00:00";
  s = applyDayActiveChange(s, { kind: "weekly", weekday: "Friday" }, true).draft;
  s = applyDayActiveChange(s, { kind: "weekly", weekday: "Monday" }, false).draft;
  deq(s.weeklyDays, [false, false, false, false, true, false, false], "M1 Friday-only weekly (Mon-first)");
  eq(validateScheduleDraft(s, { now: NOW }).valid, true, "M2 builder shape valid");

  // Monthly relative builder shape: MonthlyStart, Second Friday, 12:00.
  let m = fresh();
  m.startDate = "2026-01-01T00:00:00";
  m.monthlyDefaultTime = "12:00:00";
  m.monthlyMonthDateBased = false;
  m = applyDayActiveChange(m, { kind: "monthlyRelative", position: "Second", weekday: "Friday" }, true).draft;
  m = applyDayActiveChange(m, { kind: "monthlyRelative", position: "First", weekday: "Monday" }, false).draft;
  deq(m.monthlyMonthRelativeBasedCombinations, [{ dayPosition: "Second", dayOfWeek: "Friday" }], "M3 Second-Friday combo");
}

console.log(`schedule-draft-assertions: ${checks} checks passed`);
