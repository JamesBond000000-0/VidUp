import { useEffect, useRef, useState } from "react";
import { ListChecks } from "lucide-react";

import * as api from "../api";
import {
  POST_UPLOAD_ACTIONS,
  appStatusLabel,
  clampMaxUploadKbps,
  errorMessage,
  formatThousands,
  idleStats,
  kbpsFromAppliedBytesPerSecond,
  parseKbpsInput,
  postUploadActionLabel,
  runningStats,
  type AccountFilter,
  type StatsDisplay,
} from "../logic";
import type {
  AccountView,
  AppStatus,
  PostUploadAction,
  UploadStatsDto,
  UploadView,
  UploaderResultDto,
  Uuid,
} from "../types";

// ---------------------------------------------------------------------------
// Max upload kbps (500ms debounce; clamps mirrored from `clamp_max_upload_kbps`)
// ---------------------------------------------------------------------------

function MaxUploadKbpsField({ networkPackageSizeInBytes, onError }: { networkPackageSizeInBytes: number; onError: (message: string) => void }) {
  const [raw, setRaw] = useState("0");
  const timer = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    };
  }, []);

  const parsedKbps = parseKbpsInput(raw);
  const mirrorApplied = clampMaxUploadKbps(parsedKbps, networkPackageSizeInBytes);
  const mirrorKbps = kbpsFromAppliedBytesPerSecond(mirrorApplied);

  function schedule(next: string) {
    setRaw(next);
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      const kbps = parseKbpsInput(next);
      void api
        .setMaxUploadKbps(kbps)
        .catch((error: unknown) => onError(`Could not set maximum upload speed. ${errorMessage(error)}`));
    }, 500);
  }

  return (
    <div className="field field-inline max-kbps-field">
      <label className="field-label" htmlFor="max-upload-kbps">
        Max Upload <span className="field-unit">(kBytes/s)</span>
      </label>
      <input
        id="max-upload-kbps"
        className="field-input tabular-nums"
        type="text"
        inputMode="numeric"
        value={raw}
        onChange={(event) => schedule(event.currentTarget.value)}
        aria-describedby="max-upload-kbps-hint"
        title="Set maximum upload bandwidth in kByte/s. Minimum value is half of network package size down to 32, everything below is set to 0 which means no upload bandwidth limit."
        autoComplete="off"
      />
      <span className="field-hint" id="max-upload-kbps-hint">
        {mirrorKbps > 0 ? `Limit ${formatThousands(Math.round(mirrorKbps))} kBytes/s` : "No bandwidth limit"}
      </span>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Postpone post-upload-action process name (500ms debounce; persisted)
// ---------------------------------------------------------------------------

function PostponeProcessNameField({ value, onPersist, }: { value: string; onPersist: (name: string) => void }) {
  const [raw, setRaw] = useState(value);
  const timer = useRef<number | null>(null);
  const rawRef = useRef(value);
  const lastServerRef = useRef(value);
  const lastPersistedRef = useRef<string | null>(null);

  // Adopt external changes only when the draft is untouched or is
  // exactly what was last persisted; otherwise a slow persist
  // response would overwrite newer typing (Task 9).
  useEffect(() => {
    const current = rawRef.current;
    if (current === lastServerRef.current || current === lastPersistedRef.current) {
      lastPersistedRef.current = null;
      rawRef.current = value;
      setRaw(value);
    }
    lastServerRef.current = value;
  }, [value]);

  useEffect(() => {
    return () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    };
  }, []);

  function schedule(next: string) {
    rawRef.current = next;
    setRaw(next);
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      lastPersistedRef.current = next;
      onPersist(next);
    }, 500);
  }

  return (
    <div className="field field-inline postpone-field">
      <label className="field-label" htmlFor="postpone-process-name">
        Process name
      </label>
      <input
        id="postpone-process-name"
        className="field-input"
        type="text"
        value={raw}
        onChange={(event) => schedule(event.currentTarget.value)}
        autoComplete="off"
        title="Postpones post upload action until process doesn't exist/app of this process is closed. Check for process runs every 5 minutes."
      />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Status bar
// ---------------------------------------------------------------------------

const STAT_ITEMS: { key: keyof StatsDisplay; label: string }[] = [
  { key: "total_progress_percentage", label: "Total Progress" },
  { key: "current_file_percent", label: "Current File Progress" },
  { key: "current_file_time_left", label: "Current File Time Left" },
  { key: "current_file_mb_left", label: "Current File MB left" },
  { key: "current_upload_speed_in_kilo_bytes_per_second", label: "Current Upload Speed (kBytes/s)" },
  { key: "total_time_left", label: "Total Time Left" },
  { key: "total_mb_left", label: "Total MB Left" },
];

export interface StatusBarProps {
  appStatus: AppStatus;
  sessionResult: UploaderResultDto | null;
  accounts: AccountView[];
  accountFilter: AccountFilter;
  onAccountFilterChange: (value: AccountFilter) => void;
  postUploadAction: PostUploadAction;
  onPostUploadActionChange: (value: PostUploadAction) => void;
  postponePostUploadAction: boolean;
  onPostponePostUploadActionChange: (value: boolean) => void;
  /** Persisted `postpone_post_upload_action_process_name`. */
  postponeProcessName: string;
  onPostponeProcessNamePersist: (name: string) => void;
  /** Session uploads for idle totals. */
  uploads: UploadView[];
  resumeUploads: boolean;
  /** Live `upload:stats-updated` payload. */
  stats: UploadStatsDto | null;
  /** `network_package_size_in_bytes` from settings. */
  networkPackageSizeInBytes: number;
  onError: (message: string) => void;
  /**
   * `auto-setting-playlists-changed` indicator state; session-local.
   * `autoSettingPlaylists` is the running flag (active styling);
   * `autoSettingPlaylistsSuccess` is only the severity signal (error
   * styling when false and not running).
   */
  autoSettingPlaylists: boolean;
  autoSettingPlaylistsMessage: string;
  autoSettingPlaylistsSuccess: boolean;
}

/**
 * Status bar. C# `MainWindow.xaml` Grid.Row="2": App Status, account
 * filter (`All` + accounts; `null` = dummy `All`; also C# settings
 * account selection source), Post Upload Action (session-only;
 * rendered labels from C# `[Description]`; execution lands later),
 * Postpone toggle + persisted process name (session toggle only;
 * `postpone_post_upload_action_process_name` persisted), Max Upload
 * kbps (session-only; `set_max_upload_kbps`; 500ms debounce; clamps
 * mirrored), auto-setting-playlists indicator lives on PLAYLISTS.
 *
 * Seven stats items. `"n/a"` when idle except locally computed
 * `total_mb_left`; `upload:stats-updated` while running.
 */
export function StatusBar(props: StatusBarProps) {
  const running = props.appStatus === "running";
  const idle = idleStats(props.uploads, props.accounts, props.resumeUploads);
  const rendered: StatsDisplay = running && props.stats ? runningStats(props.stats) : idle;

  const accountOptions = props.accounts
    .slice()
    .sort((left, right) => left.name.localeCompare(right.name))
    .map((account: AccountView) => ({ value: account.guid, label: account.name }));

  return (
    <footer className="statusbar" aria-label="Status bar" data-drawer-background>
      <div className="statusbar-row statusbar-row-controls">
        <span className="status-item">
          <span className="status-label">App Status:</span>
          <span className="status-value tabular-nums" data-status={props.appStatus}>
            {appStatusLabel(props.appStatus)}
          </span>
          {props.appStatus === "result" && props.sessionResult ? (
            <span className="status-value status-result" title="upload:session-finished payload">
              {props.sessionResult.result}
              {props.sessionResult.upload_stopped ? " (stopped)" : ""}
            </span>
          ) : null}
        </span>

        <span className="status-sep" aria-hidden="true">
          |
        </span>

        <div className="field field-inline account-filter-field">
          <label className="field-label" htmlFor="account-filter">
            YT Account
          </label>
          <select
            id="account-filter"
            className="field-input field-select"
            value={props.accountFilter ?? ""}
            onChange={(event) => props.onAccountFilterChange(event.currentTarget.value === "" ? null : event.currentTarget.value as Uuid)}
            title="Filters view to selected account and is default account for operation without account context, e.g. creating new templates or getting playlists."
          >
            <option value="">All</option>
            {accountOptions.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </div>

        <span className="status-sep" aria-hidden="true">
          |
        </span>

        <div className="field field-inline">
          <label className="field-label" htmlFor="post-upload-action">
            Post Upload Action
          </label>
          <select
            id="post-upload-action"
            className="field-input field-select"
            value={props.postUploadAction}
            onChange={(event) => props.onPostUploadActionChange(event.currentTarget.value as PostUploadAction)}
            title="Action performed after all uploads are finished. Session-only in Phase 4."
          >
            {POST_UPLOAD_ACTIONS.map((action) => (
              <option key={action} value={action}>
                {postUploadActionLabel(action)}
              </option>
            ))}
          </select>
        </div>

        <span className="status-sep" aria-hidden="true">
          |
        </span>

        <label className="toggle">
          <input
            type="checkbox"
            checked={props.postponePostUploadAction}
            onChange={(event) => props.onPostponePostUploadActionChange(event.currentTarget.checked)}
          />
          <span>Postpone PUA on process</span>
        </label>

        <PostponeProcessNameField value={props.postponeProcessName} onPersist={props.onPostponeProcessNamePersist} />

        <span className="status-sep" aria-hidden="true">
          |
        </span>

        <MaxUploadKbpsField networkPackageSizeInBytes={props.networkPackageSizeInBytes} onError={props.onError} />

        {/* Keyboard-reachable (focus round 1): the indicator is a
            tab stop with the global focus ring, and the message
            reveals visibly on hover/focus (`.auto-set-indicator-text`)
            instead of living only in a mouse-hover `title`. */}
        <span
          role="img"
          tabIndex={0}
          className={
            props.autoSettingPlaylists
              ? "auto-set-indicator auto-set-indicator-active"
              : props.autoSettingPlaylistsSuccess
                ? "auto-set-indicator"
                : "auto-set-indicator auto-set-indicator-error"
          }
          aria-label={`Auto-setting playlists indicator: ${props.autoSettingPlaylistsMessage}`}
        >
          <ListChecks aria-hidden="true" strokeWidth={1.5} size={16} />
          <span className="auto-set-indicator-text" aria-hidden="true">
            {props.autoSettingPlaylistsMessage}
          </span>
        </span>
      </div>

      {/* No live region here: stats update continuously during a session
          and must not be re-announced on every tick. Values stay readable
          by ordinary navigation. */}
      <div className="statusbar-row statusbar-stats" aria-label="Upload statistics">
        {STAT_ITEMS.map((item) => (
          <span className="stat-item" key={item.key}>
            <span className="stat-label">{item.label}:</span>
            <span className="stat-value tabular-nums">{rendered[item.key]}</span>
          </span>
        ))}
      </div>
    </footer>
  );
}
