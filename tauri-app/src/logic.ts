// Pure helpers shared by shell components. No React, no Tauri.
//! Mirrors C# `Upload.TagsCharacterCount`, `MainWindowViewModel`
//! clamp + rendering, `UploadRibbonViewModel` filters, VidUp
//! `UplStatus`/`PostUploadAction` display names, drawer confirm
//! rules, and `StatsView::idle` totals. Verification in this phase
//! is `tsc` + review (no frontend test framework; controller ruling).

import type {
  AccountView,
  AppStatus,
  BulkStatusFilter,
  BulkTemplateSelector,
  DayPosition,
  PlaylistView,
  PostUploadAction,
  Schedule,
  ScheduleSlots,
  StatusInformationView,
  TemplateView,
  UploadOverlay,
  UploadStatsDto,
  UploadTemplateAttribute,
  UploadView,
  UplStatus,
  Uuid,
  Visibility,
  Weekday,
} from "./types";

// ---------------------------------------------------------------------------
// Character counts (C# `Upload` + `YoutubeLimits`; domain `tags_character_count`)
// ---------------------------------------------------------------------------

/** C# `YoutubeLimits.TitleLimit`. */
export const TITLE_LIMIT = 100;
/** C# `YoutubeLimits.DescriptionLimit`. */
export const DESCRIPTION_LIMIT = 5000;
/** C# `YoutubeLimits.TagsLimit`. */
export const TAGS_LIMIT = 500;

/** C# `string.Length` = number of UTF-16 code units. */
export function utf16Length(value: string): number {
  return value.length; // JS strings are UTF-16; `.length` counts code units.
}

/**
 * `tags_character_count` (domain/upload.rs:88; C# `Upload.TagsCharacterCount`):
 * per tag, UTF-16 length plus 2 when the tag contains a space
 * (quotation marks added by YouTube); plus one comma per separator
 * when there is more than one tag. Exactly mirrors the Rust rule.
 */
export function tagsCharacterCount(tags: string[]): number {
  let length = 0;
  for (const tag of tags) {
    length += utf16Length(tag);
    if (tag.includes(" ")) length += 2;
  }
  if (tags.length > 1) length += tags.length - 1;
  return length;
}

/** C# `TagsAsString` split: raw comma-separated input -> tag list. */
export function parseTagsRaw(raw: string): string[] {
  return raw.split(",");
}

/** Tag count for raw comma-separated input. */
export function tagsCharacterCountFromRaw(raw: string): number {
  return tagsCharacterCount(parseTagsRaw(raw));
}

// ---------------------------------------------------------------------------
// Max upload kbps clamp (MainWindowViewModel + commands::clamp_max_upload_kbps)
// ---------------------------------------------------------------------------

/**
 * C# `MaxUploadInKiloBytesPerSecond` / Rust `clamp_max_upload_kbps`
 * mirror. `kbps * 1024`; result 0 (unlimited) when
 * `kbps*1024 < 32768` or `kbps*1024 < networkPackageSizeInBytes / 2`.
 * Saturating; session-only. Returns applied bytes-per-second.
 */
export function clampMaxUploadKbps(kbps: number, networkPackageSizeInBytes: number): number {
  const k = Number.isFinite(kbps) ? Math.max(0, Math.floor(kbps)) : 0;
  // saturating multiply
  const newUploadInBytesPerSecond = Math.min(Number.MAX_SAFE_INTEGER, k * 1024);
  const halfPackageSize = Math.max(
    0,
    Math.floor((Number.isFinite(networkPackageSizeInBytes) ? networkPackageSizeInBytes : 0) / 2),
  );
  if (newUploadInBytesPerSecond < 32_768 || newUploadInBytesPerSecond < halfPackageSize) {
    return 0;
  }
  return newUploadInBytesPerSecond;
}

/**
 * Parse the kbps input. C# `long.TryParse` with
 * `AllowLeadingWhite | AllowTrailingWhite | AllowThousands`;
 * invalid input -> 0; negative values later clamp to 0; fractions
 * are rejected. Returns a non-negative safe integer.
 */
export function parseKbpsInput(raw: string): number {
  const trimmed = raw.trim();
  if (trimmed === "") return 0;
  // AllowThousands separators (",") in valid 3-digit groups, or plain
  // digits; reject any other non-digit. (C# `TryParse` also validates
  // group placement; a lax strip would accept "1,0,0".)
  if (!/^[+-]?(\d+|\d{1,3}(,\d{3})+)$/.test(trimmed)) return 0;
  const cleaned = trimmed.replace(/,/g, "");
  const value = Number(cleaned);
  if (!Number.isSafeInteger(value)) return 0;
  return Math.max(0, value); // clamp_mirror: negative later clamps to 0 anyway
}

/** Kilobytes-per-second rendering of an applied bytes-per-second value. */
export function kbpsFromAppliedBytesPerSecond(applied: number): number {
  return applied > 0 ? applied / 1024 : 0;
}

// ---------------------------------------------------------------------------
// Number + duration rendering (C# `N0`, `Xh Ym Zs`, `{n}%`)
// ---------------------------------------------------------------------------

/** C# `int.ToString("N0")` (thousands separators, invariant comma). */
export function formatThousands(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Math.trunc(value);
  const negative = rounded < 0;
  const digits = Math.abs(rounded).toString();
  let out = "";
  for (let index = 0; index < digits.length; index++) {
    if (index > 0 && (digits.length - index) % 3 === 0) out += ",";
    out += digits[index];
  }
  return negative ? `-${out}` : out;
}

/** `"n/a"`. */
export const NA = "n/a";

/** C# duration rendering: `{(int)TotalHours}h {Minutes}m {Seconds}s`. */
export function formatDuration(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds)) return NA;
  const totalSeconds = Math.max(0, Math.floor(seconds));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const secs = totalSeconds % 60;
  return `${hours}h ${minutes}m ${secs}s`;
}

export function formatPercent(value: number): string {
  if (!Number.isFinite(value)) return NA;
  return `${Math.round(value)}%`;
}

export function formatTotalPercent(ratio: number): string {
  if (!Number.isFinite(ratio)) return NA;
  // `UploadStatsDto.total_progress_percentage` is a ratio 0..1
  // (`youtube/stats.rs::progress_of`; C# feeds it to the taskbar
  // progress value the same way), NOT a 0..100 percentage. Render
  // with one decimal after scaling.
  const clamped = Math.max(0, Math.min(1, ratio));
  return `${(clamped * 100).toFixed(1)}%`;
}

// ---------------------------------------------------------------------------
// Stats (StatsView + MainWindowViewModel + youtube::stats ports)
// ---------------------------------------------------------------------------

/** `Constants.ByteMegaByteFactor`. */
export const BYTE_MEGA_BYTE_FACTOR = 1024 * 1024;

export interface StatsDisplay {
  total_progress_percentage: string;
  current_file_percent: string;
  current_file_time_left: string;
  current_file_mb_left: string;
  current_upload_speed_in_kilo_bytes_per_second: string;
  total_time_left: string;
  total_mb_left: string;
}

export const IDLE_STATS_EXCEPT_TOTALS: Omit<StatsDisplay, "total_mb_left"> = {
  total_progress_percentage: "0.0%",
  current_file_percent: NA,
  current_file_time_left: NA,
  current_file_mb_left: NA,
  current_upload_speed_in_kilo_bytes_per_second: NA,
  total_time_left: NA,
};

interface StatView {
  status: UplStatus;
  file_length: number;
  bytes_sent: number;
  is_authenticated: boolean;
  file_exists: boolean;
}

function uploadStatViews(uploads: UploadView[], accounts: AccountView[]): StatView[] {
  const authByAccount = new Map(accounts.map((account) => [account.guid, account.is_authenticated]));
  return uploads.map((upload) => ({
    status: upload.status,
    file_length: upload.file_length,
    bytes_sent: upload.bytes_sent,
    is_authenticated: authByAccount.get(upload.youtube_account_id) ?? false,
    file_exists: upload.file_exists,
  }));
}

/** Port of `get_remaining_bytes_of_files_to_upload`. */
export function remainingBytesOfFilesToUpload(views: StatView[]): number {
  return views
    .filter((view) =>
      (view.status === "ReadyForUpload" || view.status === "Uploading") &&
      (view.is_authenticated || view.status === "Uploading"))
    .map((view) => (view.status === "ReadyForUpload" ? view.file_length : view.file_length - view.bytes_sent))
    .reduce((sum, value) => sum + value, 0);
}

/** Port of `get_remaining_bytes_of_files_to_upload_including_resumable`. */
export function remainingBytesOfFilesToUploadIncludingResumable(views: StatView[]): number {
  return views
    .filter((view) =>
      (view.status === "ReadyForUpload" ||
        view.status === "Uploading" ||
        view.status === "Stopped" ||
        view.status === "Failed") &&
      (view.is_authenticated || view.status === "Uploading") &&
      view.file_exists)
    .map((view) => (view.status === "ReadyForUpload" ? view.file_length : view.file_length - view.bytes_sent))
    .reduce((sum, value) => sum + value, 0);
}

