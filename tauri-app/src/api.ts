// Typed wrappers over every registered Tauri command + event listen
//! helpers. Mirrors `tauri-app/src-tauri/src/commands.rs`
//! (`generate_handler!` in lib.rs) and `dto.rs`. Nothing secret
//! crosses the wire. `get_render_image` returns raw PNG bytes
//! (`ArrayBuffer`); build `new Blob([buffer], { type: "image/png" })`
//! for display. `client_secret` on `SettingsPatch` is write-only.

import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";

import type {
  AccountView,
  AddFilesOutput,
  AutoSetPlaylistsResultView,
  BulkDeleteSpec,
  BulkResetAttributesSpec,
  BulkResetStatusSpec,
  CategoryView,
  CreateTemplateInput,
  CreateYoutubePlaylistView,
  CultureView,
  DeleteAccountResultView,
  FetchYoutubePlaylistsView,
  ImageTarget,
  InitialState,
  NaiveDateTime,
  PlaylistPrivacy,
  PlaylistView,
  PostUploadAction,
  ResumableSessionUriSetDto,
  ScheduleOverviewView,
  SessionStartedDto,
  SettingsPatch,
  SettingsView,
  StartUploadsAck,
  TemplateFinishedUploadView,
  TemplateImageKind,
  TemplatePatch,
  TemplateView,
  UploadBytesSentDto,
  UploadFinishedDto,
  UploadPatch,
  UploadStartingDto,
  UploadStatsDto,
  UploadTemplateAttribute,
  UploadAddedView,
  UploadView,
  UploaderResultDto,
  Uuid,
  BulkTemplateSelector,
  AutoSettingPlaylistsChangedDto,
} from "./types";

export type UnlistenFn = () => void;

// ---------------------------------------------------------------------------
// Event names (commands.rs consts)
// ---------------------------------------------------------------------------

export const UPLOAD_STARTING_EVENT = "upload:starting";
export const UPLOAD_FINISHED_EVENT = "upload:finished";
export const UPLOAD_BYTES_SENT_EVENT = "upload:bytes-sent";
export const UPLOAD_STATS_UPDATED_EVENT = "upload:stats-updated";
export const UPLOAD_RESUMABLE_SESSION_URI_SET_EVENT = "upload:resumable-session-uri-set";
export const UPLOAD_SESSION_STARTED_EVENT = "upload:session-started";
export const UPLOAD_SESSION_FINISHED_EVENT = "upload:session-finished";
export const UPLOAD_ADDED_EVENT = "upload:added";
/** `auto-setting-playlists-changed` (commands.rs const; Phase 6a emitter). */
export const AUTO_SETTING_PLAYLISTS_CHANGED_EVENT = "auto-setting-playlists-changed";

/** `already-running` error prefix from commands.rs. */
export const ALREADY_RUNNING_ERROR_PREFIX = "already-running";

// ---------------------------------------------------------------------------
// Initial state / settings
// ---------------------------------------------------------------------------

export function getInitialState(): Promise<InitialState> {
  return invoke<InitialState>("get_initial_state");
}

export function getSettings(): Promise<SettingsView> {
  return invoke<SettingsView>("get_settings");
}

export function updateSettings(patch: SettingsPatch): Promise<SettingsView> {
  return invoke<SettingsView>("update_settings", { patch });
}

export function getCategories(): Promise<CategoryView[]> {
  return invoke<CategoryView[]>("get_categories");
}

export function getCultures(filter?: string | null): Promise<CultureView[]> {
  return invoke<CultureView[]>("get_cultures", { filter: filter ?? null });
}

// ---------------------------------------------------------------------------
// Uploads
// ---------------------------------------------------------------------------

export function updateUpload(guid: Uuid, patch: UploadPatch): Promise<UploadView> {
  return invoke<UploadView>("update_upload", { guid, patch });
}

export function applyTemplateToUpload(
  uploadGuid: Uuid,
  templateGuid: Uuid,
  placeholderTxtPath: string | null = null,
): Promise<UploadView> {
  return invoke<UploadView>("apply_template_to_upload", {
    uploadGuid,
    templateGuid,
    placeholderTxtPath,
  });
}

export function resetUploadToTemplate(
  guid: Uuid,
  attribute: UploadTemplateAttribute,
): Promise<UploadView> {
  return invoke<UploadView>("reset_upload_to_template", { guid, attribute });
}

export function setUploadStatus(guid: Uuid, status: UploadView["status"]): Promise<UploadView> {
  return invoke<UploadView>("set_upload_status", { guid, status });
}

export function resetUploadStatus(guid: Uuid): Promise<UploadView> {
  return invoke<UploadView>("reset_upload_status", { guid });
}

export function deleteUpload(guid: Uuid): Promise<void> {
  return invoke<void>("delete_upload", { guid });
}

