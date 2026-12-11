import { useEffect, useId, useMemo, useRef, useState } from "react";

import {
  DAY_POSITION_NAMES,
  WEEKDAYS_MONDAY_FIRST,
  applyAdvancedScheduleChange,
  applyDayActiveChange,
  applyMonthlyDateBasedChange,
  applySlotChange,
  cloneSchedule,
  computeEnablement,
  errorMessage,
  monthlyRelativeEnablementKey,
  monthlyRelativeSlotsOf,
  parseFrequencyAttempt,
  resetSchedule,
  validateScheduleDraft,
  type DayActiveTarget,
  type DayPositionName,
  type ScheduleApplyResult,
  type WeekdayName,
} from "../logic";
import type { Schedule, ScheduleFrequency } from "../types";
import { FieldError, SlotTriple, TimeSelect, ToggleField } from "./ScheduleEditorControls";

export interface ScheduleEditorDialogProps {
  open: boolean;
  /** Schedule to edit; cloned when the dialog opens (snapshot semantics). */
  schedule: Schedule;
  /** Current local wall clock, wire form `"YYYY-MM-DDTHH:MM:SS"`. */
  now: string;
  /** Called with the whole draft (including the untouched `startDate`,
   * `uploadedUntil` and `ignoreUploadsBefore`). The parent owns closing; a
   * rejection keeps this dialog open and is shown inside it: this component
   * never closes itself on Accept. */
  onAccept: (draft: Schedule) => Promise<void> | void;
  onCancel: () => void;
}

type FrequencyKind = "daily" | "weekly" | "monthly";

interface FrequencyAttempts {
  daily: string;
  weekly: string;
  monthly: string;
}

const FREQUENCIES: ScheduleFrequency[] = ["SpecificDate", "Daily", "Weekly", "Monthly"];

const FREQUENCY_LABELS: Record<ScheduleFrequency, string> = {
  SpecificDate: "Specific Date",
  Daily: "Daily",
  Weekly: "Weekly",
  Monthly: "Monthly",
};

const KIND_SECTION: Record<FrequencyKind, ScheduleFrequency> = {
  daily: "Daily",
  weekly: "Weekly",
  monthly: "Monthly",
};

/** C# `DayPosition` display names (`Last-1` style for the LastMinus members). */
const DAY_POSITION_LABELS: Record<DayPositionName, string> = {
  First: "First",
  Second: "Second",
  Third: "Third",
  Fourth: "Fourth",
  Fifth: "Fifth",
  Last: "Last",
  LastMinus1: "Last-1",
  LastMinus2: "Last-2",
  LastMinus3: "Last-3",
  LastMinus4: "Last-4",
};

function combinationLabel(dayPosition: DayPositionName, dayOfWeek: WeekdayName): string {
  return `${DAY_POSITION_LABELS[dayPosition]} ${dayOfWeek}`;
}

function attemptTexts(schedule: Schedule): FrequencyAttempts {
  return {
    daily: String(schedule.dailyDayFrequency),
    weekly: String(schedule.weeklyWeekFrequency),
    monthly: String(schedule.monthlyMonthFrequency),
  };
}

function sectionOfErrorKey(key: string): ScheduleFrequency {
  if (key === "specific") return "SpecificDate";
  if (key.startsWith("daily.")) return "Daily";
  if (key.startsWith("weekly.")) return "Weekly";
  return "Monthly";
}

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

/** Tomorrow's local calendar date (C# `SpecificDateFirstDate`), derived from
 * the naive `now` string so it follows the same local wall clock. */
function specificMinDate(now: string): string {
  const [year, month, day] = now.slice(0, 10).split("-").map(Number);
  if (!Number.isFinite(year) || !Number.isFinite(month) || !Number.isFinite(day)) {
    return now.slice(0, 10);
  }
  const tomorrow = new Date(year, month - 1, day + 1);
  return `${tomorrow.getFullYear()}-${pad2(tomorrow.getMonth() + 1)}-${pad2(tomorrow.getDate())}`;
}

const DISABLED_SLOTS = { time1: false, time2: false, time3: false };

/**
 * Publish-at schedule editor (C# `PublishAtScheduleControl` mirror): one
 * frequency section at a time, draft-based validate-before-mutate edits,
 * attempt text for the frequency textboxes, per-field snap-back errors,
 * Reset and Accept/Cancel. Native `<dialog>`: Escape cancels (through
 * `onCancel`), the parent closes it, and the browser restores focus to the
 * trigger. Accept stays disabled while any attempt text or the draft itself
 * is invalid, and while a save is in flight; a rejected save stays open and
 * shows its error inside the dialog (design §4.6).
 */