/** `StatsView::idle` totals; `resume_uploads` picks the inclusive variant. */
export function idleStats(
  uploads: UploadView[],
  accounts: AccountView[],
  resumeUploads: boolean,
): StatsDisplay {
  const views = uploadStatViews(uploads, accounts);
  const remainingBytes = resumeUploads
    ? remainingBytesOfFilesToUploadIncludingResumable(views)
    : remainingBytesOfFilesToUpload(views);
  const remainingMb = Math.trunc(remainingBytes / BYTE_MEGA_BYTE_FACTOR);
  return {
    ...IDLE_STATS_EXCEPT_TOTALS,
    total_mb_left: formatThousands(remainingMb),
  };
}

/** Render a `upload:stats-updated` payload like `MainWindowViewModel`. */
export function runningStats(stats: UploadStatsDto): StatsDisplay {
  return {
    total_progress_percentage: formatTotalPercent(stats.total_progress_percentage),
    current_file_percent: formatPercent(stats.current_file_percent),
    current_file_time_left: formatDuration(stats.current_file_time_left),
    current_file_mb_left: formatThousands(stats.current_file_mb_left),
    current_upload_speed_in_kilo_bytes_per_second: formatThousands(stats.current_speed_in_kilo_bytes_per_second),
    total_time_left: formatDuration(stats.total_time_left),
    total_mb_left: formatThousands(stats.total_mb_left),
  };
}

// ---------------------------------------------------------------------------
// Account-scoped filtering + dummy All/None + add-files fallback
// ---------------------------------------------------------------------------

export type AccountFilter = Uuid | null; // `null` = C# dummy `All`

export function filterByAccount<T>(items: T[], getAccountId: (item: T) => Uuid, filter: AccountFilter): T[] {
  if (filter === null) return items;
  return items.filter((item) => getAccountId(item) === filter);
}

export function filterUploadsByAccount(uploads: UploadView[], filter: AccountFilter): UploadView[] {
  return filterByAccount(uploads, (upload) => upload.youtube_account_id, filter);
}

export function filterTemplatesByAccount(templates: TemplateView[], filter: AccountFilter): TemplateView[] {
  return filterByAccount(templates, (template) => template.youtube_account_id, filter);
}

export function filterPlaylistsByAccount(playlists: PlaylistView[], filter: AccountFilter): PlaylistView[] {
  return filterByAccount(playlists, (playlist) => playlist.account_id, filter);
}

/** Real (non-dummy) templates for `filter`, sorted alphabetically. */
export function availableTemplates(templates: TemplateView[], filter: AccountFilter): TemplateView[] {
  return filterTemplatesByAccount(templates, filter)
    .slice()
    .sort((left, right) => left.name.localeCompare(right.name));
}

/**
 * C# `AddFiles` fallback account: the selected real account, or -
 * when the filter is dummy `All` (or no filtering) - the first
 * non-dummy account (`getFirstNotAllAccount()`). `null` filter =
 * `All`. `null` return = no real account exists.
 */
export function resolveFallbackAccountId(accounts: AccountView[], filter: AccountFilter): Uuid | null {
  if (filter !== null && accounts.some((account) => account.guid === filter)) return filter;
  return accounts[0]?.guid ?? null;
}

// ---------------------------------------------------------------------------
// Template image file-name collision (C#
// `StringIsNullOrNotFileExistsCollapsedConverter` :56-75 approximation)
// ---------------------------------------------------------------------------

/**
 * File name part of a Windows path, handling both `\` and `/`
 * separators (the picker returns `\` paths). Trailing separators are
 * ignored so a folder-like value yields its last real segment.
 */
export function fileNameOfPath(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const separator = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  return separator >= 0 ? trimmed.slice(separator + 1) : trimmed;
}

/**
 * Whether `chosenPath`'s file name collides (case-insensitively, as on
 * Windows) with the file name of any existing template's
 * `image_file_path`. Frontend stand-in for the C# converter's
 * filesystem check: the file will be renamed when copied into VidUp's
 * template images folder. No filesystem access from the frontend.
 */
export function imageFileNameCollides(templates: TemplateView[], chosenPath: string | null): boolean {
  if (chosenPath === null || chosenPath === "") return false;
  const chosenName = fileNameOfPath(chosenPath).toLowerCase();
  if (chosenName === "") return false;
  return templates.some(
    (template) =>
      template.image_file_path !== null &&
      template.image_file_path !== "" &&
      fileNameOfPath(template.image_file_path).toLowerCase() === chosenName,
  );
}

// ---------------------------------------------------------------------------
// Display names (C# `DescriptionAttribute`s + `UplStatusStringValuesConverter`)
// ---------------------------------------------------------------------------

export const UPLOAD_STATUSES: UplStatus[] = [
  "ReadyForUpload",
  "Paused",
  "Uploading",
  "Stopped",
  "Finished",
  "Failed",
];

export const UPL_STATUS_LABELS: Record<UplStatus, string> = {
  ReadyForUpload: "Ready for Upload",
  Paused: "Paused",
  Uploading: "Uploading",
  Stopped: "Upload Stopped",
  Finished: "Upload Finished",
  Failed: "Upload Failed",
};

export function uploadStatusLabel(status: UplStatus): string {
  return UPL_STATUS_LABELS[status];
}

/** `"All"` + per-status options for `StatusesInclAll`. */
export const BULK_STATUS_FILTER_OPTIONS: { value: BulkStatusFilter; label: string }[] = [
  { value: null, label: "All" },
  ...UPLOAD_STATUSES.map((status) => ({ value: status, label: uploadStatusLabel(status) })),
];

export function bulkStatusFilterLabel(status: BulkStatusFilter): string {
  return status === null ? "All" : uploadStatusLabel(status);
}

export const RESET_TO_UPLOAD_STATUSES: UplStatus[] = ["ReadyForUpload", "Paused", "Stopped"];

export const RESET_WITH_UPLOAD_STATUSES_OPTIONS: { value: BulkStatusFilter; label: string }[] =
  BULK_STATUS_FILTER_OPTIONS; // C# `StatusesInclAll`

export const UPLOAD_TEMPLATE_ATTRIBUTES: UploadTemplateAttribute[] = [
  "All",
  "Title",
  "Description",
  "Tags",
  "Visibility",
  "VideoLanguage",
  "DescriptionLanguage",
  "PublishAt",
  "Playlist",
  "Category",
];

export const UPLOAD_TEMPLATE_ATTRIBUTE_LABELS: Record<UploadTemplateAttribute, string> = {
  All: "All",
  Title: "Title",
  Description: "Description",
  Tags: "Tags",
  Visibility: "Visibility",
  VideoLanguage: "Video Language",
  DescriptionLanguage: "Description Language",
  PublishAt: "Publish At",
  Playlist: "Playlist",
  Category: "Category",
};

export function uploadTemplateAttributeLabel(attribute: UploadTemplateAttribute): string {
  return UPLOAD_TEMPLATE_ATTRIBUTE_LABELS[attribute];
}

export const VISIBILITIES: Visibility[] = ["Public", "Unlisted", "Private"];

/** C# `[Description]` on `Visibility`. */
export const VISIBILITY_LABELS: Record<Visibility, string> = {
  Public: "Public",
  Unlisted: "Not Listed",
  Private: "Private",
};

export function visibilityLabel(visibility: Visibility): string {
  return VISIBILITY_LABELS[visibility];
}

export const POST_UPLOAD_ACTIONS: PostUploadAction[] = [
  "None",
  "FlashTaskbar",
  "Close",
  "SleepMode",
  "Hibernate",
  "Shutdown",
];

/** C# `[Description]` on `PostUploadAction`. */
export const POST_UPLOAD_ACTION_LABELS: Record<PostUploadAction, string> = {
  None: "None",
  FlashTaskbar: "Taskbar Notification",
  Close: "Close VidUp",
  SleepMode: "Sleep Mode",
  Hibernate: "Hibernate",
  Shutdown: "Shutdown System",
};

export function postUploadActionLabel(action: PostUploadAction): string {
  return POST_UPLOAD_ACTION_LABELS[action];
}

// ---------------------------------------------------------------------------
// AdvancedDrawer template selection + confirm rules (C# `UploadRibbonViewModel`)
// ---------------------------------------------------------------------------

/** Value encoding for `<select>`: `All` / `None` / `Guid` + id. */
export type TemplateSelectionValue = "All" | "None" | `Guid:${Uuid}`;

export function encodeTemplateSelector(selector: BulkTemplateSelector): TemplateSelectionValue {
  if (selector === "All") return "All";
  if (selector === "None") return "None";
  return `Guid:${selector.Guid}`;
}

export function decodeTemplateSelector(value: string): BulkTemplateSelector {
  if (value === "All") return "All";
  if (value === "None") return "None";
  if (value.startsWith("Guid:")) return { Guid: value.slice("Guid:".length) };
  return "All";
}

export function templateSelectorName(templates: TemplateView[], selector: BulkTemplateSelector): string {
  if (selector === "All") return "All";
  if (selector === "None") return "None";
  return templates.find((template) => template.guid === selector.Guid)?.name ?? "All";
}

/** Confirm rule `deleteside`: confirm unless status == Finished and status != All. */
export function deleteSideNeedsConfirm(status: BulkStatusFilter): boolean {
  return status === null || status !== "Finished";
}

export function confirmDeleteMessage(templates: TemplateView[], selector: BulkTemplateSelector, status: BulkStatusFilter): string {
  const templateName = templateSelectorName(templates, selector);
  const statusText = bulkStatusFilterLabel(status);
  return `Do you really want to remove all uploads with template = '${templateName}' and status = '${statusText}'?`;
}