export function reorderUploads(orderedGuids: Uuid[]): Promise<void> {
  return invoke<void>("reorder_uploads", { orderedGuids });
}

export function addFiles(
  paths: string[],
  fallbackAccountId: Uuid,
  considerAutomationDir: boolean | null = null,
): Promise<AddFilesOutput> {
  return invoke<AddFilesOutput>("add_files", {
    paths,
    fallbackAccountId,
    considerAutomationDir,
  });
}

// ---------------------------------------------------------------------------
// Bulk drawer
// ---------------------------------------------------------------------------

export function bulkDeleteUploads(spec: BulkDeleteSpec): Promise<Uuid[]> {
  return invoke<Uuid[]>("bulk_delete_uploads", { spec });
}

export function bulkResetStatus(spec: BulkResetStatusSpec): Promise<Uuid[]> {
  return invoke<Uuid[]>("bulk_reset_status", { spec });
}

export function bulkResetAttributes(spec: BulkResetAttributesSpec): Promise<Uuid[]> {
  return invoke<Uuid[]>("bulk_reset_attributes", { spec });
}

export function recalculatePublishAt(
  templateSelector: BulkTemplateSelector,
  startDate: NaiveDateTime | null,
  accountFilter: Uuid | null,
): Promise<Uuid[]> {
  return invoke<Uuid[]>("recalculate_publish_at", {
    templateSelector,
    startDate,
    accountFilter,
  });
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

export function createTemplate(input: CreateTemplateInput): Promise<TemplateView> {
  return invoke<TemplateView>("create_template", { input });
}

export function updateTemplate(guid: Uuid, patch: TemplatePatch): Promise<TemplateView> {
  return invoke<TemplateView>("update_template", { guid, patch });
}

export function copyTemplate(guid: Uuid, name?: string): Promise<TemplateView> {
  return invoke<TemplateView>("copy_template", { guid, name: name ?? null });
}

export function deleteTemplate(guid: Uuid): Promise<void> {
  return invoke<void>("delete_template", { guid });
}

export function setTemplateAccount(guid: Uuid, accountId: Uuid): Promise<TemplateView> {
  return invoke<TemplateView>("set_template_account", { guid, accountId });
}

export function setTemplateImage(
  guid: Uuid,
  path: string | null,
  kind: TemplateImageKind,
): Promise<TemplateView> {
  return invoke<TemplateView>("set_template_image", { guid, path, kind });
}

export function getTemplateFinishedUploads(guid: Uuid): Promise<TemplateFinishedUploadView[]> {
  return invoke<TemplateFinishedUploadView[]>("get_template_finished_uploads", { guid });
}

/**
 * This month's publish calendar (`get_schedule_overview`). `accountFilter`
 * mirrors the status-bar filter: a `Uuid` scopes to that account, `null`
 * is `All`. The command computes the grid server-side; render it as given.
 */
export function getScheduleOverview(accountFilter: Uuid | null): Promise<ScheduleOverviewView> {
  return invoke<ScheduleOverviewView>("get_schedule_overview", { accountFilter });
}

// ---------------------------------------------------------------------------
// Playlists
// ---------------------------------------------------------------------------

export function updatePlaylistTitle(id: string, title: string): Promise<PlaylistView> {
  return invoke<PlaylistView>("update_playlist_title", { id, title });
}

export function deletePlaylist(id: string): Promise<void> {
  return invoke<void>("delete_playlist", { id });
}

export function fetchYoutubePlaylists(accountId: Uuid): Promise<FetchYoutubePlaylistsView> {
  return invoke<FetchYoutubePlaylistsView>("fetch_youtube_playlists", { accountId });
}

export function addPlaylists(accountId: Uuid, ids: string[]): Promise<PlaylistView[]> {
  return invoke<PlaylistView[]>("add_playlists", { accountId, ids });
}

/**
 * Create a playlist on `accountId`'s YouTube channel and register it
 * locally. `description: null` omits it on the wire (backend `Option`);
 * `privacy` defaults to `private` on the backend, but callers pick it
 * explicitly here. Auth/quota failures resolve with a status instead of
 * rejecting; transport/validation failures reject with a string.
 */
export function createYoutubePlaylist(
  accountId: Uuid,
  title: string,
  description: string | null,
  privacy: PlaylistPrivacy,
): Promise<CreateYoutubePlaylistView> {
  return invoke<CreateYoutubePlaylistView>("create_youtube_playlist", {
    accountId,
    title,
    description,
    privacy,
  });
}

/** Manual auto-set pass (C# `autoSetPlaylistsAsync`); timer is Phase 6. */
export function runAutoSetPlaylists(): Promise<AutoSetPlaylistsResultView> {
  return invoke<AutoSetPlaylistsResultView>("run_auto_set_playlists");
}

// ---------------------------------------------------------------------------
// Image rendering
// ---------------------------------------------------------------------------

/** Raw PNG bytes. Wrap in `new Blob([buffer], { type: "image/png" })`. */
export function getRenderImage(target: ImageTarget): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("get_render_image", { target });
}

