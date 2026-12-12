// Wire types mirroring `tauri-app/src-tauri/src/dto.rs` (and the
//! domain enums it re-exports). Field names are snake_case; enum
//! values are the serde member names. `NaiveDateTime` is an ISO-ish
//! local timestamp `"YYYY-MM-DDTHH:MM:SS"`; `Uuid` is a string.
//! No secret ever crosses the wire (see dto.rs secret-free note).

export type NaiveDateTime = string;
export type Uuid = string;

// ---------------------------------------------------------------------------
// Enums (serialize as member name strings; mirror domain/enums.rs + dto)
// ---------------------------------------------------------------------------

export type UplStatus =
  | "ReadyForUpload"
  | "Paused"
  | "Uploading"
  | "Stopped"
  | "Finished"
  | "Failed";

export type Visibility = "Public" | "Unlisted" | "Private";

export type TraceLevel = "Normal" | "Detailed";

export type TemplateMode = "FolderBased" | "FileNameBased";

/** C# `[Flags] StatusInformationType`; serialized as member name,
 * comma-joined member names, or `"0"` for the empty value. */
export type StatusInformationType = string;

export type ScheduleFrequency = "SpecificDate" | "Daily" | "Weekly" | "Monthly";

export type DayPosition =
  | "First"
  | "Second"
  | "Third"
  | "Fourth"
  | "Fifth"
  | "Last"
  | "LastMinus1"
  | "LastMinus2"
  | "LastMinus3"
  | "LastMinus4";

export type Weekday =
  | "Sunday"
  | "Monday"
  | "Tuesday"
  | "Wednesday"
  | "Thursday"
  | "Friday"
  | "Saturday";

/** Time of day `"HH:mm:ss"`. */
export type ScheduleTime = string;

// ---------------------------------------------------------------------------
// Schedule (domain/schedule.rs; serialized fields are camelCase inside
// `Schedule`, snake_case on the containing template; serde renames).
// ---------------------------------------------------------------------------

export interface MonthRelativeCombination {
  dayPosition: DayPosition;
  dayOfWeek: Weekday;
}

/** Slot triples per key; `null` slots unset. */
export type ScheduleSlots = [ScheduleTime | null, ScheduleTime | null, ScheduleTime | null];

export interface Schedule {
  scheduleFrequency: ScheduleFrequency;
  ignoreUploadsBefore: NaiveDateTime | null;
  startDate: NaiveDateTime;
  uploadedUntil: NaiveDateTime;
  specificDateDateTime: NaiveDateTime;
  dailyDayFrequency: number;
  dailyDefaultTime: ScheduleTime;
  dailyHasAdvancedSchedule: boolean;
  dailyDays: boolean[];
  dailyDayTimes: Record<string, ScheduleSlots>;
  weeklyWeekFrequency: number;
  weeklyDefaultTime: ScheduleTime;
  weeklyDays: boolean[];
  weeklyHasAdvancedSchedule: boolean;
  weeklyDayTimes: Record<string, ScheduleSlots>;
  monthlyMonthFrequency: number;
  monthlyDefaultTime: ScheduleTime;
  monthlyMonthDateBased: boolean;
  monthlyMonthDateBasedDates: boolean[];
  monthlyMonthRelativeBasedCombinations: MonthRelativeCombination[];
  monthlyHasAdvancedSchedule: boolean;
  monthlyMonthDateBasedDayTimes: Record<string, ScheduleSlots>;
  /** Serialized `{Key,Value}` list form, or `null`. */
  monthlyMonthRelativeBasedDayTimes: { Key: MonthRelativeCombination; Value: ScheduleSlots }[] | null;
}

// ---------------------------------------------------------------------------
// Uploads / templates / playlists / accounts (dto.rs)
// ---------------------------------------------------------------------------

export interface StatusInformationView {
  date_time: NaiveDateTime;
  code: string;
  message: string;
  status_information_type: StatusInformationType;
}

export interface UploadView {
  guid: Uuid;
  created: NaiveDateTime;
  last_modified: NaiveDateTime;
  upload_start: NaiveDateTime | null;
  upload_end: NaiveDateTime | null;
  file_path: string;
  thumbnail_file_path: string | null;
  playlist_id: string | null;
  template_id: Uuid | null;
  status: UplStatus;
  publish_at: NaiveDateTime | null;
  status_information: StatusInformationView[];
  title: string;
  description: string | null;
  tags: string[];
  visibility: Visibility;
  bytes_sent: number;
  video_id: string | null;
  not_exists_on_youtube: boolean;
  video_language: string | null;
  description_language: string | null;
  category_id: number | null;
  youtube_account_id: Uuid;
  // --- computed for the card ---
  file_exists: boolean;
  file_length: number;
  tags_character_count: number;
  has_resumable_session: boolean;
}