export function confirmResetStatusMessage(
  templates: TemplateView[],
  selector: BulkTemplateSelector,
  withStatus: BulkStatusFilter,
  toStatus: UplStatus,
): string {
  const templateName = templateSelectorName(templates, selector);
  const withText = bulkStatusFilterLabel(withStatus);
  const toText = uploadStatusLabel(toStatus);
  return (
    `Do you really want to reset all uploads with template = '${templateName}' and status = '${withText}' ` +
    `to status '${toText}'? Ready for Upload will restart begun uploads.`
  );
}

export function confirmResetAttributeMessage(
  templates: TemplateView[],
  selector: BulkTemplateSelector,
  attribute: UploadTemplateAttribute,
): string {
  const templateName = templateSelectorName(templates, selector);
  const attributeText = uploadTemplateAttributeLabel(attribute);
  return `Do you really want to reset attributes to template value with attribute = '${attributeText}' on all uploads with template = '${templateName}' ?`;
}

// ---------------------------------------------------------------------------
// App status rendering
// ---------------------------------------------------------------------------

/**
 * Display label for the shell app status. Internal states follow the
 * controller ruling (`idle`/`running`/`stopped`/`result` driven by
 * `upload:session-started`/`upload:session-finished`); the C# app
 * (`Definitions/AppStatus.cs`) only displays `Idle`/`Uploading`, so
 * `running` renders as "Uploading" and the terminal `result` state
 * renders as "Idle" (the session result kind is shown next to it).
 */
export const APP_STATUS_LABELS: Record<AppStatus, string> = {
  idle: "Idle",
  running: "Uploading",
  stopped: "Stopped",
  result: "Idle",
};

export function appStatusLabel(status: AppStatus): string {
  return APP_STATUS_LABELS[status];
}

// ---------------------------------------------------------------------------
// Upload card helpers (Task 7; C# `UploadViewModel` + `YoutubeLimits`)
// ---------------------------------------------------------------------------

/** C# `YoutubeLimits.FileSizeLimit` (125 GiB; `domain/upload.rs::FILE_SIZE_LIMIT`). */
export const FILE_SIZE_LIMIT = 125 * 1024 * 1024 * 1024;

/** C# `YoutubeInvalidCharsRule` message for the card text fields. */
export const YOUTUBE_INVALID_CHARS_MESSAGE = "Characters < and > not allowed.";

/** C# `YoutubeInvalidCharsRule`: `<` and `>` are rejected on card text fields. */
export function hasYoutubeInvalidChars(value: string): boolean {
  return value.includes("<") || value.includes(">");
}

/**
 * Client mirror of C# `Upload.VerifyForUpload()` (title, description,
 * tags, file size) for the card's Reset State enable rule. The command
 * re-verifies authoritatively.
 */
export function canVerifyUpload(upload: UploadView): boolean {
  if (utf16Length(upload.title) > TITLE_LIMIT) return false;
  if (upload.description !== null && utf16Length(upload.description) > DESCRIPTION_LIMIT) return false;
  if (upload.tags_character_count > TAGS_LIMIT) return false;
  if (upload.file_length > FILE_SIZE_LIMIT) return false;
  return true;
}

export type UploadStatusColorKind = "success" | "warning" | "muted";

/**
 * C# `UploadViewModel.UploadStatusColor`: Finished/Uploading green,
 * ReadyForUpload amber, Failed/Stopped amber only while the resume
 * toggle is on, Paused neutral.
 */
export function uploadStatusColorKind(status: UplStatus, resumeUploads: boolean): UploadStatusColorKind {
  switch (status) {
    case "Finished":
    case "Uploading":
      return "success";
    case "ReadyForUpload":
      return "warning";
    case "Failed":
    case "Stopped":
      return resumeUploads ? "warning" : "muted";
    case "Paused":
      return "muted";
  }
}

/** C# `UploadedTotalInfo`: `{bytesSent/1MB:N0} / {fileLength/1MB:N0} MB`. */
export function formatUploadedTotal(bytesSent: number, fileLength: number): string {
  const toMb = (value: number) => formatThousands(Math.trunc(value / BYTE_MEGA_BYTE_FACTOR));
  return `${toMb(bytesSent)} / ${toMb(fileLength)} MB`;
}

/** Latest status information entry (the domain appends, so the last is newest). */
export function latestStatusInformation(upload: UploadView): StatusInformationView | null {
  return upload.status_information.length > 0
    ? upload.status_information[upload.status_information.length - 1]
    : null;
}

/** `StatusInformationToStringConverter` single-entry form with date/time + code. */
export function statusInformationText(info: StatusInformationView): string {
  const code = info.code ? ` (${info.code})` : "";
  return `${formatNaiveDateTime(info.date_time)} ${info.message}${code}`;
}

const DATE_TIME_FORMAT = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "numeric",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

/** Display a wire `NaiveDateTime` (`YYYY-MM-DDTHH:MM:SS`) like C# `DateTime.ToString("g")`. */
export function formatNaiveDateTime(value: string): string {
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return value;
  return DATE_TIME_FORMAT.format(parsed);
}

/** Date (`YYYY-MM-DD`) part of a wire `NaiveDateTime`. */
export function naiveDateTimeDate(value: string): string {
  return value.slice(0, 10);
}

/** Time (`HH:MM`) part of a wire `NaiveDateTime`. */
export function naiveDateTimeTime(value: string): string {
  return value.slice(11, 16);
}