/** Convenience: `image/png` blob ready for `URL.createObjectURL`. */
export async function getRenderImagePngBlob(target: ImageTarget): Promise<Blob> {
  const buffer = await getRenderImage(target);
  return new Blob([buffer], { type: "image/png" });
}

// ---------------------------------------------------------------------------
// Auth + upload session (Task 5)
// ---------------------------------------------------------------------------

export function signIn(accountGuid: Uuid): Promise<void> {
  return invoke<void>("sign_in", { accountGuid });
}

export function cancelSignIn(accountGuid: Uuid): Promise<void> {
  return invoke<void>("cancel_sign_in", { accountGuid });
}

export function signOut(accountGuid: Uuid): Promise<void> {
  return invoke<void>("sign_out", { accountGuid });
}

export function createAccount(name: string): Promise<AccountView> {
  return invoke<AccountView>("create_account", { name });
}

export function updateAccountName(guid: Uuid, name: string): Promise<AccountView> {
  return invoke<AccountView>("update_account_name", { guid, name });
}

export function deleteAccount(accountGuid: Uuid): Promise<DeleteAccountResultView> {
  return invoke<DeleteAccountResultView>("delete_account", { accountGuid });
}

export function startUploads(resumeUploads: boolean): Promise<StartUploadsAck> {
  return invoke<StartUploadsAck>("start_uploads", { resumeUploads });
}

export function stopUploads(): Promise<void> {
  return invoke<void>("stop_uploads");
}

/** Returns applied bytes-per-second (0 = unlimited); clamped server-side. */
export function setMaxUploadKbps(kbps: number): Promise<number> {
  return invoke<number>("set_max_upload_kbps", { kbps });
}

export function setResumeUploads(resumeUploads: boolean): Promise<void> {
  return invoke<void>("set_resume_uploads", { resumeUploads });
}

/** Session-only; returns the applied post-upload action. */
export function setPostUploadAction(action: PostUploadAction): Promise<PostUploadAction> {
  return invoke<PostUploadAction>("set_post_upload_action", { action });
}

/** Session-only; returns the applied flag. Turning it off cancels a
 * pending post-upload task. */
export function setPostponePostUploadAction(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_postpone_post_upload_action", { enabled });
}

// ---------------------------------------------------------------------------
// Event listeners
// ---------------------------------------------------------------------------

function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e: Event<T>) => handler(e.payload));
}

export function onUploadStarting(handler: (payload: UploadStartingDto) => void): Promise<UnlistenFn> {
  return on<UploadStartingDto>(UPLOAD_STARTING_EVENT, handler);
}

export function onUploadFinished(handler: (payload: UploadFinishedDto) => void): Promise<UnlistenFn> {
  return on<UploadFinishedDto>(UPLOAD_FINISHED_EVENT, handler);
}

export function onUploadBytesSent(handler: (payload: UploadBytesSentDto) => void): Promise<UnlistenFn> {
  return on<UploadBytesSentDto>(UPLOAD_BYTES_SENT_EVENT, handler);
}

export function onUploadStatsUpdated(handler: (payload: UploadStatsDto) => void): Promise<UnlistenFn> {
  return on<UploadStatsDto>(UPLOAD_STATS_UPDATED_EVENT, handler);
}

export function onResumableSessionUriSet(
  handler: (payload: ResumableSessionUriSetDto) => void,
): Promise<UnlistenFn> {
  return on<ResumableSessionUriSetDto>(UPLOAD_RESUMABLE_SESSION_URI_SET_EVENT, handler);
}

export function onUploadSessionStarted(handler: (payload: SessionStartedDto) => void): Promise<UnlistenFn> {
  return on<SessionStartedDto>(UPLOAD_SESSION_STARTED_EVENT, handler);
}

export function onUploadAdded(handler: (payload: UploadAddedView) => void): Promise<UnlistenFn> {
  return on<UploadAddedView>(UPLOAD_ADDED_EVENT, handler);
}

export function onUploadSessionFinished(
  handler: (payload: UploaderResultDto) => void,
): Promise<UnlistenFn> {
  return on<UploaderResultDto>(UPLOAD_SESSION_FINISHED_EVENT, handler);
}

export function onAutoSettingPlaylistsChanged(
  handler: (payload: AutoSettingPlaylistsChangedDto) => void,
): Promise<UnlistenFn> {
  return on<AutoSettingPlaylistsChangedDto>(AUTO_SETTING_PLAYLISTS_CHANGED_EVENT, handler);
}