export interface AutomationSettingsView {
  add_new_files_automatically: boolean;
  file_filter: string | null;
  deviating_folder_path: string | null;
  add_with_status: UplStatus;
  start_uploading_after_add: boolean;
  execute_after_each_path: string | null;
  execute_after_template_path: string | null;
  execute_after_all_path: string | null;
}

export interface TemplateView {
  guid: Uuid;
  created: NaiveDateTime;
  last_modified: NaiveDateTime;
  name: string;
  title: string | null;
  description: string | null;
  tags: string[];
  visibility: Visibility;
  upload_ids: Uuid[];
  image_file_path: string | null;
  template_mode: TemplateMode;
  root_folder_path: string | null;
  part_of_file_name: string | null;
  thumbnail_folder_path: string | null;
  thumbnail_fallback_file_path: string | null;
  is_default: boolean;
  placeholder_folder_path: string | null;
  playlist_id: string | null;
  use_publish_at_schedule: boolean;
  publish_at_schedule: Schedule | null;
  set_playlist_after_publication: boolean;
  video_language: string | null;
  description_language: string | null;
  category_id: number | null;
  youtube_account_id: Uuid;
  enable_automation: boolean;
  automation_settings: AutomationSettingsView | null;
}

export interface PlaylistView {
  id: string;
  title: string;
  account_id: Uuid;
}

/** YouTube playlist privacy (`privacyStatus` wire values; Phase 7a create). */
export type PlaylistPrivacy = "public" | "private" | "unlisted";

export interface AccountView {
  guid: Uuid;
  name: string;
  is_authenticated: boolean;
}

export interface AddFilesResultView {
  template_auto_added: boolean;
  start_auto_upload: boolean;
}

export interface AddFilesOutput {
  added: UploadView[];
  result: AddFilesResultView;
}

/** `upload:added` payload (folder-watch intake only). */
export interface UploadAddedView {
  guids: Uuid[];
}

export interface TemplateFinishedUploadView {
  video_id: string | null;
  title: string;
  exists_on_youtube: boolean;
}

// ---------------------------------------------------------------------------
// Schedule overview (dto.rs ScheduleOverviewView family; rendered as given,
// the frontend never re-derives dates)
// ---------------------------------------------------------------------------

/** This month's publish calendar for the schedule-enabled templates. */
export interface ScheduleOverviewView {
  month_label: string;
  weeks: ScheduleWeekView[];
  legend: ScheduleLegendView[];
}

/** One Monday-first calendar week; always exactly 7 day cells. */
export interface ScheduleWeekView {
  days: ScheduleDayView[];
}

/**
 * One calendar cell. `day: null` is a filler cell belonging to the
 * previous/next month; `entries: []` on a real day means nothing publishes
 * that day (rendered as the C# `-` chip).
 */
export interface ScheduleDayView {
  day: number | null;
  entries: ScheduleEntryView[];
}

/** One publish event: wall-clock `"hh:mm"`, owning template, legend color. */
export interface ScheduleEntryView {
  time: string;
  template_name: string;
  color: string;
}

/** Legend row: templates with at least one event this month, in palette order. */
export interface ScheduleLegendView {
  template_name: string;
  color: string;
}

export interface FetchYoutubePlaylistsView {
  playlists: PlaylistView[];
  status_information: StatusInformationView | null;
}

/**
 * `create_youtube_playlist` result (Phase 7a §4.1): the created
 * playlist on success (`status_information` null), or null plus the
 * ERR0015/ERR0016 status on an auth/quota failure.
 */
export interface CreateYoutubePlaylistView {
  playlist: PlaylistView | null;
  status_information: StatusInformationView | null;
}

/** `run_auto_set_playlists` outcome (manual trigger; timer is Phase 6). */
export interface AutoSetPlaylistsResultView {
  success: boolean;
  added_count: number;
  already_in_playlist_count: number;
  not_public_count: number;
  removed_playlist_count: number;
  not_existing_upload_count: number;
  failed_add_count: number;
  messages: StatusInformationView[];
  last_auto_add_to_playlist: NaiveDateTime;
}

/** Counts removed by the `delete_account` cascade. */
export interface DeleteAccountResultView {
  removed_uploads: number;
  removed_templates: number;
  removed_playlists: number;
}

// ---------------------------------------------------------------------------
// Settings (17 fields minus client_secret + has_client_secret)
// ---------------------------------------------------------------------------