/** Quarter-hour times offered by the publish-at time combo (`QuarterHoursSource`). */
export const QUARTER_HOUR_VALUES: string[] = Array.from({ length: 96 }, (_, index) => {
  const hours = Math.floor(index / 4);
  const minutes = (index % 4) * 15;
  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}`;
});

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

/**
 * C# `Upload.ResetPublishAt` value: now truncated to the minute, plus
 * 24 hours, rounded up to the next quarter hour. Computed on wall-clock
 * fields with UTC arithmetic so DST never shifts the result (the wire
 * value is a naive local timestamp).
 */
export function resetPublishAtValue(now: Date): string {
  const base = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours(), now.getMinutes());
  const shifted = new Date(base + 24 * 60 * 60 * 1000);
  const remainder = shifted.getUTCMinutes() % 15;
  const rounded = new Date(
    Date.UTC(
      shifted.getUTCFullYear(),
      shifted.getUTCMonth(),
      shifted.getUTCDate(),
      shifted.getUTCHours(),
      remainder === 0 ? shifted.getUTCMinutes() : shifted.getUTCMinutes() + (15 - remainder),
    ),
  );
  return (
    `${rounded.getUTCFullYear()}-${pad2(rounded.getUTCMonth() + 1)}-${pad2(rounded.getUTCDate())}` +
    `T${pad2(rounded.getUTCHours())}:${pad2(rounded.getUTCMinutes())}:00`
  );
}

/** Normalize an invoke rejection to a display string. */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}

// ---------------------------------------------------------------------------
// YouTube status information (import + create playlist dialogs)
// ---------------------------------------------------------------------------

const QUOTA_STATUS_MESSAGE =
  "VidUp's YouTube access is limited to a few requests per minute. Try again in one minute. Total daily requests are limited too; if the problem persists, API access may be closed for today (API quota exceeded). Try again after midnight Pacific time (UTC-8).";
const AUTH_API_STATUS_MESSAGE =
  "Authentication denied. If the error is permanent, maybe try re-signing in under Settings → YouTube Account.";

/**
 * Dialog text for a YouTube `StatusInformationView`: quota and auth
 * failures get actionable guidance, everything else keeps the
 * server's own message.
 */
export function youtubeStatusMessage(info: StatusInformationView): string {
  const type = info.status_information_type;
  if (type.includes("QuotaError")) return QUOTA_STATUS_MESSAGE;
  if (type.includes("AuthenticationApiResponseError")) return AUTH_API_STATUS_MESSAGE;
  if (type.includes("AuthenticationError")) return `Authentication failed: ${info.message}. (${info.code})`;
  return info.message;
}

// ---------------------------------------------------------------------------
// Upload list reorder (Task 7; C# `UploadList.Reorder` under a filter)
// ---------------------------------------------------------------------------

/**
 * Fills the visible slots of the full list with a reordered visible
 * sequence, leaving hidden (account-filtered-out) items at their exact
 * positions. Returns the full permutation `reorder_uploads` requires.
 */
export function mapVisibleIntoFull(fullOrder: Uuid[], visibleIds: Uuid[], nextVisible: Uuid[]): Uuid[] {
  if (visibleIds.length !== nextVisible.length) return fullOrder;
  const visibleSet = new Set(visibleIds);
  let index = 0;
  const mapped = fullOrder.map((guid) => (visibleSet.has(guid) ? nextVisible[index++] : guid));
  return index === nextVisible.length ? mapped : fullOrder;
}

/**
 * Drag permutation: C# `UploadList.Reorder` semantics (insert before
 * the target; dropping downwards lands one slot above the target).
 */
export function dragPermutation(fullOrder: Uuid[], visibleIds: Uuid[], dragged: Uuid, target: Uuid): Uuid[] {
  const from = visibleIds.indexOf(dragged);
  const targetIndex = visibleIds.indexOf(target);
  if (from < 0 || targetIndex < 0 || from === targetIndex) return fullOrder;
  const nextVisible = visibleIds.filter((guid) => guid !== dragged);
  const insertAt = from < targetIndex ? targetIndex - 1 : targetIndex;
  nextVisible.splice(insertAt, 0, dragged);
  return mapVisibleIntoFull(fullOrder, visibleIds, nextVisible);
}

/** Adjacent swap for the keyboard Move Up/Down alternative. */
export function movePermutation(fullOrder: Uuid[], visibleIds: Uuid[], guid: Uuid, delta: number): Uuid[] {
  const from = visibleIds.indexOf(guid);
  const to = from + delta;
  if (from < 0 || to < 0 || to >= visibleIds.length) return fullOrder;
  const nextVisible = visibleIds.slice();
  nextVisible.splice(from, 1);
  nextVisible.splice(to, 0, guid);
  return mapVisibleIntoFull(fullOrder, visibleIds, nextVisible);
}

// ---------------------------------------------------------------------------
// Debounced card drafts + per-upload overlays (Task 7 fix round 1)
// ---------------------------------------------------------------------------

/**
 * Draft-vs-server reconciliation for a debounced card field: adopt the
 * server value when the draft is untouched (`draft === lastServer`),
 * already equal, or equal to the value last committed (the server may
 * normalize it, e.g. a blank title becomes the file-name stem). A draft
 * that diverged mid-typing is never overwritten.
 */
export function shouldAdoptServerValue(
  draft: string,
  lastServer: string,
  serverValue: string,
  lastCommitted: string | null,
): boolean {
  const settled = lastCommitted !== null && draft === lastCommitted;
  return draft === lastServer || draft === serverValue || settled;
}

/**
 * Remove the status field from an event overlay. `upload:finished`
 * carries no outcome, so the status it would otherwise assert must be
 * dropped; the bytes-sent figure and the resumable-session lock remain.
 */
export function withoutStatusOverlay(overlay: UploadOverlay): UploadOverlay {
  if (overlay.status === undefined) return overlay;
  const rest = { ...overlay };
  delete rest.status;
  return rest;
}

// ---------------------------------------------------------------------------
// Schedule overview chip text (arbitrary server swatch colors)
// ---------------------------------------------------------------------------

/** Text color to paint on a swatch: `default` = the theme text color. */
export type SwatchTextTone = "black" | "white" | "default";

/**
 * WCAG 2 relative luminance of an `#RRGGBB` color, or `null` when the
 * string is not that exact shape. The server sends uppercase hex
 * (`commands.rs schedule_overview_color_hex`), but any case is accepted.
 */
export function relativeLuminance(hex: string): number | null {
  const match = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match) return null;
  const channel = (offset: number) => {
    const value = parseInt(match[1].slice(offset, offset + 2), 16) / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
}

/**
 * Legible text tone for a chip painted with an arbitrary server color.
 * Contrast against black equals contrast against white at
 * `L = sqrt(1.05 * 0.05) - 0.05 ≈ 0.179`; black text wins above that
 * luminance, white below, so either choice keeps at least ≈4.58:1
 * (WCAG AA text, 1.4.3). Unparsable colors fall back to the theme text
 * color (`default`) rather than guessing.
 */
export function swatchTextTone(background: string): SwatchTextTone {
  const luminance = relativeLuminance(background);
  if (luminance === null) return "default";
  return luminance > 0.179 ? "black" : "white";
}

// ---------------------------------------------------------------------------
// Publish-at schedule draft layer (Phase 5b Task 1; pure functions)
// ---------------------------------------------------------------------------
//
// TS mirror of the Rust editing setters in `domain/schedule.rs`
// (transcribed from the C# `Schedule.cs` setters): validate-before-mutate
// slot/day applications with the exact C# message strings, per-mode
// auto-fill asymmetries, dormant day-times preservation, `Schedule::new`
// defaults, and C# `Reset()` semantics. All datetimes are naive wire
// strings `"YYYY-MM-DDTHH:MM:SS"`; slot times are `"HH:mm:ss"` strings
// (a `"HH:mm"` input is normalized to `"HH:mm:00"` for storage).
// Golden coverage: `scripts/schedule-draft-assertions.mjs`.

/** Wire weekday name (`"Monday"` .. `"Sunday"`); alias of the `Weekday` wire type. */
export type WeekdayName = Weekday;
/** Wire day-position name (`"First"` .. `"LastMinus4"`); alias of `DayPosition`. */
export type DayPositionName = DayPosition;

/** Monday-first weekday order (the order of `weeklyDays` / `dailyDays`-style arrays). */
export const WEEKDAYS_MONDAY_FIRST: WeekdayName[] = [
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
  "Sunday",
];

/** All wire `DayPosition` names, in enum order. */
export const DAY_POSITION_NAMES: DayPositionName[] = [
  "First",
  "Second",
  "Third",
  "Fourth",
  "Fifth",
  "Last",
  "LastMinus1",
  "LastMinus2",
  "LastMinus3",
  "LastMinus4",
];

/**
 * The 96 quarter-hour `"HH:mm"` values. This is the Phase 5b name for the
 * existing `QUARTER_HOUR_VALUES` list (same array; existing consumers such
 * as `UploadCard` keep using that name).
 */
export const QUARTER_HOURS: string[] = QUARTER_HOUR_VALUES;

/** The 97 slot-2/3 values: leading empty (`null`) plus `QUARTER_HOURS`. */
export const QUARTER_HOURS_WITH_EMPTY: (string | null)[] = [null, ...QUARTER_HOUR_VALUES];

/** C# `OnlyIntGreaterZeroRule` message (frequency attempt-state validation). */
export const FREQUENCY_ATTEMPT_ERROR_MESSAGE = "Only numbers > 0 allowed.";

/** Target of a single advanced-slot edit. `monthlyDate.day` is 1-31 (wire key is `day - 1`). */
export type SlotTarget =
  | { kind: "daily"; dayIndex: 0 | 1 | 2; slot: 0 | 1 | 2 }
  | { kind: "weekly"; weekday: WeekdayName; slot: 0 | 1 | 2 }
  | { kind: "monthlyDate"; day: number; slot: 0 | 1 | 2 }
  | { kind: "monthlyRelative"; position: DayPositionName; weekday: WeekdayName; slot: 0 | 1 | 2 };

/** Target of a day/combination active toggle (Daily day 1, index 0, is always active and not a target). */
export type DayActiveTarget =
  | { kind: "daily"; dayIndex: 1 | 2 }
  | { kind: "weekly"; weekday: WeekdayName }
  | { kind: "monthlyDate"; day: number }
  | { kind: "monthlyRelative"; position: DayPositionName; weekday: WeekdayName };

/** Result of a validate-before-mutate apply: on error the returned draft is the unchanged input. */
export interface ScheduleApplyResult {
  draft: Schedule;
  error: string | null;
}

/** Result of whole-draft validation; error keys are documented on `validateScheduleDraft`. */
export interface ScheduleDraftValidation {
  valid: boolean;
  errors: Record<string, string>;
}

/** Per-slot enablement truth values for one day/combination (C# `*Time{1,2,3}Enabled`). */
export interface ScheduleSlotEnablement {
  time1: boolean;
  time2: boolean;
  time3: boolean;
}

/**
 * Enablement derived from the draft (C# `PublishAtScheduleViewModel`):
 * a default time is enabled iff its advanced schedule is off; a day2/day3
 * toggle iff Daily advanced is on; slots 1/2 iff advanced is on and the
 * day/combination is active; slot 3 additionally iff slot 2 is set.
 * `monthlyRelative` is keyed by `monthlyRelativeEnablementKey(...)` and
 * covers active combinations plus dormant day-times combinations.
 */
export interface Enablement {
  dailyDefaultTimeEnabled: boolean;
  weeklyDefaultTimeEnabled: boolean;
  monthlyDefaultTimeEnabled: boolean;
  dailyDay2ActiveEnabled: boolean;
  dailyDay3ActiveEnabled: boolean;
  /** Daily days 1-3 (array index 0-2). */
  dailyDays: ScheduleSlotEnablement[];
  /** Weekly weekdays by wire name. */
  weekly: Record<WeekdayName, ScheduleSlotEnablement>;
  /** Monthly date-based days 1-31 (array index 0 = day 1). */
  monthlyDateDays: ScheduleSlotEnablement[];
  /** Monthly-relative combinations by `monthlyRelativeEnablementKey`. */
  monthlyRelative: Record<string, ScheduleSlotEnablement>;
}

/** `Enablement.monthlyRelative` key for a combination: `"<position>|<weekday>"`. */
export function monthlyRelativeEnablementKey(position: DayPositionName, weekday: WeekdayName): string {
  return `${position}|${weekday}`;
}

const SCHEDULE_ZERO_TIME = "00:00:00";
const DOTNET_MIN_NAIVE = "0001-01-01T00:00:00";
const SPECIFIC_DATE_MESSAGE = "Specific date must be at least 24 hours in the future.";

function zeroSlot(): ScheduleSlots {
  return [SCHEDULE_ZERO_TIME, null, null];
}

/** Pad/truncate a raw slot array to a triple, preserving each stored string verbatim. */
function padSlots(slots: readonly (string | null)[] | undefined): ScheduleSlots {
  return [slots?.[0] ?? null, slots?.[1] ?? null, slots?.[2] ?? null];
}

function cloneSlotsMap(map: Record<string, ScheduleSlots>): Record<string, ScheduleSlots> {
  const out: Record<string, ScheduleSlots> = {};
  for (const [key, slots] of Object.entries(map)) {
    out[key] = padSlots(slots);
  }
  return out;
}

/**
 * Deep copy of a schedule draft, including dormant day-times entries and
 * the `null` vs `[]` monthly-relative distinction. Slot arrays are padded
 * to triples (mirroring the Rust deserializer); stored strings are kept
 * verbatim, so off-quarter legacy values survive until their slot is edited.
 */
export function cloneSchedule(s: Schedule): Schedule {
  return {
    scheduleFrequency: s.scheduleFrequency,
    ignoreUploadsBefore: s.ignoreUploadsBefore,
    startDate: s.startDate,
    uploadedUntil: s.uploadedUntil,
    specificDateDateTime: s.specificDateDateTime,
    dailyDayFrequency: s.dailyDayFrequency,
    dailyDefaultTime: s.dailyDefaultTime,
    dailyHasAdvancedSchedule: s.dailyHasAdvancedSchedule,
    dailyDays: [...s.dailyDays],
    dailyDayTimes: cloneSlotsMap(s.dailyDayTimes),
    weeklyWeekFrequency: s.weeklyWeekFrequency,
    weeklyDefaultTime: s.weeklyDefaultTime,
    weeklyDays: [...s.weeklyDays],
    weeklyHasAdvancedSchedule: s.weeklyHasAdvancedSchedule,
    weeklyDayTimes: cloneSlotsMap(s.weeklyDayTimes),
    monthlyMonthFrequency: s.monthlyMonthFrequency,
    monthlyDefaultTime: s.monthlyDefaultTime,
    monthlyMonthDateBased: s.monthlyMonthDateBased,
    monthlyMonthDateBasedDates: [...s.monthlyMonthDateBasedDates],
    monthlyMonthRelativeBasedCombinations: s.monthlyMonthRelativeBasedCombinations.map((c) => ({
      dayPosition: c.dayPosition,
      dayOfWeek: c.dayOfWeek,
    })),
    monthlyHasAdvancedSchedule: s.monthlyHasAdvancedSchedule,
    monthlyMonthDateBasedDayTimes: cloneSlotsMap(s.monthlyMonthDateBasedDayTimes),
    monthlyMonthRelativeBasedDayTimes:
      s.monthlyMonthRelativeBasedDayTimes === null
        ? null
        : s.monthlyMonthRelativeBasedDayTimes.map((entry) => ({
            Key: { dayPosition: entry.Key.dayPosition, dayOfWeek: entry.Key.dayOfWeek },
            Value: padSlots(entry.Value),
          })),
  };
}

// --- naive wire-datetime arithmetic (string fields, no Date/timezone) ---

interface NaiveParts {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
}

function parseNaive(value: string): NaiveParts | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(value);
  if (!match) return null;
  return {
    year: Number(match[1]),
    month: Number(match[2]),
    day: Number(match[3]),
    hour: Number(match[4]),
    minute: Number(match[5]),
    second: match[6] === undefined ? 0 : Number(match[6]),
  };
}

