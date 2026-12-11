import { useEffect, useId, useRef, useState } from "react";

import * as api from "../api";
import { errorMessage, swatchTextTone } from "../logic";
import type { AccountFilter } from "../logic";
import type { ScheduleDayView, ScheduleEntryView, ScheduleOverviewView } from "../types";

export interface ScheduleOverviewDialogProps {
  open: boolean;
  /** Status-bar account filter; read once when the dialog opens. */
  accountFilter: AccountFilter;
  onClose: () => void;
}

/** Monday-first column labels; the short form is visual, the full name is
 * what a screen reader gets (the table header text is otherwise an
 * abbreviation). */
const WEEKDAY_LABELS = [
  { short: "Mon", full: "Monday" },
  { short: "Tue", full: "Tuesday" },
  { short: "Wed", full: "Wednesday" },
  { short: "Thu", full: "Thursday" },
  { short: "Fri", full: "Friday" },
  { short: "Sat", full: "Saturday" },
  { short: "Sun", full: "Sunday" },
] as const;

function toneClass(color: string): string {
  return `schedule-chip schedule-chip-${swatchTextTone(color)}`;
}

/**
 * One publish event. The visible text is the time; the template identity
 * rides along as screen-reader text plus a mouse tooltip, so the chip
 * color is never the only carrier of meaning (paired with the legend).
 */
function EntryChip({ entry }: { entry: ScheduleEntryView }) {
  return (
    <span
      className={toneClass(entry.color)}
      style={{ backgroundColor: entry.color }}
      title={`${entry.time} — ${entry.template_name}`}
    >
      <span className="tabular-nums">{entry.time}</span>
      <span className="sr-only"> {entry.template_name}</span>
    </span>
  );
}

/**
 * One cell: the day number (C# `DayInfo`, `-` for filler cells) plus the
 * day's chips. An in-month day with no events keeps the C# single `-`
 * chip; a filler cell shows only the `-` day number.
 */
function DayCell({ day }: { day: ScheduleDayView }) {
  return (
    <td className={day.day === null ? "schedule-day schedule-day-filler" : "schedule-day"}>
      <span className="schedule-day-number tabular-nums">{day.day ?? "-"}</span>
      {day.entries.length > 0 ? (
        <span className="schedule-day-entries">
          {day.entries.map((entry, index) => (
            <EntryChip key={`${entry.time}-${entry.template_name}-${index}`} entry={entry} />
          ))}
        </span>
      ) : day.day !== null ? (
        <span className="schedule-day-entries">
          <span className="schedule-chip schedule-chip-empty">-</span>
        </span>
      ) : null}
    </td>
  );
}

/**
 * The month grid exactly as the DTO delivers it (Monday-first, always
 * 7 cells per week; Rust owns all date math) and the template legend in
 * palette order.
 */
function ScheduleCalendar({ overview }: { overview: ScheduleOverviewView }) {
  const baseId = useId();
  return (
    <div className="schedule-overview">
      {/* Narrow windows can squeeze 7 columns below the chip width; the
          region stays keyboard-scrollable when it overflows. */}
      <div className="schedule-scroll" role="region" aria-label="Monthly schedule calendar" tabIndex={0}>
        <table className="schedule-table">
          <thead>
            <tr>
              {WEEKDAY_LABELS.map(({ short, full }) => (
                <th key={short} scope="col">
                  <span aria-hidden="true">{short}</span>
                  <span className="sr-only">{full}</span>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {overview.weeks.map((week, weekIndex) => (
              <tr key={weekIndex}>
                {week.days.map((day, dayIndex) => (
                  <DayCell key={dayIndex} day={day} />
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <section className="schedule-legend" aria-labelledby={`${baseId}-legend`}>
        <h3 className="schedule-legend-title" id={`${baseId}-legend`}>
          Templates
        </h3>
        {overview.legend.length > 0 ? (
          <ul className="schedule-legend-list">
            {overview.legend.map((row, index) => (
              <li
                key={`${row.template_name}-${index}`}
                className={toneClass(row.color)}
                style={{ backgroundColor: row.color }}
              >
                {row.template_name}
              </li>
            ))}
          </ul>
        ) : (
          <p className="schedule-legend-empty">No scheduled templates this month.</p>
        )}
      </section>
    </div>
  );
}

/**
 * Schedule Overview (C# `DisplayScheduleControl`): this month's publish
 * calendar for the schedule-enabled templates, projected server-side by
 * `get_schedule_overview`. The status-bar account filter is passed at
 * open time (`null` = All); each open fetches fresh. Native `<dialog>`:
 * Escape closes via `onCancel`, focus starts on Close and returns to the
 * ribbon trigger when the dialog closes. A failed fetch shows an error
 * and keeps Close available rather than presenting an empty calendar as
 * success.
 */
export function ScheduleOverviewDialog({ open, accountFilter, onClose }: ScheduleOverviewDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  // Monotonic request id: a response is applied only while it is still the
  // newest request, so closing or reopening discards stale results.
  const requestRef = useRef(0);
  const titleId = useId();
  const [loading, setLoading] = useState(false);
  const [overview, setOverview] = useState<ScheduleOverviewView | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (!open) {
      if (dialog.open) dialog.close();
      requestRef.current += 1; // invalidate in-flight responses
      return;
    }
    if (!dialog.open) dialog.showModal();
    closeRef.current?.focus();
    const request = ++requestRef.current;
    setLoading(true);
    setOverview(null);
    setError(null);
    void api
      .getScheduleOverview(accountFilter)
      .then((view) => {
        if (requestRef.current !== request) return;
        setOverview(view);
      })
      .catch((reason: unknown) => {
        if (requestRef.current !== request) return;
        setError(errorMessage(reason));
      })
      .finally(() => {
        if (requestRef.current === request) setLoading(false);
      });
    // accountFilter is deliberately read at open time only: changing the
    // filter while the dialog is open does not refetch; the next open
    // picks the new value up.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  return (
    <dialog
      ref={dialogRef}
      className="dialog dialog-wide schedule-overview-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <h2 className="dialog-title" id={titleId}>
        {overview?.month_label ?? "Schedule overview"}
      </h2>
      <div className="dialog-body schedule-overview-body">
        {loading ? (
          <p className="schedule-status" role="status">
            Loading schedule…
          </p>
        ) : null}
        {error !== null ? (
          <p className="field-error" role="alert">
            Schedule could not be loaded. {error}
          </p>
        ) : null}
        {overview !== null ? <ScheduleCalendar overview={overview} /> : null}
      </div>
      <div className="dialog-actions">
        <button ref={closeRef} type="button" className="btn btn-primary" onClick={onClose}>
          Close
        </button>
      </div>
    </dialog>
  );
}