export interface SettingsView {
  trace: boolean;
  trace_level: TraceLevel;
  auto_set_playlists: boolean;
  last_auto_add_to_playlist: NaiveDateTime;
  window_width: number | null;
  window_height: number | null;
  window_left: number | null;
  window_top: number | null;
  video_languages_filter: string[];
  postpone_post_upload_action_process_name: string | null;
  use_custom_youtube_api_credentials: boolean;
  client_id: string | null;
  network_package_size_in_bytes: number;
  keep_last_upload_per_template: boolean;
  keep_last_upload_per_template_side: boolean;
  automation_delay_in_seconds: number;
  has_client_secret: boolean;
}

/**
 * Partial settings patch; absent fields keep current values.
 * `client_secret` is write-only three-state:
 * absent = keep, explicit `null` = keep, `""` = clear, string = set.
 */
export interface SettingsPatch {
  trace?: boolean;
  trace_level?: TraceLevel;
  auto_set_playlists?: boolean;
  last_auto_add_to_playlist?: NaiveDateTime;
  window_width?: number;
  window_height?: number;
  window_left?: number;
  window_top?: number;
  video_languages_filter?: string[];
  postpone_post_upload_action_process_name?: string;
  use_custom_youtube_api_credentials?: boolean;
  client_id?: string;
  client_secret?: string | null;
  network_package_size_in_bytes?: number;
  keep_last_upload_per_template?: boolean;
  keep_last_upload_per_template_side?: boolean;
  automation_delay_in_seconds?: number;
}

// ---------------------------------------------------------------------------
// Initial state / misc queries
// ---------------------------------------------------------------------------

export interface CategoryView {
  id: number;
  name: string;
}

export interface CultureView {
  name: string;
  english_name: string;
  selected: boolean;
}

export interface ReserializeView {
  all_uploads: boolean;
  upload_list: boolean;
  template_list: boolean;
  playlist_list: boolean;
  youtube_account_list: boolean;
}

export interface LoadView {
  reserialize: ReserializeView;
  backup_recovered_files: string[];
}

export interface InitialState {
  uploads: UploadView[];
  templates: TemplateView[];
  playlists: PlaylistView[];
  accounts: AccountView[];
  settings: SettingsView;
  load: LoadView;
  auto_set_timer: AutoSetTimerView;
}

/**
 * `StatsView` (dto.rs) rendered items; `"n/a"` when not applicable.
 * Mirror only: no Phase 4 command returns it. The shell reproduces
 * `StatsView::idle` locally (`logic.ts::idleStats`) and renders
 * `upload:stats-updated` while running.
 */
export interface StatsView {
  total_progress_percentage: number;
  current_file_percent: string;
  current_file_time_left: string;
  current_file_mb_left: string;
  current_upload_speed_in_kilo_bytes_per_second: string;
  total_time_left: string;
  total_mb_left: string;
}

// ---------------------------------------------------------------------------
// Upload-runner event payloads (Task 5)
// ---------------------------------------------------------------------------

/** Render-time overlay for live per-upload events; never persisted. */
export interface UploadOverlay {
  status?: UplStatus;
  bytes_sent?: number;
  has_resumable_session?: boolean;
}

export interface UploadStartingDto {
  upload_guid: Uuid;
}

export interface UploadFinishedDto {
  upload_guid: Uuid;
}

export interface UploadBytesSentDto {
  upload_guid: Uuid;
  bytes_sent: number;
}

/** `upload:stats-updated`. Durations are seconds (f64) or `null`. */
export interface UploadStatsDto {
  total_progress_percentage: number;
  current_file_percent: number;
  current_file_mb_left: number;
  current_file_time_left: number | null;
  total_mb_left: number;
  total_time_left: number | null;
  current_speed_in_bytes_per_second: number;
  current_speed_in_kilo_bytes_per_second: number;
}

export interface ResumableSessionUriSetDto {
  upload_guid: Uuid;
}

/** `upload:session-started` payload (empty). */
export type SessionStartedDto = Record<string, never>;

export type UploaderResultKind = "NothingDone" | "NoDataSent" | "DataSent";

/** `upload:session-finished`. */
export interface UploaderResultDto {
  result: UploaderResultKind;
  data_sent: boolean;
  upload_stopped: boolean;
}

export interface StartUploadsAck {
  accepted: boolean;
}

/**
 * `auto-setting-playlists-changed`: `success` is only the severity
 * (color) signal; `running` drives the active indicator (C# keeps
 * them separate — never derive running from success).
 */
export interface AutoSettingPlaylistsChangedDto {
  success: boolean;
  running: boolean;
  message: string;
}