function formatNaive(parts: NaiveParts): string {
  const y = String(parts.year).padStart(4, "0");
  const mo = String(parts.month).padStart(2, "0");
  const d = String(parts.day).padStart(2, "0");
  return `${y}-${mo}-${d}T${pad2(parts.hour)}:${pad2(parts.minute)}:${pad2(parts.second)}`;
}

function isLeapYear(year: number): boolean {
  return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
}

function daysInMonth(year: number, month: number): number {
  if (month === 2) return isLeapYear(year) ? 29 : 28;
  return month === 4 || month === 6 || month === 9 || month === 11 ? 30 : 31;
}

/** The calendar day after the given date fields. */
function incrementDay(parts: { year: number; month: number; day: number }): { year: number; month: number; day: number } {
  let { year, month, day } = parts;
  day += 1;
  if (day > daysInMonth(year, month)) {
    day = 1;
    month += 1;
    if (month > 12) {
      month = 1;
      year += 1;
    }
  }
  return { year, month, day };
}

/** `now + 24h` on naive fields (same time of day, next calendar day). Assumes valid wire input. */
function plus24Hours(now: string): string {
  const parsed = parseNaive(now);
  if (!parsed) return now;
  return formatNaive({ ...parsed, ...incrementDay(parsed) });
}

/**
 * Rust `Schedule::new` specific default (`schedule.rs:341-343` +
 * `quarter_hour::rounded_to_next_quarter_hour`): `now + 1 day`, floored to
 * the quarter hour with seconds zeroed, plus 15 minutes when that floor is
 * before the input (so `10:15:00` stays but `10:15:37` rounds to `10:30`).
 * Note the existing `resetPublishAtValue(Date)` truncates seconds first, so
 * it agrees on the golden fixture but not on exact-quarter-with-seconds;
 * this string-field version is the exact Rust computation.
 */
function specificDefaultFromNow(now: string): string {
  const parsed = parseNaive(now);
  if (!parsed) return now;
  const base: NaiveParts = { ...parsed, ...incrementDay(parsed) };
  const floorTotalMinutes = Math.floor((base.hour * 60 + base.minute) / 15) * 15;
  const floor: NaiveParts = {
    ...base,
    hour: Math.floor(floorTotalMinutes / 60),
    minute: floorTotalMinutes % 60,
    second: 0,
  };
  if (base.minute % 15 === 0 && base.second === 0) return formatNaive(floor);
  let { year, month, day, hour, minute } = floor;
  minute += 15;
  if (minute >= 60) {
    minute -= 60;
    hour += 1;
    if (hour >= 24) {
      hour = 0;
      ({ year, month, day } = incrementDay({ year, month, day }));
    }
  }
  return formatNaive({ year, month, day, hour, minute, second: 0 });
}

/** Rust `Schedule::new(now)` defaults (specific = tomorrow rounded up to the quarter hour). */
export function defaultSchedule(now: string): Schedule {
  const parsed = parseNaive(now);
  const startDate = parsed ? formatNaive(parsed) : now;
  const monthlyDates = Array.from({ length: 31 }, () => false);
  monthlyDates[0] = true;
  const combination = { dayPosition: "First" as DayPositionName, dayOfWeek: "Monday" as WeekdayName };
  return {
    scheduleFrequency: "Daily",
    ignoreUploadsBefore: null,
    startDate,
    uploadedUntil: DOTNET_MIN_NAIVE,
    specificDateDateTime: specificDefaultFromNow(now),
    dailyDayFrequency: 1,
    dailyDefaultTime: SCHEDULE_ZERO_TIME,
    dailyHasAdvancedSchedule: false,
    dailyDays: [true, false, false],
    dailyDayTimes: { "0": zeroSlot() },
    weeklyWeekFrequency: 1,
    weeklyDefaultTime: SCHEDULE_ZERO_TIME,
    weeklyDays: [true, false, false, false, false, false, false],
    weeklyHasAdvancedSchedule: false,
    weeklyDayTimes: { Monday: zeroSlot() },
    monthlyMonthFrequency: 1,
    monthlyDefaultTime: SCHEDULE_ZERO_TIME,
    monthlyMonthDateBased: true,
    monthlyMonthDateBasedDates: monthlyDates,
    monthlyMonthRelativeBasedCombinations: [{ ...combination }],
    monthlyHasAdvancedSchedule: false,
    monthlyMonthDateBasedDayTimes: { "0": zeroSlot() },
    monthlyMonthRelativeBasedDayTimes: [{ Key: { ...combination }, Value: zeroSlot() }],
  };
}

/**
 * C# `Schedule.Reset()` (design §4.4): back to the defaults with
 * `startDate = now` and `specificDateDateTime` recomputed, but
 * `uploadedUntil` and `ignoreUploadsBefore` are preserved untouched.
 */
export function resetSchedule(s: Schedule, now: string): Schedule {
  const reset = defaultSchedule(now);
  reset.uploadedUntil = s.uploadedUntil;
  reset.ignoreUploadsBefore = s.ignoreUploadsBefore;
  return reset;
}

// --- slot rules: exact C# message strings (Rust `*_slot_messages`) ---

interface SlotMessages {
  slot0Unset: string;
  slot0SmallerThanSlot1: string;
  slot1UnsetIfSlot2Set: string;
  slot1Order: string;
  slot2NeedsSlot1: string;
  slot2GreaterThanSlot1: string;
}

function dailySlotMessages(dayIndex: number): SlotMessages {
  const day = dayIndex + 1;
  return {
    slot0Unset: `Day ${day} Time 1 must not be unset.`,
    slot0SmallerThanSlot1: `Day ${day} Time 1 must be smaller than Day ${day} Time 2.`,
    slot1UnsetIfSlot2Set: `Day ${day} Time 2 can't be unset if Day ${day} Time 3 has a value.`,
    slot1Order: `Day ${day} Time 2 must be greater than Day ${day} Time 1 and smaller than Day ${day} Time 3.`,
    slot2NeedsSlot1: `Day ${day} Time 3 can't be set if Day ${day} Time 2 has no value.`,
    slot2GreaterThanSlot1: `Day ${day} Time 3 must be greater than Day ${day} Time 2.`,
  };
}

function weeklySlotMessages(weekday: WeekdayName): SlotMessages {
  return {
    slot0Unset: "Weekly Time 1 must not be unset.",
    slot0SmallerThanSlot1: `${weekday} Time 1 must be smaller than ${weekday} Time 2.`,
    slot1UnsetIfSlot2Set: `${weekday} Time 2 can't be unset if ${weekday} Time 3 has a value.`,
    slot1Order: `${weekday} Time 2 must be greater than ${weekday} Time 1 and smaller than ${weekday} Time 3.`,
    slot2NeedsSlot1: `${weekday} Time 3 can't be set if ${weekday} Time 2 has no value.`,
    slot2GreaterThanSlot1: `${weekday} Time 3 must be greater than ${weekday} Time 2.`,
  };
}

