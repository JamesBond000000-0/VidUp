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
  PlaylistView,
  PostUploadAction,
  StatusInformationView,
  TemplateView,
  UploadOverlay,
  UploadStatsDto,
  UploadTemplateAttribute,
  UploadView,
  UplStatus,
  Uuid,
  Visibility,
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