export function ScheduleEditorDialog({ open, schedule, now, onAccept, onCancel }: ScheduleEditorDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const frequencyRef = useRef<HTMLSelectElement>(null);
  const baseId = useId();
  const nowRef = useRef(now);
  const titleId = `${baseId}-title`;

  const [draft, setDraft] = useState<Schedule>(() => cloneSchedule(schedule));
  const [attempts, setAttempts] = useState<FrequencyAttempts>(() => attemptTexts(schedule));
  const [touchedSpecific, setTouchedSpecific] = useState(false);
  /** Snap-back errors from apply functions, keyed by the control's own id and
   * cleared only by a successful edit of that same control. */
  const [applyErrors, setApplyErrors] = useState<Record<string, string>>({});
  const [selectedDateDay, setSelectedDateDay] = useState(1);
  const [relativePosition, setRelativePosition] = useState<DayPositionName>("First");
  const [relativeWeekday, setRelativeWeekday] = useState<WeekdayName>("Monday");
  /** Server rejection of the last Accept, shown inside the dialog until the
   * next successful Accept or reopen (design §4.6). */
  const [saveError, setSaveError] = useState<string | null>(null);
  const [savePending, setSavePending] = useState(false);
  /** Synchronous double-submit guard: React state alone cannot stop a second
   * click in the same frame from re-entering `accept`. */
  const savePendingRef = useRef(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (!open) {
      if (dialog.open) dialog.close();
      return;
    }
    const fresh = cloneSchedule(schedule);
    nowRef.current = now;
    setDraft(fresh);
    setAttempts(attemptTexts(fresh));
    setTouchedSpecific(false);
    setSaveError(null);
    setSavePending(false);
    savePendingRef.current = false;
    setApplyErrors({});
    setSelectedDateDay(1);
    setRelativePosition(fresh.monthlyMonthRelativeBasedCombinations[0]?.dayPosition ?? "First");
    setRelativeWeekday(fresh.monthlyMonthRelativeBasedCombinations[0]?.dayOfWeek ?? "Monday");
    if (!dialog.open) dialog.showModal();
    frequencyRef.current?.focus();
    // `schedule` and `now` are snapshots read at open time (CopyTemplateDialog
    // pattern): changes while open do not reset the draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const attemptsParsed = useMemo(
    () => ({
      daily: parseFrequencyAttempt(attempts.daily),
      weekly: parseFrequencyAttempt(attempts.weekly),
      monthly: parseFrequencyAttempt(attempts.monthly),
    }),
    [attempts],
  );
  const attemptErrors: Record<FrequencyKind, string | null> = {
    daily: "error" in attemptsParsed.daily ? attemptsParsed.daily.error : null,
    weekly: "error" in attemptsParsed.weekly ? attemptsParsed.weekly.error : null,
    monthly: "error" in attemptsParsed.monthly ? attemptsParsed.monthly.error : null,
  };
  const validation = useMemo(
    () => validateScheduleDraft(draft, { now: nowRef.current, touchedSpecific }),
    [draft, touchedSpecific],
  );
  const enablement = useMemo(() => computeEnablement(draft), [draft]);
  const canAccept =
    validation.valid && attemptErrors.daily === null && attemptErrors.weekly === null && attemptErrors.monthly === null;
  const activeKind: FrequencyKind | null =
    draft.scheduleFrequency === "SpecificDate" ? null : (draft.scheduleFrequency.toLowerCase() as FrequencyKind);

  const fid = (key: string): string => `${baseId}-${key}`;
  const errors = validation.errors;
  const validationError = (key: string): string | null => errors[key] ?? null;
  const fieldError = (applyKey: string, validationKey?: string): string | null => {
    const applied = applyErrors[applyKey];
    if (applied !== undefined) return applied;
    return validationKey === undefined ? null : (errors[validationKey] ?? null);
  };
  const monthlyTimeErrorId = (slot: 1 | 2 | 3): string => fid(`monthly-time${slot}-error`);

  // --- draft edit handlers -------------------------------------------------

  function applyEditResult(key: string, result: ScheduleApplyResult): void {
    if (result.error !== null) {
      const error = result.error;
      setApplyErrors((previous) => ({ ...previous, [key]: error }));
      return;
    }
    setDraft(result.draft);
    setApplyErrors((previous) => {
      if (previous[key] === undefined) return previous;
      const next = { ...previous };
      delete next[key];
      return next;
    });
  }

  function changeFrequencyText(kind: FrequencyKind, text: string): void {
    setAttempts((previous) => ({ ...previous, [kind]: text }));
    const parsed = parseFrequencyAttempt(text);
    if (!("value" in parsed)) return; // invalid attempt: draft keeps the last valid value
    const value = parsed.value;
    setDraft((previous) => {
      const next = cloneSchedule(previous);
      if (kind === "daily") next.dailyDayFrequency = value;
      else if (kind === "weekly") next.weeklyWeekFrequency = value;
      else next.monthlyMonthFrequency = value;
      return next;
    });
  }

  function changeFrequency(value: ScheduleFrequency): void {
    // No validation on the switch itself (C#: plain domain assignment).
    setDraft((previous) => {
      const next = cloneSchedule(previous);
      next.scheduleFrequency = value;
      return next;
    });
  }

  function changeAdvanced(kind: FrequencyKind, value: boolean): void {
    setDraft((previous) => applyAdvancedScheduleChange(previous, kind, value));
  }

  function changeDefaultTime(kind: FrequencyKind, value: string | null): void {
    if (value === null) return;
    const time = `${value}:00`;
    setDraft((previous) => {
      const next = cloneSchedule(previous);
      if (kind === "daily") next.dailyDefaultTime = time;
      else if (kind === "weekly") next.weeklyDefaultTime = time;
      else next.monthlyDefaultTime = time;
      return next;
    });
  }

  function changeSpecificDate(date: string): void {
    if (date === "") return;
    setTouchedSpecific(true);
    setDraft((previous) => {
      const next = cloneSchedule(previous);
      next.specificDateDateTime = `${date}T${previous.specificDateDateTime.slice(11) || "00:00:00"}`;
      return next;
    });
  }

  function changeSpecificTime(value: string | null): void {
    if (value === null) return;
    setTouchedSpecific(true);
    setDraft((previous) => {
      const next = cloneSchedule(previous);
      next.specificDateDateTime = `${previous.specificDateDateTime.slice(0, 10)}T${value}:00`;
      return next;
    });
  }

  function changeDailySlot(dayIndex: 0 | 1 | 2, slot: 0 | 1 | 2, value: string | null): void {
    const key = `${fid(`daily-day${dayIndex + 1}`)}-time${slot + 1}`;
    applyEditResult(key, applySlotChange(draft, { kind: "daily", dayIndex, slot }, value));
  }

  function changeWeeklySlot(weekday: WeekdayName, slot: 0 | 1 | 2, value: string | null): void {
    const key = `${fid(`weekly-${weekday}`)}-time${slot + 1}`;
    applyEditResult(key, applySlotChange(draft, { kind: "weekly", weekday, slot }, value));
  }

  function changeMonthlyDateSlot(day: number, slot: 0 | 1 | 2, value: string | null): void {
    const key = `${fid(`monthly-date-${day}`)}-time${slot + 1}`;
    applyEditResult(key, applySlotChange(draft, { kind: "monthlyDate", day, slot }, value));
  }

  function changeMonthlyRelativeSlot(
    position: DayPositionName,
    weekday: WeekdayName,
    slot: 0 | 1 | 2,
    value: string | null,
  ): void {
    const key = `${fid(`monthly-relative-${position}-${weekday}`)}-time${slot + 1}`;
    applyEditResult(key, applySlotChange(draft, { kind: "monthlyRelative", position, weekday, slot }, value));
  }

  function changeDayActive(key: string, target: DayActiveTarget, active: boolean): void {
    applyEditResult(key, applyDayActiveChange(draft, target, active));
  }

  function changeMonthlyMode(dateBased: boolean): void {
    setDraft((previous) => applyMonthlyDateBasedChange(previous, dateBased));
  }

  function reset(): void {
    const next = resetSchedule(draft, nowRef.current);
    setDraft(next);
    setAttempts(attemptTexts(next));
    // Reset's specific date is tomorrow rounded up, future by construction, so
    // the touch-only 24h rule starts fresh (C# Reset also reinitializes all views).
    setTouchedSpecific(false);
    setApplyErrors({});
    setSaveError(null);
    setSelectedDateDay(1);
    setRelativePosition(next.monthlyMonthRelativeBasedCombinations[0]?.dayPosition ?? "First");
    setRelativeWeekday(next.monthlyMonthRelativeBasedCombinations[0]?.dayOfWeek ?? "Monday");
  }

  async function accept(): Promise<void> {
    if (!canAccept || savePendingRef.current) return;
    savePendingRef.current = true;
    setSavePending(true);
    setSaveError(null);
    try {
      // The parent owns closing (it closes only after the save acks); a
      // rejection keeps this dialog open per design §4.6. A synchronous throw
      // from `onAccept` lands in the same catch as a rejected promise.
      await onAccept(draft);
      setSaveError(null);
    } catch (error) {
      setSaveError(`Could not save schedule. ${errorMessage(error)} Fix the schedule and try again.`);
    } finally {
      savePendingRef.current = false;
      setSavePending(false);
    }
  }

  // --- sections ------------------------------------------------------------

  function renderFrequency() {
    const id = fid("frequency");
    return (
      <section className="schedule-section" aria-labelledby={fid("frequency-heading")}>
        <div className="schedule-section-head">
          <h3 className="schedule-section-title" id={fid("frequency-heading")}>
            Publish at schedule frequency
          </h3>
          <button type="button" className="btn btn-secondary" disabled={savePending} onClick={reset}>
            Reset
          </button>
        </div>
        <div className="schedule-inline-row">
          <label className="schedule-inline-label" htmlFor={id}>
            Frequency
          </label>
          <select
            ref={frequencyRef}
            id={id}
            className="field-input field-select schedule-frequency-select"
            value={draft.scheduleFrequency}
            onChange={(event) => changeFrequency(event.currentTarget.value as ScheduleFrequency)}
          >
            {FREQUENCIES.map((frequency) => (
              <option key={frequency} value={frequency}>
                {FREQUENCY_LABELS[frequency]}
              </option>
            ))}
          </select>
        </div>
        <p className="field-hint">Reset restores the default settings for all frequencies.</p>
      </section>
    );
  }

  function renderSpecific() {
    const dateId = fid("specific-date");
    const timeId = fid("specific-time");
    const errorId = fid("specific-error");
    const error = validationError("specific");
    return (
      <section className="schedule-section" aria-labelledby={fid("specific-heading")}>
        <h3 className="schedule-section-title" id={fid("specific-heading")}>
          Specific date settings
        </h3>
        <div className="schedule-inline-row">
          <label className="schedule-inline-label" htmlFor={dateId}>
            On
          </label>
          <input
            id={dateId}
            className="field-input schedule-date-input"
            type="date"
            min={specificMinDate(nowRef.current)}
            value={draft.specificDateDateTime.slice(0, 10)}
            aria-invalid={error !== null ? true : undefined}
            aria-describedby={error !== null ? errorId : undefined}
            onChange={(event) => changeSpecificDate(event.currentTarget.value)}
          />
          <span className="schedule-inline-label" aria-hidden="true">
            at
          </span>
          <TimeSelect
            id={timeId}
            value={draft.specificDateDateTime.slice(11)}
            includeEmpty={false}
            ariaLabel="Specific date time"
            extraDescribedBy={error !== null ? errorId : undefined}
            onChange={changeSpecificTime}
          />
        </div>
        <FieldError id={errorId} message={error} />
      </section>
    );
  }

  function renderDaily() {
    const frequencyId = fid("daily-frequency");
    const frequencyErrorId = `${frequencyId}-error`;
    const frequencyError = attemptErrors.daily ?? validationError("daily.frequency");
    return (
      <section className="schedule-section" aria-labelledby={fid("daily-heading")}>
        <h3 className="schedule-section-title" id={fid("daily-heading")}>
          Daily settings
        </h3>
        <div className="schedule-inline-row">
          <label className="schedule-inline-label" htmlFor={frequencyId}>
            Every
          </label>
          <input
            id={frequencyId}
            className="field-input schedule-frequency-input"
            type="text"
            inputMode="numeric"
            autoComplete="off"
            spellCheck={false}
            value={attempts.daily}
            aria-invalid={frequencyError !== null ? true : undefined}
            aria-describedby={frequencyError !== null ? frequencyErrorId : undefined}
            onChange={(event) => changeFrequencyText("daily", event.currentTarget.value)}
          />
          <span className="schedule-inline-label">days at</span>
          <TimeSelect
            id={fid("daily-default-time")}
            value={draft.dailyDefaultTime}
            includeEmpty={false}
            disabled={!enablement.dailyDefaultTimeEnabled}
            ariaLabel="Daily default time"
            onChange={(value) => changeDefaultTime("daily", value)}
          />
        </div>
        <FieldError id={frequencyErrorId} message={frequencyError} />
        <div className="schedule-toggle-row">
          <ToggleField
            id={fid("daily-advanced")}
            label="Advanced schedule"
            checked={draft.dailyHasAdvancedSchedule}
            onChange={(value) => changeAdvanced("daily", value)}
          />
        </div>
        <p className="field-hint">Up to 3 publish times a day, for up to 3 days.</p>
        <div className="schedule-toggle-row">
          <span className="schedule-inline-label">Day 1</span>
          <ToggleField
            id={fid("daily-day2-active")}
            label="Day 2"
            checked={draft.dailyDays[1] === true}
            disabled={!enablement.dailyDay2ActiveEnabled}
            error={fieldError(fid("daily-day2-active"))}
            onChange={(value) => changeDayActive(fid("daily-day2-active"), { kind: "daily", dayIndex: 1 }, value)}
          />
          <ToggleField
            id={fid("daily-day3-active")}
            label="Day 3"
            checked={draft.dailyDays[2] === true}
            disabled={!enablement.dailyDay3ActiveEnabled}
            // The pair rule emits both directions; show the actionable one
            // (day 3 needs day 2) on the day-3 toggle.
            error={fieldError(fid("daily-day3-active"), "daily.day3Active")}
            onChange={(value) => changeDayActive(fid("daily-day3-active"), { kind: "daily", dayIndex: 2 }, value)}
          />
        </div>
        <div className="schedule-slot-grid schedule-slot-grid-daily">
          {([0, 1, 2] as const).map((dayIndex) => (
            <SlotTriple
              key={dayIndex}
              idPrefix={fid(`daily-day${dayIndex + 1}`)}
              legend={`Day ${dayIndex + 1}`}
              slots={draft.dailyDayTimes[String(dayIndex)]}
              enablement={enablement.dailyDays[dayIndex]}
              errorForSlot={(slot) =>
                fieldError(`${fid(`daily-day${dayIndex + 1}`)}-time${slot}`, `daily.day${dayIndex + 1}.time${slot}`)
              }
              onChange={(slot, value) => changeDailySlot(dayIndex, slot, value)}
            />
          ))}
        </div>
      </section>
    );
  }

  function renderWeekly() {
    const frequencyId = fid("weekly-frequency");
    const frequencyErrorId = `${frequencyId}-error`;
    const frequencyError = attemptErrors.weekly ?? validationError("weekly.frequency");
    return (
      <section className="schedule-section" aria-labelledby={fid("weekly-heading")}>
        <h3 className="schedule-section-title" id={fid("weekly-heading")}>
          Weekly settings
        </h3>
        <div className="schedule-inline-row">
          <label className="schedule-inline-label" htmlFor={frequencyId}>
            Every
          </label>
          <input
            id={frequencyId}
            className="field-input schedule-frequency-input"
            type="text"
            inputMode="numeric"
            autoComplete="off"
            spellCheck={false}
            value={attempts.weekly}
            aria-invalid={frequencyError !== null ? true : undefined}
            aria-describedby={frequencyError !== null ? frequencyErrorId : undefined}
            onChange={(event) => changeFrequencyText("weekly", event.currentTarget.value)}
          />
          <span className="schedule-inline-label">weeks at</span>
          <TimeSelect
            id={fid("weekly-default-time")}
            value={draft.weeklyDefaultTime}
            includeEmpty={false}
            disabled={!enablement.weeklyDefaultTimeEnabled}
            ariaLabel="Weekly default time"
            onChange={(value) => changeDefaultTime("weekly", value)}
          />
        </div>
        <FieldError id={frequencyErrorId} message={frequencyError} />
        <div className="schedule-weekday-row">
          {WEEKDAYS_MONDAY_FIRST.map((weekday, index) => (
            <ToggleField
              key={weekday}
              id={fid(`weekly-${weekday}-active`)}
              className="schedule-weekday-toggle"
              label={
                <>
                  <span aria-hidden="true">{weekday.slice(0, 1)}</span>
                  <span className="sr-only">{weekday}</span>
                </>
              }
              checked={draft.weeklyDays[index] === true}
              error={fieldError(fid(`weekly-${weekday}-active`))}
              onChange={(value) => changeDayActive(fid(`weekly-${weekday}-active`), { kind: "weekly", weekday }, value)}
            />
          ))}
        </div>
        <FieldError id={fid("weekly-active-error")} message={validationError("weekly.active")} />
        <div className="schedule-toggle-row">
          <ToggleField
            id={fid("weekly-advanced")}
            label="Advanced schedule"
            checked={draft.weeklyHasAdvancedSchedule}
            onChange={(value) => changeAdvanced("weekly", value)}
          />
        </div>
        <p className="field-hint">Up to 3 publish times for each active day.</p>
        <div className="schedule-slot-grid schedule-slot-grid-weekly">
          {WEEKDAYS_MONDAY_FIRST.map((weekday) => (
            <SlotTriple
              key={weekday}
              idPrefix={fid(`weekly-${weekday}`)}
              legend={weekday}
              slots={draft.weeklyDayTimes[weekday]}
              enablement={enablement.weekly[weekday]}
              errorForSlot={(slot) =>
                fieldError(`${fid(`weekly-${weekday}`)}-time${slot}`, `weekly.${weekday}.time${slot}`)
              }
              onChange={(slot, value) => changeWeeklySlot(weekday, slot, value)}
            />
          ))}
        </div>
      </section>
    );
  }

  function renderMonthly() {
    const frequencyId = fid("monthly-frequency");
    const frequencyErrorId = `${frequencyId}-error`;
    const frequencyError = attemptErrors.monthly ?? validationError("monthly.frequency");
    const dateBased = draft.monthlyMonthDateBased;
    const combinations = draft.monthlyMonthRelativeBasedCombinations;
    const currentCombinationIndex = combinations.findIndex(
      (combination) => combination.dayPosition === relativePosition && combination.dayOfWeek === relativeWeekday,
    );
    const relativeActive = currentCombinationIndex >= 0;
    // Per-selection error keys (same scheme as the slot keys below): a
    // snap-back error for one day/combination must not surface under the
    // toggle once a different day/combination is selected.
    const relativeToggleId = fid(`monthly-relative-${relativePosition}-${relativeWeekday}-active`);
    const dateToggleId = fid(`monthly-date-${selectedDateDay}-active`);
    const modeId = fid("monthly-mode");
    const dateDayId = fid("monthly-date-day");
    const positionId = fid("monthly-relative-position");
    const weekdayId = fid("monthly-relative-weekday");
    const combinationId = fid("monthly-relative-combination");
    const dateDayEnablement = enablement.monthlyDateDays[selectedDateDay - 1] ?? DISABLED_SLOTS;
    const relativeSlotEnablement =
      enablement.monthlyRelative[monthlyRelativeEnablementKey(relativePosition, relativeWeekday)] ?? DISABLED_SLOTS;
    return (
      <section className="schedule-section" aria-labelledby={fid("monthly-heading")}>
        <h3 className="schedule-section-title" id={fid("monthly-heading")}>
          Monthly settings
        </h3>
        <div className="schedule-inline-row">
          <label className="schedule-inline-label" htmlFor={frequencyId}>
            Every
          </label>
          <input
            id={frequencyId}
            className="field-input schedule-frequency-input"
            type="text"
            inputMode="numeric"
            autoComplete="off"
            spellCheck={false}
            value={attempts.monthly}
            aria-invalid={frequencyError !== null ? true : undefined}
            aria-describedby={frequencyError !== null ? frequencyErrorId : undefined}
            onChange={(event) => changeFrequencyText("monthly", event.currentTarget.value)}
          />
          <span className="schedule-inline-label">months at</span>
          <TimeSelect
            id={fid("monthly-default-time")}
            value={draft.monthlyDefaultTime}
            includeEmpty={false}
            disabled={!enablement.monthlyDefaultTimeEnabled}
            ariaLabel="Monthly default time"
            onChange={(value) => changeDefaultTime("monthly", value)}
          />
        </div>
        <FieldError id={frequencyErrorId} message={frequencyError} />
        <div className="schedule-inline-row">
          <label className="schedule-inline-label" htmlFor={modeId}>
            Mode
          </label>
          <select
            id={modeId}
            className="field-input field-select schedule-mode-select"
            value={dateBased ? "date" : "relative"}
            onChange={(event) => changeMonthlyMode(event.currentTarget.value === "date")}
          >
            <option value="date">Date Based</option>
            <option value="relative">Relative</option>
          </select>
          {dateBased ? (
            <>
              <label className="schedule-inline-label" htmlFor={dateDayId}>
                Day
              </label>
              <select
                id={dateDayId}
                className="field-input field-select schedule-day-select"
                value={String(selectedDateDay)}
                onChange={(event) => setSelectedDateDay(Number(event.currentTarget.value))}
              >
                {Array.from({ length: 31 }, (_, index) => index + 1).map((day) => (
                  <option key={day} value={day}>
                    {draft.monthlyMonthDateBasedDates[day - 1] === true ? `${day} (active)` : day}
                  </option>
                ))}
              </select>
              <ToggleField
                id={dateToggleId}
                label={
                  <>
                    Active<span className="sr-only"> on day {selectedDateDay}</span>
                  </>
                }
                checked={draft.monthlyMonthDateBasedDates[selectedDateDay - 1] === true}
                error={fieldError(dateToggleId)}
                onChange={(value) =>
                  changeDayActive(dateToggleId, { kind: "monthlyDate", day: selectedDateDay }, value)
                }
              />
            </>
          ) : (
            <>
              <label className="schedule-inline-label" htmlFor={positionId}>
                Position
              </label>
              <select
                id={positionId}
                className="field-input field-select schedule-position-select"
                value={relativePosition}
                onChange={(event) => setRelativePosition(event.currentTarget.value as DayPositionName)}
              >
                {DAY_POSITION_NAMES.map((position) => (
                  <option key={position} value={position}>
                    {DAY_POSITION_LABELS[position]}
                  </option>
                ))}
              </select>
              <label className="schedule-inline-label" htmlFor={weekdayId}>
                Weekday
              </label>
              <select
                id={weekdayId}
                className="field-input field-select schedule-weekday-select"
                value={relativeWeekday}
                onChange={(event) => setRelativeWeekday(event.currentTarget.value as WeekdayName)}
              >
                {WEEKDAYS_MONDAY_FIRST.map((weekday) => (
                  <option key={weekday} value={weekday}>
                    {weekday}
                  </option>
                ))}
              </select>
              <ToggleField
                id={relativeToggleId}
                label={
                  <>
                    Active<span className="sr-only"> for {combinationLabel(relativePosition, relativeWeekday)}</span>
                  </>
                }
                checked={relativeActive}
                error={fieldError(relativeToggleId)}
                onChange={(value) =>
                  changeDayActive(
                    relativeToggleId,
                    { kind: "monthlyRelative", position: relativePosition, weekday: relativeWeekday },
                    value,
                  )
                }
              />
              <label className="schedule-inline-label" htmlFor={combinationId}>
                Existing combinations
              </label>
              <select
                id={combinationId}
                className="field-input field-select schedule-combination-select"
                value={currentCombinationIndex >= 0 ? String(currentCombinationIndex) : ""}
                disabled={combinations.length === 0}
                onChange={(event) => {
                  const combination = combinations[Number(event.currentTarget.value)];
                  if (combination === undefined) return;
                  setRelativePosition(combination.dayPosition);
                  setRelativeWeekday(combination.dayOfWeek);
                }}
              >
                {combinations.length === 0 ? (
                  <option value="">No combinations</option>
                ) : currentCombinationIndex < 0 ? (
                  <option value="">New combination</option>
                ) : null}
                {combinations.map((combination, index) => (
                  <option key={`${monthlyRelativeEnablementKey(combination.dayPosition, combination.dayOfWeek)}-${index}`} value={String(index)}>
                    {combinationLabel(combination.dayPosition, combination.dayOfWeek)}
                  </option>
                ))}
              </select>
            </>
          )}
        </div>
        <FieldError id={fid("monthly-active-error")} message={validationError("monthly.active")} />
        {!dateBased && combinations.length === 0 ? (
          <p className="field-hint">
            No relative day combinations yet. Choose a position and weekday, then turn on Active to add one.
          </p>
        ) : null}
        <div className="schedule-toggle-row">
          <ToggleField
            id={fid("monthly-advanced")}
            label="Advanced schedule"
            checked={draft.monthlyHasAdvancedSchedule}
            onChange={(value) => changeAdvanced("monthly", value)}
          />
        </div>
        <p className="field-hint">Up to 3 publish times for the selected day or combination.</p>
        {dateBased ? (
          <SlotTriple
            idPrefix={fid(`monthly-date-${selectedDateDay}`)}
            legend={`Day ${selectedDateDay}`}
            slots={draft.monthlyMonthDateBasedDayTimes[String(selectedDateDay - 1)]}
            enablement={dateDayEnablement}
            errorForSlot={(slot) => fieldError(`${fid(`monthly-date-${selectedDateDay}`)}-time${slot}`)}
            extraDescribedByForSlot={(slot) =>
              validationError(`monthly.time${slot}`) !== null ? monthlyTimeErrorId(slot) : undefined
            }
            onChange={(slot, value) => changeMonthlyDateSlot(selectedDateDay, slot, value)}
          />
        ) : combinations.length > 0 ? (
          <SlotTriple
            idPrefix={fid(`monthly-relative-${relativePosition}-${relativeWeekday}`)}
            legend={combinationLabel(relativePosition, relativeWeekday)}
            slots={monthlyRelativeSlotsOf(draft, relativePosition, relativeWeekday)}
            enablement={relativeSlotEnablement}
            errorForSlot={(slot) =>
              fieldError(`${fid(`monthly-relative-${relativePosition}-${relativeWeekday}`)}-time${slot}`)
            }
            extraDescribedByForSlot={(slot) =>
              validationError(`monthly.time${slot}`) !== null ? monthlyTimeErrorId(slot) : undefined
            }
            onChange={(slot, value) =>
              changeMonthlyRelativeSlot(relativePosition, relativeWeekday, slot, value)
            }
          />
        ) : null}
        <div className="schedule-error-list">
          {([1, 2, 3] as const).map((slot) => (
            <FieldError key={slot} id={monthlyTimeErrorId(slot)} message={validationError(`monthly.time${slot}`)} />
          ))}
        </div>
      </section>
    );
  }

  /** Errors from sections that are not on screen: without this, Accept could
   * be disabled with no visible reason (all sections are validated, C#-like). */
  function renderHiddenProblems() {
    const problems: { section: ScheduleFrequency; message: string }[] = [];
    const push = (section: ScheduleFrequency, message: string): void => {
      if (!problems.some((problem) => problem.section === section && problem.message === message)) {
        problems.push({ section, message });
      }
    };
    for (const [key, message] of Object.entries(errors)) {
      const section = sectionOfErrorKey(key);
      if (section !== draft.scheduleFrequency) push(section, message);
    }
    (["daily", "weekly", "monthly"] as const).forEach((kind) => {
      const message = attemptErrors[kind];
      if (message !== null && kind !== activeKind) push(KIND_SECTION[kind], message);
    });
    if (problems.length === 0) return null;
    return (
      <section className="schedule-error-summary" aria-labelledby={fid("hidden-problems-heading")}>
        <h3 className="schedule-error-summary-title" id={fid("hidden-problems-heading")}>
          Other sections block Accept
        </h3>
        <ul>
          {problems.map((problem, index) => (
            <li key={`${problem.section}-${index}`}>
              <strong>{FREQUENCY_LABELS[problem.section]}:</strong> {problem.message}
            </li>
          ))}
        </ul>
        <p className="field-hint">Switch frequency to fix them.</p>
      </section>
    );
  }

  return (
    <dialog
      ref={dialogRef}
      className="dialog dialog-wide schedule-editor-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        // A save in flight cannot be cancelled halfway: closing now would
        // land the ack/error on a closed dialog.
        if (savePendingRef.current) return;
        onCancel();
      }}
    >
      <h2 className="dialog-title" id={titleId}>
        Publish at schedule
      </h2>
      <div className="dialog-body schedule-editor-body">
        {renderFrequency()}
        {draft.scheduleFrequency === "SpecificDate" ? renderSpecific() : null}
        {draft.scheduleFrequency === "Daily" ? renderDaily() : null}
        {draft.scheduleFrequency === "Weekly" ? renderWeekly() : null}
        {draft.scheduleFrequency === "Monthly" ? renderMonthly() : null}
        {renderHiddenProblems()}
      </div>
      {/* Stable live region: rendered empty from the start so a later save
          error is announced instead of depending on alert insertion. */}
      <div role="alert">
        {saveError !== null ? <p className="field-error schedule-save-error">{saveError}</p> : null}
      </div>
      <div className="dialog-actions">
        <button
          type="button"
          className="btn btn-primary"
          disabled={!canAccept || savePending}
          aria-busy={savePending || undefined}
          onClick={() => void accept()}
        >
          {savePending ? "Saving…" : "Accept"}
        </button>
        <button type="button" className="btn btn-secondary" disabled={savePending} onClick={onCancel}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