function monthlySlotMessages(): SlotMessages {
  return {
    slot0Unset: "Monthly Time 1 must not be unset.",
    slot0SmallerThanSlot1: "Monthly Time 1 must be smaller than monthly Time 2.",
    slot1UnsetIfSlot2Set: "Monthly Time 2 can't be unset if Monthly Time 3 has a value.",
    slot1Order: "Monthly Time 2 must be greater than monthly Time 1 and smaller than monthly Time 3.",
    slot2NeedsSlot1: "Monthly Time 3 can't be set if Monthly Time 2 has no value.",
    slot2GreaterThanSlot1: "Monthly Time 3 must be greater than Monthly Time 2.",
  };
}

/** `"HH:mm"` -> `"HH:mm:00"`; anything else verbatim. Used for storage and comparisons only. */
function normalizeTimeString(time: string): string {
  return /^\d{2}:\d{2}$/.test(time) ? `${time}:00` : time;
}

function normalizedSlot(slots: ScheduleSlots, index: number): string | null {
  const value = slots[index];
  return value === null || value === undefined ? null : normalizeTimeString(value);
}

/**
 * Rust `validate_slot`: the shared slot rules, checked against the current
 * triple before any mutation. Comparisons against an unset neighbour do
 * not fire, except slot 3 requires slot 2 set. Returns the C# message or null.
 */
function validateSlotApply(
  slots: ScheduleSlots,
  slot: number,
  time: string | null,
  messages: SlotMessages,
): string | null {
  const slot0 = normalizedSlot(slots, 0);
  const slot1 = normalizedSlot(slots, 1);
  const slot2 = normalizedSlot(slots, 2);
  if (slot === 0) {
    if (time === null) return messages.slot0Unset;
    if (slot1 !== null && time >= slot1) return messages.slot0SmallerThanSlot1;
    return null;
  }
  if (slot === 1) {
    if (time === null) {
      return slot2 !== null ? messages.slot1UnsetIfSlot2Set : null;
    }
    if ((slot0 !== null && time <= slot0) || (slot2 !== null && time >= slot2)) return messages.slot1Order;
    return null;
  }
  // slot === 2
  if (time !== null) {
    if (slot1 === null) return messages.slot2NeedsSlot1;
    if (time <= slot1) return messages.slot2GreaterThanSlot1;
  }
  return null;
}

/**
 * First standalone triple violation for whole-draft validation, checked in
 * slot order (time1, then time2, then time3) so each entry yields at most
 * one error. Returns null when the triple satisfies the slot rules.
 */
function firstSlotViolation(
  slots: ScheduleSlots,
  messages: SlotMessages,
): { slot: 0 | 1 | 2; message: string } | null {
  const slot0 = normalizedSlot(slots, 0);
  const slot1 = normalizedSlot(slots, 1);
  const slot2 = normalizedSlot(slots, 2);
  if (slot0 === null) return { slot: 0, message: messages.slot0Unset };
  if (slot1 !== null && slot0 >= slot1) return { slot: 0, message: messages.slot0SmallerThanSlot1 };
  if (slot1 === null && slot2 !== null) return { slot: 1, message: messages.slot1UnsetIfSlot2Set };
  if (slot1 !== null && slot2 !== null && slot1 >= slot2) return { slot: 1, message: messages.slot1Order };
  if (slot2 !== null && slot1 !== null && slot2 <= slot1) return { slot: 2, message: messages.slot2GreaterThanSlot1 };
  return null;
}

function mondayFirstIndex(weekday: string): number {
  return WEEKDAYS_MONDAY_FIRST.indexOf(weekday as WeekdayName);
}

function isValidSlotIndex(slot: number): boolean {
  return Number.isInteger(slot) && slot >= 0 && slot <= 2;
}

function findRelativeEntryIndex(
  entries: Schedule["monthlyMonthRelativeBasedDayTimes"],
  position: DayPositionName,
  weekday: WeekdayName,
): number {
  if (entries === null) return -1;
  for (let i = entries.length - 1; i >= 0; i--) {
    if (entries[i].Key.dayPosition === position && entries[i].Key.dayOfWeek === weekday) return i;
  }
  return -1;
}

/** Rust `{:?}` Debug form used in the monthly-relative missing-entry message. */
function relativeCombinationDebug(position: DayPositionName, weekday: WeekdayName): string {
  return `MonthRelativeCombination { day_position: ${position}, day_of_week: ${weekday} }`;
}

/**
 * Validate-before-mutate slot edit mirroring the Rust `*_set_day_time`
 * setters: slot 0 creates a missing entry (monthly-relative: a dormant
 * entry, combinations unchanged); slots 1/2 require an existing entry.
 * On any rule violation the input draft is returned unchanged with the
 * exact C# message; on success a cloned draft with the edit applied
 * (auto-fill rules are those of the setters themselves — no other entry
 * is created) is returned.
 */
export function applySlotChange(draft: Schedule, target: SlotTarget, time: string | null): ScheduleApplyResult {
  const value = time === null ? null : normalizeTimeString(time);
  const fail = (error: string): ScheduleApplyResult => ({ draft, error });

  if (target.kind === "daily") {
    const dayIndex = target.dayIndex as number;
    if (!Number.isInteger(dayIndex) || dayIndex < 0 || dayIndex > 2) return fail("dayIndex must be between 0 and 2.");
    const slot = target.slot as number;
    if (!isValidSlotIndex(slot)) return fail("timeIndex must be between 0 and 2.");
    const key = String(dayIndex);
    const entry = draft.dailyDayTimes[key];
    if (slot > 0 && entry === undefined) return fail(`No daily day times found for day index ${dayIndex}.`);
    const error = validateSlotApply(padSlots(entry), slot, value, dailySlotMessages(dayIndex));
    if (error !== null) return fail(error);
    const next = cloneSchedule(draft);
    const triple = padSlots(next.dailyDayTimes[key]);
    triple[slot] = value;
    next.dailyDayTimes[key] = triple;
    return { draft: next, error: null };
  }

  if (target.kind === "weekly") {
    const slot = target.slot as number;
    if (!isValidSlotIndex(slot)) return fail("timeIndex must be between 0 and 2.");
    if (mondayFirstIndex(target.weekday) < 0) return fail("dayIndex must be between 0 and 6.");
    const entry = draft.weeklyDayTimes[target.weekday];
    if (slot > 0 && entry === undefined) return fail(`No weekly day times found for ${target.weekday}.`);
    const error = validateSlotApply(padSlots(entry), slot, value, weeklySlotMessages(target.weekday));
    if (error !== null) return fail(error);
    const next = cloneSchedule(draft);
    const triple = padSlots(next.weeklyDayTimes[target.weekday]);
    triple[slot] = value;
    next.weeklyDayTimes[target.weekday] = triple;
    return { draft: next, error: null };
  }

  if (target.kind === "monthlyDate") {
    const day = target.day as number;
    if (!Number.isInteger(day) || day < 1 || day > 31) return fail("dayIndex must be between 0 and 30.");
    const slot = target.slot as number;
    if (!isValidSlotIndex(slot)) return fail("timeIndex must be between 0 and 2.");
    const key = String(day - 1);
    const entry = draft.monthlyMonthDateBasedDayTimes[key];
    if (slot > 0 && entry === undefined) return fail(`No monthly day times found for day ${day}.`);
    const error = validateSlotApply(padSlots(entry), slot, value, monthlySlotMessages());
    if (error !== null) return fail(error);
    const next = cloneSchedule(draft);
    const triple = padSlots(next.monthlyMonthDateBasedDayTimes[key]);
    triple[slot] = value;
    next.monthlyMonthDateBasedDayTimes[key] = triple;
    return { draft: next, error: null };
  }

  // monthlyRelative
  const slot = target.slot as number;
  if (!isValidSlotIndex(slot)) return fail("timeIndex must be between 0 and 2.");
  if (!DAY_POSITION_NAMES.includes(target.position) || mondayFirstIndex(target.weekday) < 0) {
    return fail("Unexpected MonthRelativeCombination count.");
  }
  const foundIndex = findRelativeEntryIndex(draft.monthlyMonthRelativeBasedDayTimes, target.position, target.weekday);
  if (slot > 0 && foundIndex < 0) {
    return fail(`No monthly relative day times found for ${relativeCombinationDebug(target.position, target.weekday)}.`);
  }
  const current = foundIndex >= 0 ? padSlots(draft.monthlyMonthRelativeBasedDayTimes?.[foundIndex].Value) : padSlots(undefined);
  const error = validateSlotApply(current, slot, value, monthlySlotMessages());
  if (error !== null) return fail(error);
  const next = cloneSchedule(draft);
  if (next.monthlyMonthRelativeBasedDayTimes === null) next.monthlyMonthRelativeBasedDayTimes = [];
  const entries = next.monthlyMonthRelativeBasedDayTimes;
  if (foundIndex >= 0) {
    const triple = padSlots(entries[foundIndex].Value);
    triple[slot] = value;
    entries[foundIndex].Value = triple;
  } else {
    const triple: ScheduleSlots = [null, null, null];
    triple[slot] = value;
    entries.push({ Key: { dayPosition: target.position, dayOfWeek: target.weekday }, Value: triple });
  }
  return { draft: next, error: null };
}