/**
 * `InitialState.auto_set_timer` seed: derived in Rust from (settings,
 * running flag, now) so scheduler events emitted before this frontend
 * subscribed are not lost. `next_run_at` is a formatted local time
 * (`YYYY-MM-DD HH:mm:ss`) or `null` when auto-set is disabled.
 */
export interface AutoSetTimerView {
  enabled: boolean;
  running: boolean;
  next_run_at: string | null;
  message: string;
}

// ---------------------------------------------------------------------------
// Command patches / specs
// ---------------------------------------------------------------------------

/** Partial upload edit; absent keeps, explicit `null` clears nullables. */
export interface UploadPatch {
  title?: string;
  description?: string | null;
  tags?: string[];
  visibility?: Visibility;
  publish_at?: NaiveDateTime | null;
  video_language?: string | null;
  description_language?: string | null;
  category_id?: number | null;
  playlist_id?: string | null;
  thumbnail_file_path?: string | null;
  /** `Some(None)` removes; `Some(Some(guid))` applies template. */
  template_id?: Uuid | null;
  /** Changing account clears playlist + template. */
  youtube_account_id?: Uuid;
}

/** Partial template edit; absent keeps, explicit `null` clears nullables. */
export interface TemplatePatch {
  name?: string;
  title?: string | null;
  description?: string | null;
  tags?: string[];
  visibility?: Visibility;
  template_mode?: TemplateMode;
  root_folder_path?: string | null;
  part_of_file_name?: string | null;
  thumbnail_folder_path?: string | null;
  is_default?: boolean;
  placeholder_folder_path?: string | null;
  playlist_id?: string | null;
  use_publish_at_schedule?: boolean;
  publish_at_schedule?: Schedule | null;
  set_playlist_after_publication?: boolean;
  video_language?: string | null;
  description_language?: string | null;
  category_id?: number | null;
  enable_automation?: boolean;
  automation_settings?: AutomationSettingsView | null;
}

export interface CreateTemplateInput {
  name: string;
  image_file_path?: string | null;
  template_mode?: TemplateMode;
  root_folder_path?: string | null;
  part_of_file_name?: string | null;
  youtube_account_id: Uuid;
}

/** C# `UploadTemplateAttribute`. */
export type UploadTemplateAttribute =
  | "All"
  | "Title"
  | "Description"
  | "Tags"
  | "Visibility"
  | "VideoLanguage"
  | "DescriptionLanguage"
  | "PublishAt"
  | "Playlist"
  | "Category";

/** Template selector shared by bulk commands: dummy `All`, dummy `None`, concrete GUID. */
export type BulkTemplateSelector = "All" | "None" | { Guid: Uuid };

/**
 * Status filter shared by bulk commands: `null` = `All`, or one
 * `UplStatus`. Wire-verified against the Rust untagged enum
 * (`commands.rs::BulkStatusFilter`): its unit variant `All`
 * deserializes from JSON `null`, NOT from `"All"` (probe test,
 * Task 6 report); a status name deserializes as `UplStatus(name)`.
 */
export type BulkStatusFilter = null | UplStatus;

export interface BulkDeleteSpec {
  template: BulkTemplateSelector;
  status: BulkStatusFilter;
  keep_last: boolean;
  account_filter: Uuid | null;
}

export interface BulkResetStatusSpec {
  template: BulkTemplateSelector;
  status: BulkStatusFilter;
  account_filter: Uuid | null;
  reset_to_status: UplStatus;
}

export interface BulkResetAttributesSpec {
  template: BulkTemplateSelector;
  attribute: UploadTemplateAttribute;
  account_filter: Uuid | null;
}

export type TemplateImageKind = "Banner" | "FallbackThumbnail";

// ---------------------------------------------------------------------------
// Image rendering (image_render.rs)
// ---------------------------------------------------------------------------

export type EntityKind = "template" | "upload";

export interface EntityTarget {
  kind: EntityKind;
  guid: Uuid;
}

export interface PathTarget {
  path: string;
}

/** `{kind,guid}` or `{path}`; never both. */
export type ImageTarget = EntityTarget | PathTarget;

// ---------------------------------------------------------------------------
// Frontend-local session enums (never persisted; controller rulings)
// ---------------------------------------------------------------------------

/** Session app status driven by upload session events. */
export type AppStatus = "idle" | "running" | "stopped" | "result";

/** C# `PostUploadAction`. Session-only; mirrored to the server by
 * `set_post_upload_action` (never persisted). */
export type PostUploadAction =
  | "None"
  | "FlashTaskbar"
  | "Close"
  | "SleepMode"
  | "Hibernate"
  | "Shutdown";
