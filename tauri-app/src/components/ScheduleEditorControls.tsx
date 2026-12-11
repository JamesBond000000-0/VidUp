import type { ReactNode } from "react";

import { QUARTER_HOURS } from "../logic";
import type { ScheduleSlotEnablement } from "../logic";
import type { ScheduleSlots } from "../types";

/**
 * The quarter-hour option a stored slot string maps to, or `""` when it is
 * not an exact quarter-hour value (off-quarter legacy values, or a stored
 * value carrying seconds). Exact matching mirrors the C# getter, which looks
 * the TimeSpan up in the quarter-hour list: `"10:15:30"` finds no match and
 * renders blank, while the draft keeps the original string untouched.
 */
export function quarterDisplayValue(value: string | null | undefined): string {
  if (value === null || value === undefined) return "";
  const hhmm = value.slice(0, 5);
  if (!QUARTER_HOURS.includes(hhmm)) return "";
  if (value.length !== 5 && value.slice(5) !== ":00") return "";
  return hhmm;
}

export interface FieldErrorProps {
  id: string;
  message?: string | null;
}

/**
 * Inline field error. Not `role="alert"`: it is tied to its control through
 * `aria-describedby`, which is the announcement channel for field-specific
 * validation.
 */
export function FieldError({ id, message }: FieldErrorProps) {
  if (message === null || message === undefined || message === "") return null;
  return (
    <p className="field-error" id={id}>
      {message}
    </p>
  );
}

export interface TimeSelectProps {
  id: string;
  value: string | null | undefined;
  /** Slots 2/3 offer the empty (`null`) option; slot 1, defaults and the
   * specific time do not. */
  includeEmpty: boolean;
  disabled?: boolean;
  ariaLabel?: string;
  onChange: (value: string | null) => void;
  error?: string | null;
  /** Extra error text this control should also be described by (used for the
   * monthly slot errors, which are collapsed across days/combinations). */
  extraDescribedBy?: string;
}

/**
 * Quarter-hour select (96 values, or 97 with a leading empty option).
 * Controlled by the draft: an off-quarter stored value renders the disabled
 * "Custom time" placeholder while the draft string is preserved, and a
 * disabled select still shows its draft value.
 */
export function TimeSelect({
  id,
  value,
  includeEmpty,
  disabled = false,
  ariaLabel,
  onChange,
  error = null,
  extraDescribedBy,
}: TimeSelectProps) {
  const display = quarterDisplayValue(value);
  const hasStoredValue = value !== null && value !== undefined && value !== "";
  const errorId = `${id}-error`;
  const describedBy =
    [error !== null ? errorId : null, extraDescribedBy ?? null]
      .filter((part): part is string => part !== null)
      .join(" ") || undefined;
  return (
    <>
      <select
        id={id}
        className="field-input field-select schedule-time-select"
        value={display}
        disabled={disabled}
        aria-label={ariaLabel}
        aria-invalid={error !== null ? true : undefined}
        aria-describedby={describedBy}
        onChange={(event) => {
          const next = event.currentTarget.value;
          onChange(next === "" ? null : next);
        }}
      >
        {display === "" ? (
          hasStoredValue ? (
            <option value="" disabled>
              Custom time
            </option>
          ) : includeEmpty ? (
            <option value="">None</option>
          ) : (
            <option value="" disabled>
              Not set
            </option>
          )
        ) : includeEmpty ? (
          <option value="">None</option>
        ) : null}
        {QUARTER_HOURS.map((option) => (
          <option key={option} value={option}>
            {option}
          </option>
        ))}
      </select>
      <FieldError id={errorId} message={error} />
    </>
  );
}

export interface ToggleFieldProps {
  id: string;
  label: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  error?: string | null;
  ariaLabel?: string;
  className?: string;
}

/** Checkbox + label + optional field error (native checkbox keeps the
 * checked state visible while disabled). */
export function ToggleField({
  id,
  label,
  checked,
  disabled = false,
  onChange,
  error = null,
  ariaLabel,
  className,
}: ToggleFieldProps) {
  const errorId = `${id}-error`;
  return (
    <div className={className === undefined ? "schedule-toggle-field" : `schedule-toggle-field ${className}`}>
      <label className="toggle" htmlFor={id}>
        <input
          id={id}
          type="checkbox"
          checked={checked}
          disabled={disabled}
          aria-label={ariaLabel}
          aria-invalid={error !== null ? true : undefined}
          aria-describedby={error !== null ? errorId : undefined}
          onChange={(event) => onChange(event.currentTarget.checked)}
        />
        <span>{label}</span>
      </label>
      <FieldError id={errorId} message={error} />
    </div>
  );
}

export interface SlotTripleProps {
  idPrefix: string;
  legend: string;
  slots: ScheduleSlots | undefined;
  enablement: ScheduleSlotEnablement;
  errorForSlot: (slot: 1 | 2 | 3) => string | null;
  extraDescribedByForSlot?: (slot: 1 | 2 | 3) => string | undefined;
  onChange: (slot: 0 | 1 | 2, value: string | null) => void;
}

/**
 * One day/combination's three advanced time slots (C# `*Time1/2/3` column):
 * time 1 from the 96-value list, times 2/3 from the 97-value list, each
 * disabled per `computeEnablement` while still showing its draft value.
 */
export function SlotTriple({
  idPrefix,
  legend,
  slots,
  enablement,
  errorForSlot,
  extraDescribedByForSlot,
  onChange,
}: SlotTripleProps) {
  return (
    <fieldset className="schedule-slot-column">
      <legend>{legend}</legend>
      {([0, 1, 2] as const).map((slot) => (
        <TimeSelect
          key={slot}
          id={`${idPrefix}-time${slot + 1}`}
          value={slots?.[slot] ?? null}
          includeEmpty={slot > 0}
          disabled={slot === 0 ? !enablement.time1 : slot === 1 ? !enablement.time2 : !enablement.time3}
          ariaLabel={`${legend} time ${slot + 1}`}
          error={errorForSlot((slot + 1) as 1 | 2 | 3)}
          extraDescribedBy={extraDescribedByForSlot?.((slot + 1) as 1 | 2 | 3)}
          onChange={(value) => onChange(slot, value)}
        />
      ))}
    </fieldset>
  );
}