function countActive(values: readonly boolean[]): number {
  return values.filter(Boolean).length;
}

/**
 * Validate-before-mutate day/combination active toggle mirroring the Rust
 * `*_set_day_active` setters, including the per-mode auto-fill asymmetries:
 * Daily fills a missing entry on activate (not gated on advanced); Weekly
 * fills a missing entry whenever advanced is on, even on deactivate;
 * Monthly (date and relative) fills only on activate with advanced on.
 * Deactivation never removes a day-times entry (dormant preservation);
 * the last active weekly/monthly day and the last relative combination
 * cannot be deactivated.
 */
export function applyDayActiveChange(draft: Schedule, target: DayActiveTarget, active: boolean): ScheduleApplyResult {
  const fail = (error: string): ScheduleApplyResult => ({ draft, error });

  if (target.kind === "daily") {
    const dayIndex = target.dayIndex as number;
    if (!Number.isInteger(dayIndex) || dayIndex < 1 || dayIndex > 2) return fail("dayIndex must be between 1 and 2.");
    if (active && dayIndex === 2 && !draft.dailyDays[1]) return fail("Day 3 can't be activated if day 2 isn't active.");
    if (!active && dayIndex === 1 && draft.dailyDays[2]) return fail("Day 2 can't be deactivated if day 3 is active.");
    const next = cloneSchedule(draft);
    if (active && next.dailyDayTimes[String(dayIndex)] === undefined) {
      next.dailyDayTimes[String(dayIndex)] = zeroSlot();
    }
    next.dailyDays[dayIndex] = active;
    return { draft: next, error: null };
  }

  if (target.kind === "weekly") {
    const dayIndex = mondayFirstIndex(target.weekday);
    if (dayIndex < 0) return fail("dayIndex must be between 0 and 6.");
    if (!active && countActive(draft.weeklyDays) < 2) {
      return fail(`${target.weekday} is the last active day and can't be disabled.`);
    }
    const next = cloneSchedule(draft);
    if (next.weeklyHasAdvancedSchedule && next.weeklyDayTimes[target.weekday] === undefined) {
      next.weeklyDayTimes[target.weekday] = zeroSlot();
    }
    next.weeklyDays[dayIndex] = active;
    return { draft: next, error: null };
  }

  if (target.kind === "monthlyDate") {
    const day = target.day as number;
    if (!Number.isInteger(day) || day < 1 || day > 31) return fail("dayIndex must be between 0 and 30.");
    const dayIndex = day - 1;
    if (!active && countActive(draft.monthlyMonthDateBasedDates) < 2) {
      return fail(`${day}. is the last active day and can't be disabled.`);
    }
    const next = cloneSchedule(draft);
    if (active && next.monthlyHasAdvancedSchedule && next.monthlyMonthDateBasedDayTimes[String(dayIndex)] === undefined) {
      next.monthlyMonthDateBasedDayTimes[String(dayIndex)] = zeroSlot();
    }
    next.monthlyMonthDateBasedDates[dayIndex] = active;
    return { draft: next, error: null };
  }

  // monthlyRelative
  if (!DAY_POSITION_NAMES.includes(target.position) || mondayFirstIndex(target.weekday) < 0) {
    return fail("Unexpected MonthRelativeCombination count.");
  }
  const combinations = draft.monthlyMonthRelativeBasedCombinations;
  if (!active && combinations.length < 2) return fail("Cannot remove last relative day position.");
  const count = combinations.filter(
    (c) => c.dayPosition === target.position && c.dayOfWeek === target.weekday,
  ).length;
  if (count > 1) return fail("Unexpected MonthRelativeCombination count.");
  const next = cloneSchedule(draft);
  if (active) {
    if (count < 1) {
      const dayTimesCount = (draft.monthlyMonthRelativeBasedDayTimes ?? []).filter(
        (e) => e.Key.dayPosition === target.position && e.Key.dayOfWeek === target.weekday,
      ).length;
      if (dayTimesCount > 1) return fail("Unexpected MonthRelativeCombination count.");
      next.monthlyMonthRelativeBasedCombinations.push({ dayPosition: target.position, dayOfWeek: target.weekday });
    }
    if (next.monthlyHasAdvancedSchedule) {
      if (next.monthlyMonthRelativeBasedDayTimes === null) next.monthlyMonthRelativeBasedDayTimes = [];
      const entries = next.monthlyMonthRelativeBasedDayTimes;
      if (!entries.some((e) => e.Key.dayPosition === target.position && e.Key.dayOfWeek === target.weekday)) {
        entries.push({ Key: { dayPosition: target.position, dayOfWeek: target.weekday }, Value: zeroSlot() });
      }
    }
  } else if (count > 0) {
    const position = combinations.findIndex(
      (c) => c.dayPosition === target.position && c.dayOfWeek === target.weekday,
    );
    next.monthlyMonthRelativeBasedCombinations.splice(position, 1);
    // Day-times entry intentionally kept (dormant).
  }
  return { draft: next, error: null };
}

// --- advanced-toggle / monthly-mode helpers (extra exports for the dialog) ---

function fillWeeklyMissingEntries(next: Schedule): void {
  WEEKDAYS_MONDAY_FIRST.forEach((weekday, index) => {
    if (next.weeklyDays[index] && next.weeklyDayTimes[weekday] === undefined) {
      next.weeklyDayTimes[weekday] = zeroSlot();
    }
  });
}

function fillMonthlyDateMissingEntries(next: Schedule): void {
  next.monthlyMonthDateBasedDates.forEach((activeDay, index) => {
    if (activeDay && next.monthlyMonthDateBasedDayTimes[String(index)] === undefined) {
      next.monthlyMonthDateBasedDayTimes[String(index)] = zeroSlot();
    }
  });
}

function fillMonthlyRelativeMissingEntries(next: Schedule): void {
  const combinations = next.monthlyMonthRelativeBasedCombinations;
  if (combinations.length === 0) return;
  if (next.monthlyMonthRelativeBasedDayTimes === null) next.monthlyMonthRelativeBasedDayTimes = [];
  const entries = next.monthlyMonthRelativeBasedDayTimes;
  for (const combination of combinations) {
    if (!entries.some((e) => e.Key.dayPosition === combination.dayPosition && e.Key.dayOfWeek === combination.dayOfWeek)) {
      entries.push({
        Key: { dayPosition: combination.dayPosition, dayOfWeek: combination.dayOfWeek },
        Value: zeroSlot(),
      });
    }
  }
}

/**
 * Advanced-schedule toggle mirroring the Rust `set_*_has_advanced_schedule`
 * setters: Daily is a plain toggle (no check-fill); Weekly fills missing
 * entries for active weekdays; Monthly fills for the currently selected
 * monthly mode. Extra export beyond the Task 1 brief, for the dialog's
 * advanced toggles.
 */
export function applyAdvancedScheduleChange(
  draft: Schedule,
  kind: "daily" | "weekly" | "monthly",
  advanced: boolean,
): Schedule {
  const next = cloneSchedule(draft);
  if (kind === "daily") {
    next.dailyHasAdvancedSchedule = advanced;
  } else if (kind === "weekly") {
    if (advanced) fillWeeklyMissingEntries(next);
    next.weeklyHasAdvancedSchedule = advanced;
  } else {
    if (advanced) {
      if (next.monthlyMonthDateBased) fillMonthlyDateMissingEntries(next);
      else fillMonthlyRelativeMissingEntries(next);
    }
    next.monthlyHasAdvancedSchedule = advanced;
  }
  return next;
}

/**
 * Monthly mode switch mirroring Rust `set_monthly_month_date_based`:
 * while an advanced schedule is active, missing entries for the new mode
 * are filled. Extra export beyond the Task 1 brief.
 */
export function applyMonthlyDateBasedChange(draft: Schedule, dateBased: boolean): Schedule {
  const next = cloneSchedule(draft);
  if (next.monthlyHasAdvancedSchedule) {
    if (dateBased) fillMonthlyDateMissingEntries(next);
    else fillMonthlyRelativeMissingEntries(next);
  }
  next.monthlyMonthDateBased = dateBased;
  return next;
}

/**
 * Day-times of one monthly-relative combination, or `undefined` when the
 * combination has no entry (dormant or never created). Uses the same
 * last-matching-entry lookup as the setters, so duplicate legacy keys render
 * the value the setters would edit. UI lookup helper added for the editor
 * dialog (Task 3).
 */
export function monthlyRelativeSlotsOf(
  s: Schedule,
  position: DayPositionName,
  weekday: WeekdayName,
): ScheduleSlots | undefined {
  const index = findRelativeEntryIndex(s.monthlyMonthRelativeBasedDayTimes, position, weekday);
  if (index < 0) return undefined;
  const entries = s.monthlyMonthRelativeBasedDayTimes;
  return entries === null ? undefined : entries[index].Value;
}

/**
 * Frequency textbox attempt state (design §4.1 two-layer model): the draft
 * only changes when this parses. Mirrors C# `OnlyIntGreaterZeroRule`
 * (`Int32.TryParse` — optional surrounding whitespace/sign, Int32 range —
 * and `> 0`); every failure yields `"Only numbers > 0 allowed."`.
 */
export function parseFrequencyAttempt(text: string): { value: number } | { error: string } {
  const trimmed = text.trim();
  if (!/^[+-]?\d+$/.test(trimmed)) return { error: FREQUENCY_ATTEMPT_ERROR_MESSAGE };
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value > 2147483647 || value < -2147483648 || value <= 0) {
    return { error: FREQUENCY_ATTEMPT_ERROR_MESSAGE };
  }
  return { value };
}

function isPositiveFrequency(value: number): boolean {
  return Number.isInteger(value) && value > 0;
}

/**
 * Whole-draft validation for ACCEPT gating. Error keys:
 * `"specific"` (24h rule, only when `touchedSpecific` is true),
 * `"daily.frequency"` / `"weekly.frequency"` / `"monthly.frequency"`,
 * `"daily.day2Active"` / `"daily.day3Active"` (daily pair rule; both keys
 * carry their directional setter messages when day 3 is active without
 * day 2), `"daily.day{d}.time{s}"` (d,s 1-based),
 * `"weekly.{Weekday}.time{s}"`, `"weekly.active"` (no active weekday),
 * `"monthly.active"` (zero active dates / zero relative combinations /
 * duplicate combination), and `"monthly.time{s}"` (both monthly modes,
 * first violation per slot). All day-times entries that exist are
 * validated in either monthly mode, including dormant ones; the
 * missing-entry rule (advanced+active day/combination with no entry,
 * reported as an unset time 1) applies only to the selected monthly mode,
 * mirroring the Rust/C# setters that fill only the selected mode.
 * Slot-triple precedence is
 * documented on `firstSlotViolation`. Map keys outside the editor ranges
 * (daily 0-2, monthly-date 0-30) are ignored here and left to the
 * server-side structural validation (Task 2).
 */
export function validateScheduleDraft(
  draft: Schedule,
  opts: { now: string; touchedSpecific?: boolean },
): ScheduleDraftValidation {
  const errors: Record<string, string> = {};

  if (opts.touchedSpecific && draft.specificDateDateTime < plus24Hours(opts.now)) {
    errors.specific = SPECIFIC_DATE_MESSAGE;
  }
  if (!isPositiveFrequency(draft.dailyDayFrequency)) errors["daily.frequency"] = FREQUENCY_ATTEMPT_ERROR_MESSAGE;
  if (!isPositiveFrequency(draft.weeklyWeekFrequency)) errors["weekly.frequency"] = FREQUENCY_ATTEMPT_ERROR_MESSAGE;
  if (!isPositiveFrequency(draft.monthlyMonthFrequency)) errors["monthly.frequency"] = FREQUENCY_ATTEMPT_ERROR_MESSAGE;

  if (draft.dailyDays[2] && !draft.dailyDays[1]) {
    errors["daily.day2Active"] = "Day 2 can't be deactivated if day 3 is active.";
    errors["daily.day3Active"] = "Day 3 can't be activated if day 2 isn't active.";
  }
  for (let dayIndex = 0; dayIndex < 3; dayIndex++) {
    const messages = dailySlotMessages(dayIndex);
    const entry = draft.dailyDayTimes[String(dayIndex)];
    if (entry !== undefined) {
      const violation = firstSlotViolation(padSlots(entry), messages);
      if (violation) errors[`daily.day${dayIndex + 1}.time${violation.slot + 1}`] = violation.message;
    } else if (draft.dailyHasAdvancedSchedule && draft.dailyDays[dayIndex]) {
      errors[`daily.day${dayIndex + 1}.time1`] = messages.slot0Unset;
    }
  }

  if (countActive(draft.weeklyDays) === 0) {
    errors["weekly.active"] = "No day of the week is active in this schedule.";
  }
  WEEKDAYS_MONDAY_FIRST.forEach((weekday, index) => {
    const messages = weeklySlotMessages(weekday);
    const entry = draft.weeklyDayTimes[weekday];
    if (entry !== undefined) {
      const violation = firstSlotViolation(padSlots(entry), messages);
      if (violation) errors[`weekly.${weekday}.time${violation.slot + 1}`] = violation.message;
    } else if (draft.weeklyHasAdvancedSchedule && draft.weeklyDays[index]) {
      errors[`weekly.${weekday}.time1`] = messages.slot0Unset;
    }
  });

  if (draft.monthlyMonthDateBased && countActive(draft.monthlyMonthDateBasedDates) === 0) {
    errors["monthly.active"] = "No day of the month is active in this schedule.";
  } else if (!draft.monthlyMonthDateBased && draft.monthlyMonthRelativeBasedCombinations.length === 0) {
    errors["monthly.active"] = "No month relative day combinations in this schedule.";
  }
  const seenCombinations = new Set<string>();
  for (const combination of draft.monthlyMonthRelativeBasedCombinations) {
    const key = monthlyRelativeEnablementKey(combination.dayPosition, combination.dayOfWeek);
    if (seenCombinations.has(key) && errors["monthly.active"] === undefined) {
      errors["monthly.active"] = "Unexpected MonthRelativeCombination count.";
    }
    seenCombinations.add(key);
  }

  const monthlyMessages = monthlySlotMessages();
  const addMonthlyViolation = (slots: ScheduleSlots): void => {
    const violation = firstSlotViolation(slots, monthlyMessages);
    if (violation) {
      const key = `monthly.time${violation.slot + 1}`;
      if (errors[key] === undefined) errors[key] = violation.message;
    }
  };
  for (let dayIndex = 0; dayIndex < 31; dayIndex++) {
    const entry = draft.monthlyMonthDateBasedDayTimes[String(dayIndex)];
    if (entry !== undefined) {
      addMonthlyViolation(padSlots(entry));
    } else if (
      draft.monthlyMonthDateBased &&
      draft.monthlyHasAdvancedSchedule &&
      draft.monthlyMonthDateBasedDates[dayIndex]
    ) {
      addMonthlyViolation([null, null, null]);
    }
  }
  for (const entry of draft.monthlyMonthRelativeBasedDayTimes ?? []) {
    addMonthlyViolation(padSlots(entry.Value));
  }
  if (draft.monthlyHasAdvancedSchedule && !draft.monthlyMonthDateBased) {
    for (const combination of draft.monthlyMonthRelativeBasedCombinations) {
      if (findRelativeEntryIndex(draft.monthlyMonthRelativeBasedDayTimes, combination.dayPosition, combination.dayOfWeek) < 0) {
        addMonthlyViolation([null, null, null]);
      }
    }
  }

  return { valid: Object.keys(errors).length === 0, errors };
}

/** Draft-derived enablement (see `Enablement`); mirrors the C# `*Enabled` properties. */
export function computeEnablement(draft: Schedule): Enablement {
  const slotEnablement = (
    advanced: boolean,
    active: boolean,
    entry: ScheduleSlots | undefined,
  ): ScheduleSlotEnablement => {
    const enabled = advanced && active;
    return {
      time1: enabled,
      time2: enabled,
      time3: enabled && entry !== undefined && padSlots(entry)[1] !== null,
    };
  };

  const weekly = {} as Record<WeekdayName, ScheduleSlotEnablement>;
  WEEKDAYS_MONDAY_FIRST.forEach((weekday, index) => {
    weekly[weekday] = slotEnablement(draft.weeklyHasAdvancedSchedule, draft.weeklyDays[index] === true, draft.weeklyDayTimes[weekday]);
  });

  const monthlyRelative: Record<string, ScheduleSlotEnablement> = {};
  const relativeEntry = (position: DayPositionName, weekday: WeekdayName): ScheduleSlots | undefined => {
    const index = findRelativeEntryIndex(draft.monthlyMonthRelativeBasedDayTimes, position, weekday);
    return index >= 0 ? draft.monthlyMonthRelativeBasedDayTimes?.[index].Value : undefined;
  };
  for (const combination of draft.monthlyMonthRelativeBasedCombinations) {
    monthlyRelative[monthlyRelativeEnablementKey(combination.dayPosition, combination.dayOfWeek)] = slotEnablement(
      draft.monthlyHasAdvancedSchedule,
      true,
      relativeEntry(combination.dayPosition, combination.dayOfWeek),
    );
  }
  for (const entry of draft.monthlyMonthRelativeBasedDayTimes ?? []) {
    const key = monthlyRelativeEnablementKey(entry.Key.dayPosition, entry.Key.dayOfWeek);
    if (monthlyRelative[key] === undefined) {
      monthlyRelative[key] = slotEnablement(draft.monthlyHasAdvancedSchedule, false, entry.Value);
    }
  }

  return {
    dailyDefaultTimeEnabled: !draft.dailyHasAdvancedSchedule,
    weeklyDefaultTimeEnabled: !draft.weeklyHasAdvancedSchedule,
    monthlyDefaultTimeEnabled: !draft.monthlyHasAdvancedSchedule,
    dailyDay2ActiveEnabled: draft.dailyHasAdvancedSchedule,
    dailyDay3ActiveEnabled: draft.dailyHasAdvancedSchedule,
    dailyDays: [0, 1, 2].map((dayIndex) =>
      slotEnablement(draft.dailyHasAdvancedSchedule, draft.dailyDays[dayIndex] === true, draft.dailyDayTimes[String(dayIndex)]),
    ),
    weekly,
    monthlyDateDays: Array.from({ length: 31 }, (_, dayIndex) =>
      slotEnablement(
        draft.monthlyHasAdvancedSchedule,
        draft.monthlyMonthDateBasedDates[dayIndex] === true,
        draft.monthlyMonthDateBasedDayTimes[String(dayIndex)],
      ),
    ),
    monthlyRelative,
  };
}
