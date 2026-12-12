import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

import pkg from "../package.json";
import * as api from "./api";
import type { UnlistenFn } from "./api";
import { AdvancedDrawer } from "./components/AdvancedDrawer";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { Ribbon, MAIN_TABS } from "./components/Ribbon";
import { ScheduleOverviewDialog } from "./components/ScheduleOverviewDialog";
import { StatusBar } from "./components/StatusBar";
import { Toast, type ToastItem, type ToastKind } from "./components/Toast";
import { UploadScreen } from "./screens/UploadScreen";
import { PlaylistScreen } from "./screens/PlaylistScreen";
import { NewAccountDialog, SettingsScreen } from "./screens/SettingsScreen";
import { NewTemplateDialog, TemplateScreen } from "./screens/TemplateScreen";
import {
  errorMessage,
  filterPlaylistsByAccount,
  filterTemplatesByAccount,
  filterUploadsByAccount,
  resolveFallbackAccountId,
  withoutStatusOverlay,
  type AccountFilter,
} from "./logic";
import type {
  AccountView,
  AppStatus,
  AutoSetPlaylistsResultView,
  InitialState,
  PlaylistView,
  PostUploadAction,
  SettingsPatch,
  SettingsView,
  TemplateView,
  UploadOverlay,
  UploadView,
  UploadStatsDto,
  UploaderResultDto,
  Uuid,
} from "./types";
import "./styles.css";

/**
 * Product + version, static (controller ruling: no version in
 * `InitialState`). Version comes from package.json; the product is
 * the literal C# assembly product `"VidUp"`
 * (`VidUp.UI/AssemblyInfo/CommonAssemblyInfo.cs`) because
 * `package.json`'s `name` is the scaffold name `"tauri-app"`, not a
 * product name. C# `AppTitle` is `"{product} {version}"`
 * (`MainWindowViewModel.cs`), so this renders e.g. `"VidUp 0.1.0"`.
 */
export const APP_TITLE = `VidUp ${pkg.version}`;

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

type DialogKind = "about" | "donate" | "schedule" | null;

const TAB_SCREENS = [
  {
    heading: "Uploads",
    note: "Upload list and cards.",
  },
  { heading: "Templates", note: "Template editor." },
  { heading: "Playlists", note: "Playlist editor and import." },
  { heading: "Settings", note: "Accounts and general settings." },
  { heading: "VidUp", note: "About and Donate are available from the ribbon above." },
] as const;

// ---------------------------------------------------------------------------
// About / Donate static dialogs (C# `AboutControl`, `DonateControl`, VIDUP tab)
// ---------------------------------------------------------------------------

/**
 * External http(s) link: keep the real `href` (accessible name,
 * copy-link), but open via the Tauri opener plugin so navigation
 * never replaces the app inside the webview. Capability
 * `opener:allow-open-url` already allows http/https (Task 1).
 * `mailto:` is outside that allow-list and keeps default handling.
 */
function ExternalLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noreferrer"
      onClick={(event) => {
        if (!isTauri()) return; // browser preview: default new-tab behaviour
        event.preventDefault();
        void (async () => {
          try {
            const { openUrl } = await import("@tauri-apps/plugin-opener");
            await openUrl(href);
          } catch {
            window.open(href, "_blank", "noopener,noreferrer");
          }
        })();
      }}
    >
      {children}
    </a>
  );
}

function AboutContent() {
  return (
    <div className="static-dialog">
      <p>
        <strong>Drexel’s Vidup - A Youtube Video Uploader - Version </strong>
        <span>{pkg.version}</span>
      </p>
      <p>Copyright (C) 2020-2021 Drexel Development</p>
      <p>Contact Information</p>
      <ul>
        <li>
          E-Mail: <a href="mailto:vidup@vidup.info">vidup@vidup.info</a>
        </li>
        <li>
          Homepage (with forum/support etc.): <ExternalLink href="https://www.vidup.info/">https://www.vidup.info/</ExternalLink>
        </li>
        <li>
          GitHub (source code): <ExternalLink href="https://github.com/Drexel2k/VidUp">https://github.com/Drexel2k/VidUp</ExternalLink>
        </li>
        <li>
          Visit me: <ExternalLink href="https://www.youtube.com/drexel2k">https://www.youtube.com/drexel2k</ExternalLink>
        </li>
      </ul>
      <p>
        YouTube Terms of Service: <ExternalLink href="https://www.youtube.com/t/terms">https://www.youtube.com/t/terms</ExternalLink>
      </p>
      <p>
        Google Privacy Policy: <ExternalLink href="https://policies.google.com/privacy?hl=en-US">https://policies.google.com/privacy?hl=en-US</ExternalLink>
      </p>
      <p>(YouTube Data API and YouTube are owned by Google)</p>
      {/* C# also links bundled license.rtf/privacy.rtf files
          (AboutControl.xaml); no equivalent bundled-resource opener
          exists in the Phase 4 shell, so those two links are omitted
          rather than faked. Residual noted in the Task 6 report. */}
    </div>
  );
}

function DonateContent() {
  return (
    <div className="static-dialog">
      <p>VidUp is totally free of charge. You don’t have any advantage or disadvantage if you donate or not!</p>
      <p>If you want to support this app and further development you can donate a voluntary amount if you want:</p>
      <ul>
        <li>
          One time tip: <ExternalLink href="https://paypal.me/drexel2k">Paypal</ExternalLink>
        </li>
        <li>
          Recurring donation (U.S. platform): <ExternalLink href="https://www.patreon.com/DrexelsVidUp">Patreon</ExternalLink>
        </li>
        <li>
          Recurring donation (German platform): <ExternalLink href="https://steadyhq.com/en/drexelsvidup">SteadyHQ</ExternalLink>
        </li>
      </ul>
    </div>
  );
}

// ---------------------------------------------------------------------------
// App shell
// ---------------------------------------------------------------------------

export default function App() {
  const [activeTab, setActiveTab] = useState(0);

  // --- persisted app state mirrors ---
  const [uploads, setUploads] = useState<UploadView[]>([]);
  const [templates, setTemplates] = useState<TemplateView[]>([]);
  const [playlists, setPlaylists] = useState<PlaylistView[]>([]);
  const [accounts, setAccounts] = useState<InitialState["accounts"]>([]);
  const [settings, setSettings] = useState<SettingsView | null>(null);
  const [loaded, setLoaded] = useState(false);

  // --- session-only state (never written to settings; controller ruling 5) ---
  const [appStatus, setAppStatus] = useState<AppStatus>("idle");
  const [sessionResult, setSessionResult] = useState<UploaderResultDto | null>(null);
  const [stats, setStats] = useState<UploadStatsDto | null>(null);
  const [accountFilter, setAccountFilter] = useState<AccountFilter>(null); // `All`
  const [resumeUploads, setResumeUploads] = useState(true); // C# `resumeUploads = true`
  const [postUploadAction, setPostUploadAction] = useState<PostUploadAction>("None");
  const [postponePostUploadAction, setPostponePostUploadAction] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [dialog, setDialog] = useState<DialogKind>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [autoSettingPlaylists, setAutoSettingPlaylists] = useState(false);
  // Neutral until the mount refresh seeds it from get_initial_state;
  // never claim "disabled" before the seed lands (fix round 1).
  const [autoSettingPlaylistsMessage, setAutoSettingPlaylistsMessage] = useState("");
  // Severity signal only (error styling); running comes from `running`.
  const [autoSettingPlaylistsSuccess, setAutoSettingPlaylistsSuccess] = useState(true);
  // Live per-upload overlays live at shell level so switching tabs never
  // loses starting/resumable-session state (Task 7 fix round 1).
  const [uploadOverlays, setUploadOverlays] = useState<Record<Uuid, UploadOverlay>>({});

  // --- Task 8 screen selections + dialogs (ribbon selects drive the
  // single-item editors, C# SelectedTemplate/SelectedPlaylist parity) ---
  const [selectedTemplateGuid, setSelectedTemplateGuid] = useState<Uuid | null>(null);
  const [selectedPlaylistId, setSelectedPlaylistId] = useState<string | null>(null);
  const [newTemplateOpen, setNewTemplateOpen] = useState(false);
  const [newAccountOpen, setNewAccountOpen] = useState(false);
  // Newest-created account guid for the Settings list follow (C#
  // `SettingsRibbonViewModel.SelectedYoutubeAccount` set on create,
  // `SettingsRibbonViewModel.cs:114` — a selection *distinct* from the
  // status-bar `accountFilter`, which creation must not touch). The
  // Settings screen highlights/scrolls to this account's section; the
  // next creation replaces it.
  const [focusedAccountGuid, setFocusedAccountGuid] = useState<Uuid | null>(null);
  const [playlistImportOpen, setPlaylistImportOpen] = useState(false);
  const [playlistCreateOpen, setPlaylistCreateOpen] = useState(false);
  const [setPlaylistsBusy, setSetPlaylistsBusy] = useState(false);
  const [autoSetResult, setAutoSetResult] = useState<AutoSetPlaylistsResultView | null>(null);

  // --- refs for stable event handlers ---
  const appStatusRef = useRef(appStatus);
  appStatusRef.current = appStatus;
  const resumeUploadsRef = useRef(resumeUploads);
  resumeUploadsRef.current = resumeUploads;
  // Last server-applied values for the session-only post-upload controls:
  // a failed invoke reverts the optimistic local value to these. Request
  // counters drop stale replies when the control changed again meanwhile.
  const serverPostUploadActionRef = useRef<PostUploadAction>("None");
  const serverPostponePostUploadActionRef = useRef(false);
  const postUploadActionRequestRef = useRef(0);
  const postponePostUploadActionRequestRef = useRef(0);
  const accountsRef = useRef(accounts);
  accountsRef.current = accounts;
  const accountFilterRef = useRef(accountFilter);
  accountFilterRef.current = accountFilter;
  const addFilesRef = useRef<(paths: string[]) => Promise<void>>(async () => undefined);
  const pendingUploadOverlaysRef = useRef<Record<Uuid, UploadOverlay>>({});
  const uploadOverlayFrameRef = useRef<number | null>(null);
  const toastIdRef = useRef(1);

  const pushToast = useCallback((kind: ToastKind, message: string) => {
    const id = toastIdRef.current++;
    setToasts((current) => [...current, { id, kind, message }]);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);

  const pushError = useCallback((message: string) => pushToast("error", message), [pushToast]);

  // --- live per-upload overlays (merged at render; DTOs never mutated) ---

  /** Coalesce high-volume bytes-sent events to one state update per frame. */
  const enqueueUploadOverlay = useCallback((guid: Uuid, patch: UploadOverlay) => {
    pendingUploadOverlaysRef.current[guid] = { ...pendingUploadOverlaysRef.current[guid], ...patch };
    if (uploadOverlayFrameRef.current !== null) return;
    uploadOverlayFrameRef.current = window.requestAnimationFrame(() => {
      uploadOverlayFrameRef.current = null;
      const pending = pendingUploadOverlaysRef.current;
      pendingUploadOverlaysRef.current = {};
      setUploadOverlays((current) => {
        const next = { ...current };
        for (const [pendingGuid, pendingPatch] of Object.entries(pending)) {
          next[pendingGuid] = { ...next[pendingGuid], ...pendingPatch };
        }
        return next;
      });
    });
  }, []);

  const clearUploadOverlay = useCallback((guid: Uuid) => {
    delete pendingUploadOverlaysRef.current[guid];
    setUploadOverlays((current) => {
      if (!(guid in current)) return current;
      const next = { ...current };
      delete next[guid];
      return next;
    });
  }, []);

  /**
   * `upload:finished` has no outcome in its payload (Finished, Failed and
   * Stopped all fire it), so never assert a status from it: drop the
   * status overlay and keep the progress figure. The next reload brings
   * the authoritative status.
   */
  const dropUploadStatusOverlay = useCallback((guid: Uuid) => {
    const pending = pendingUploadOverlaysRef.current[guid];
    if (pending && pending.status !== undefined) {
      pendingUploadOverlaysRef.current[guid] = withoutStatusOverlay(pending);
    }
    setUploadOverlays((current) => {
      const entry = current[guid];
      if (!entry || entry.status === undefined) return current;
      const rest = withoutStatusOverlay(entry);
      const next = { ...current };
      if (Object.keys(rest).length === 0) delete next[guid];
      else next[guid] = rest;
      return next;
    });
  }, []);

  useEffect(
    () => () => {
      if (uploadOverlayFrameRef.current !== null) window.cancelAnimationFrame(uploadOverlayFrameRef.current);
    },
    [],
  );

  /**
   * Re-fetch full state. The auto-set timer seed is applied only on
   * the mount refresh (`applyAutoSetSeed`): after mount, the
   * event-driven indicator updates are authoritative, and a
   * post-action refresh must not overwrite a just-shown completion
   * (e.g. a failed manual run) with the seed next-text + success.
   */
  const refresh = useCallback(async (applyAutoSetSeed = false): Promise<InitialState | null> => {
    try {
      const state = await api.getInitialState();
      setUploads(state.uploads);
      pendingUploadOverlaysRef.current = {};
      setUploadOverlays({}); // authoritative DTOs replace every event overlay
      setTemplates(state.templates);
      setPlaylists(state.playlists);
      setAccounts(state.accounts);
      setSettings(state.settings);
      if (applyAutoSetSeed) {
        // Seed the auto-set indicator from the Rust-derived timer
        // view (covers scheduler events fired before we subscribed).
        setAutoSettingPlaylists(state.auto_set_timer.running);
        setAutoSettingPlaylistsMessage(state.auto_set_timer.message);
        setAutoSettingPlaylistsSuccess(true);
      }
      return state;
    } catch (error) {
      pushError(`Could not load state. ${errorMessage(error)}`);
      return null;
    }
  }, [pushError]);

  // --- upload list mutations flowing back from the upload screen ---
  const replaceUpload = useCallback(
    (view: UploadView) => {
      // A returned DTO is authoritative for this upload: drop its event
      // overlay so a stale status/bytes value never masks it.
      clearUploadOverlay(view.guid);
      setUploads((current) => current.map((upload) => (upload.guid === view.guid ? view : upload)));
    },
    [clearUploadOverlay],
  );

  const removeUpload = useCallback(
    (guid: Uuid) => {
      clearUploadOverlay(guid);
      setUploads((current) => current.filter((upload) => upload.guid !== guid));
    },
    [clearUploadOverlay],
  );

  const reorderUploadsLocal = useCallback((orderedGuids: string[]) => {
    setUploads((current) => {
      const byGuid = new Map(current.map((upload) => [upload.guid, upload]));
      const next: UploadView[] = [];
      for (const guid of orderedGuids) {
        const upload = byGuid.get(guid);
        if (upload) {
          next.push(upload);
          byGuid.delete(guid);
        }
      }
      // Defensive: keep entries the permutation did not mention.
      for (const upload of byGuid.values()) next.push(upload);
      return next;
    });
  }, []);

  // --- Task 8 list mutations flowing back from the new screens ---

  /** Upsert: returned DTO replaces the entry, or appends (create/copy). */
  const replaceTemplate = useCallback((view: TemplateView) => {
    setTemplates((current) => {
      const index = current.findIndex((template) => template.guid === view.guid);
      if (index < 0) return [...current, view];
      const next = current.slice();
      next[index] = view;
      return next;
    });
  }, []);

  const removeTemplate = useCallback((guid: Uuid) => {
    setTemplates((current) => current.filter((template) => template.guid !== guid));
  }, []);

  const replacePlaylist = useCallback((view: PlaylistView) => {
    setPlaylists((current) => {
      const index = current.findIndex((playlist) => playlist.id === view.id);
      if (index < 0) return [...current, view];
      const next = current.slice();
      next[index] = view;
      return next;
    });
  }, []);

  const removePlaylist = useCallback((id: string) => {
    setPlaylists((current) => current.filter((playlist) => playlist.id !== id));
  }, []);

  const addPlaylistsLocal = useCallback((views: PlaylistView[]) => {
    if (views.length === 0) return;
    setPlaylists((current) => {
      const known = new Set(current.map((playlist) => playlist.id));
      return [...current, ...views.filter((view) => !known.has(view.id))];
    });
  }, []);

  const replaceAccount = useCallback((view: AccountView) => {
    setAccounts((current) => {
      const index = current.findIndex((account) => account.guid === view.guid);
      if (index < 0) return [...current, view];
      const next = current.slice();
      next[index] = view;
      return next;
    });
  }, []);

  const applySettingsPatch = useCallback(
    async (patch: SettingsPatch): Promise<SettingsView | null> => {
      try {
        const updated = await api.updateSettings(patch);
        setSettings(updated);
        return updated;
      } catch (error) {
        pushError(`Could not save settings. ${errorMessage(error)}`);
        return null;
      }
    },
    [pushError],
  );

  // ------------------------------------------------------------------
  // Upload session
  // ------------------------------------------------------------------

  const startUploads = useCallback(async () => {
    if (appStatusRef.current === "running") return;
    try {
      await api.startUploads(resumeUploadsRef.current); // session truth, passed per run
    } catch (error) {
      pushError(`Could not start uploads. ${errorMessage(error)}`);
    }
  }, [pushError]);

  const stopUploads = useCallback(async () => {
    try {
      await api.stopUploads();
    } catch (error) {
      pushError(`Could not stop uploads. ${errorMessage(error)}`);
    }
  }, [pushError]);

  const handleResumeUploadsChange = useCallback(
    (value: boolean) => {
      setResumeUploads(value); // frontend local session truth
      resumeUploadsRef.current = value;
      void api.setResumeUploads(value).catch((error: unknown) => pushError(`Could not mirror resume toggle. ${errorMessage(error)}`)); // mirror
    },
    [pushError],
  );

  const handlePostUploadActionChange = useCallback(
    (value: PostUploadAction) => {
      const request = ++postUploadActionRequestRef.current;
      setPostUploadAction(value); // optimistic so the select follows the choice
      void api
        .setPostUploadAction(value)
        .then((applied) => {
          if (request !== postUploadActionRequestRef.current) return; // stale reply
          serverPostUploadActionRef.current = applied;
          setPostUploadAction(applied);
        })
        .catch((error: unknown) => {
          if (request !== postUploadActionRequestRef.current) return; // stale reply
          setPostUploadAction(serverPostUploadActionRef.current); // revert to server truth
          pushError(`Could not change post upload action. ${errorMessage(error)}`);
        });
    },
    [pushError],
  );

  const handlePostponePostUploadActionChange = useCallback(
    (value: boolean) => {
      const request = ++postponePostUploadActionRequestRef.current;
      setPostponePostUploadAction(value); // optimistic so the toggle follows the choice
      void api
        .setPostponePostUploadAction(value)
        .then((applied) => {
          if (request !== postponePostUploadActionRequestRef.current) return; // stale reply
          serverPostponePostUploadActionRef.current = applied;
          setPostponePostUploadAction(applied);
        })
        .catch((error: unknown) => {
          if (request !== postponePostUploadActionRequestRef.current) return; // stale reply
          setPostponePostUploadAction(serverPostponePostUploadActionRef.current); // revert to server truth
          pushError(`Could not change the postpone setting. ${errorMessage(error)}`);
        });
    },
    [pushError],
  );

  // ------------------------------------------------------------------
  // Add files (dialog + drag-drop; `add_files` + state refresh)
  // ------------------------------------------------------------------

  const addFiles = useCallback(
    async (paths: string[]) => {
      const cleanPaths = paths.filter((path) => typeof path === "string" && path !== "");
      if (cleanPaths.length === 0) return;

      const fallbackAccountId = resolveFallbackAccountId(accountsRef.current, accountFilterRef.current); // `All` -> first real account
      if (!fallbackAccountId) {
        pushError("No YouTube account exists. Add an account first, then add files.");
        return;
      }

      try {
        const output = await api.addFiles(cleanPaths, fallbackAccountId);
        await refresh();
        if (output.result.template_auto_added) pushToast("info", "A template was added automatically for added files.");
        if (output.result.start_auto_upload) void startUploads(); // C# `AddFilesResult.StartAutoUpload`
      } catch (error) {
        pushError(`Could not add files. ${errorMessage(error)}`);
      }
    },
    [pushError, pushToast, refresh, startUploads],
  );

  addFilesRef.current = addFiles;

  const pickAndAddFiles = useCallback(async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ multiple: true, directory: false, title: "Add Files" });
      if (selected === null) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      await addFiles(paths);
    } catch (error) {
      pushError(`Could not open file picker. ${errorMessage(error)}`);
    }
  }, [addFiles, pushError]);

  /** Manual "Set Playlists" (Task 8): run the orchestration, toast a
   * summary, reload authoritative state; failures open the message
   * dialog with the run's INF/ERR messages. */
  const runSetPlaylists = useCallback(async () => {
    if (setPlaylistsBusy) return;
    setSetPlaylistsBusy(true);
    try {
      const result = await api.runAutoSetPlaylists();
      await refresh(); // includes the new last_auto_add_to_playlist stamp
      const parts: string[] = [];
      if (result.added_count > 0) parts.push(`${result.added_count} added`);
      if (result.already_in_playlist_count > 0) parts.push(`${result.already_in_playlist_count} already in playlist`);
      if (result.not_public_count > 0) parts.push(`${result.not_public_count} still private`);
      if (result.failed_add_count > 0) parts.push(`${result.failed_add_count} could not be added`);
      if (result.removed_playlist_count > 0) parts.push(`${result.removed_playlist_count} playlists removed on YouTube`);
      if (result.not_existing_upload_count > 0) parts.push(`${result.not_existing_upload_count} videos removed on YouTube`);
      const summary = parts.length > 0 ? parts.join(", ") : "nothing to add";
      if (result.success) {
        pushToast("success", `Playlists set: ${summary}.`);
      } else {
        pushToast("error", `Set playlists finished with problems: ${summary}.`);
        setAutoSetResult(result);
      }
    } catch (error) {
      pushError(`Could not set playlists. ${errorMessage(error)}`);
    } finally {
      setSetPlaylistsBusy(false);
    }
  }, [pushError, pushToast, refresh, setPlaylistsBusy]);

  const removeFinishedUploads = useCallback(async () => {
    const spec = {
      template: "All" as const,
      status: "Finished" as const,
      keep_last: settings?.keep_last_upload_per_template ?? false,
      account_filter: accountFilter,
    };
    try {
      await api.bulkDeleteUploads(spec);
      await refresh();
    } catch (error) {
      pushError(`Could not remove uploads. ${errorMessage(error)}`);
    }
  }, [accountFilter, pushError, refresh, settings?.keep_last_upload_per_template]);

  // ------------------------------------------------------------------
  // Event wiring
  // ------------------------------------------------------------------

  useEffect(() => {
    document.title = APP_TITLE; // product + version (package.json); in-app + document title
    if (isTauri()) {
      void (async () => {
        try {
          const { getCurrentWindow } = await import("@tauri-apps/api/window");
          await getCurrentWindow().setTitle(APP_TITLE);
        } catch {
          // title is cosmetic; keep shell honest + silent here
        }
      })();
    }
  }, []);

  // Initial load + backup-recovered notice + saved window bounds.
  useEffect(() => {
    let disposed = false;
    let appliedBounds = false;

    async function applySavedWindowBounds(view: SettingsView) {
      if (!isTauri() || appliedBounds) return;
      const { window_width, window_height, window_left, window_top } = view;
      if (window_width === null || window_height === null || window_left === null || window_top === null) return; // only when ALL four present
      appliedBounds = true;
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const { LogicalPosition, LogicalSize } = await import("@tauri-apps/api/dpi");
        const appWindow = getCurrentWindow();
        // Stored bounds are logical (DIP-like) values, matching the
        // WPF `WindowWidth/Top/...` semantics they migrate from, so
        // they round-trip correctly across display scale factors.
        await appWindow.setSize(new LogicalSize(window_width, window_height));
        await appWindow.setPosition(new LogicalPosition(window_left, window_top));
      } catch (error) {
        pushError(`Could not restore window bounds. ${errorMessage(error)}`);
      }
    }

    async function boot() {
      const state = await refresh(true); // mount refresh applies the auto-set seed
      if (disposed || !state) return;
      if (state.load.backup_recovered_files.length > 0) {
        pushToast(
          "info",
          `The following data files were damaged and were restored from their backup copies: ${state.load.backup_recovered_files.join(", ")}. The restored data may not include your most recent changes.`,
        );
      }
      await applySavedWindowBounds(state.settings);
      if (!disposed) setLoaded(true);
    }

    void boot();
    return () => {
      disposed = true;
    };
  }, [refresh, pushError, pushToast]);

  // Upload session events. Per-upload progress events are consumed by the
  // upload screen itself (Task 7); this shell listens to session + stats.
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    const unlistens: UnlistenFn[] = [];

    async function subscribe() {
      const registrations = await Promise.all([
        api.onUploadSessionStarted(() => {
          setAppStatus("running"); // session-started
          setSessionResult(null);
          setStats(null);
        }),
        api.onUploadSessionFinished((payload: UploaderResultDto) => {
          setAppStatus(payload.upload_stopped ? "stopped" : "result"); // session-finished
          setSessionResult(payload);
          setStats(null);
          void refresh();
        }),
        api.onUploadStatsUpdated((payload: UploadStatsDto) => setStats(payload)), // stats-updated
        // Folder-watch intake: reload the list so watched-folder
        // additions appear without a manual refresh.
        api.onUploadAdded(() => {
          void refresh();
        }),
        // Per-upload overlays stay subscribed at shell level so a tab switch
        // never loses starting/resumable-session state (Task 7 fix round 1).
        api.onUploadStarting((payload) => enqueueUploadOverlay(payload.upload_guid, { status: "Uploading" })),
        api.onUploadFinished((payload) => dropUploadStatusOverlay(payload.upload_guid)),
        api.onUploadBytesSent((payload) => enqueueUploadOverlay(payload.upload_guid, { bytes_sent: payload.bytes_sent })),
        api.onResumableSessionUriSet((payload) => enqueueUploadOverlay(payload.upload_guid, { has_resumable_session: true })),
        api.onAutoSettingPlaylistsChanged((payload) => {
          // `running` drives the active indicator; `success` is only
          // the severity/color signal (C# keeps them separate — the
          // running event itself carries success=true).
          setAutoSettingPlaylists(payload.running);
          setAutoSettingPlaylistsMessage(payload.message);
          setAutoSettingPlaylistsSuccess(payload.success);
        }),
      ]);
      if (disposed) {
        registrations.forEach((unlisten) => unlisten());
      } else {
        unlistens.push(...registrations);
      }
    }

    void subscribe().catch((error: unknown) => pushError(`Could not subscribe to upload events. ${errorMessage(error)}`));
    return () => {
      disposed = true;
      unlistens.forEach((unlisten) => unlisten());
    };
  }, [dropUploadStatusOverlay, enqueueUploadOverlay, pushError, refresh]);

  // Drag-and-drop anywhere on the shell: dropped paths only.
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    async function subscribe() {
      const { getCurrentWebview } = await import("@tauri-apps/api/webview");
      const unlistenFn = await getCurrentWebview().onDragDropEvent((event) => {
        if (event.payload.type !== "drop") return; // handle dropped paths only
        void addFilesRef.current(event.payload.paths);
      });
      if (disposed) unlistenFn();
      else unlisten = unlistenFn;
    }

    void subscribe().catch((error: unknown) => pushError(`Could not subscribe to drag-drop. ${errorMessage(error)}`));
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, [pushError]);

  // Window bounds: debounced 500ms `update_settings` patch (no set_window_state command).
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let timer: number | null = null;
    let unlisteners: UnlistenFn[] = [];
    // Persistent toasts must not stack on every failed resize (Task 9):
    // report once until a save succeeds again.
    let boundsErrorReported = false;

    async function persistBounds(isFlush = false) {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const appWindow = getCurrentWindow();
        const [position, size] = await Promise.all([appWindow.outerPosition(), appWindow.outerSize()]);
        if (disposed && !isFlush) return;
        // Convert physical outer bounds to logical values for storage
        // (see applySavedWindowBounds); round to whole units.
        const scaleFactor = await appWindow.scaleFactor();
        const logicalSize = size.toLogical(scaleFactor);
        const logicalPosition = position.toLogical(scaleFactor);
        if (disposed && !isFlush) return;
        const patch: SettingsPatch = {
          window_width: Math.round(logicalSize.width),
          window_height: Math.round(logicalSize.height),
          window_left: Math.round(logicalPosition.x),
          window_top: Math.round(logicalPosition.y),
        };
        const updated = await api.updateSettings(patch); // which fields update_settings accepts
        boundsErrorReported = false;
        if (!disposed) setSettings(updated);
      } catch (error) {
        if (!disposed && !boundsErrorReported) {
          boundsErrorReported = true;
          pushError(`Could not save window bounds. ${errorMessage(error)}`);
        }
      }
    }

    function schedulePersistBounds() {
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => void persistBounds(), 500); // C# WPF Delay=500 parity
    }

    async function subscribe() {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const appWindow = getCurrentWindow();
      const [unlistenResize, unlistenMoved] = await Promise.all([
        appWindow.onResized(() => schedulePersistBounds()),
        appWindow.onMoved(() => schedulePersistBounds()),
      ]);
      if (disposed) {
        unlistenResize();
        unlistenMoved();
      } else {
        unlisteners = [unlistenResize, unlistenMoved];
      }
    }

    void subscribe().catch((error: unknown) => pushError(`Could not track window bounds. ${errorMessage(error)}`));
    return () => {
      // Flush a pending debounced save so a final move/resize inside
      // the 500ms window is not lost on unmount (Task 9).
      const hadPending = timer !== null;
      disposed = true;
      if (timer !== null) {
        window.clearTimeout(timer);
        timer = null;
      }
      if (hadPending) void persistBounds(true);
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [pushError]);

  // Keep account filter valid when accounts change (C# `beforeYoutubeAccountDelete`).
  useEffect(() => {
    if (accountFilter !== null && !accounts.some((account) => account.guid === accountFilter)) {
      setAccountFilter(null);
    }
  }, [accounts, accountFilter]);

  // Keep template/playlist selections valid under the account filter:
  // fall back to the first visible item (C# selection-on-filter-change).
  useEffect(() => {
    const visible = filterTemplatesByAccount(templates, accountFilter);
    if (selectedTemplateGuid === null || !visible.some((template) => template.guid === selectedTemplateGuid)) {
      const first = visible[0]?.guid ?? null;
      if (first !== selectedTemplateGuid) setSelectedTemplateGuid(first);
    }
  }, [templates, accountFilter, selectedTemplateGuid]);

  useEffect(() => {
    const visible = filterPlaylistsByAccount(playlists, accountFilter);
    if (selectedPlaylistId === null || !visible.some((playlist) => playlist.id === selectedPlaylistId)) {
      const first = visible[0]?.id ?? null;
      if (first !== selectedPlaylistId) setSelectedPlaylistId(first);
    }
  }, [playlists, accountFilter, selectedPlaylistId]);

  // Account-scoped derivation (`filterUploadsByAccount`, `filterTemplatesByAccount`,
  // `filterPlaylistsByAccount` in logic.ts); rendered screens (Tasks 7-8) reuse it.
  const filteredUploads = filterUploadsByAccount(uploads, accountFilter);
  const filteredTemplates = filterTemplatesByAccount(templates, accountFilter);
  const filteredPlaylists = filterPlaylistsByAccount(playlists, accountFilter);

  const screen = TAB_SCREENS[activeTab] ?? TAB_SCREENS[0];
  const tabName = MAIN_TABS[activeTab]?.name ?? "UPLOAD";

  return (
    <div className="app">
      <a className="skip-link" href="#main" data-drawer-background>
        Skip to content
      </a>

      <header className="app-header" data-drawer-background>
        <h1 className="app-title">{APP_TITLE}</h1>
      </header>

      <Ribbon
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        appStatus={appStatus}
        resumeUploads={resumeUploads}
        onResumeUploadsChange={handleResumeUploadsChange}
        onStartUploads={() => void startUploads()}
        onStopUploads={() => void stopUploads()}
        onAddFiles={() => void pickAndAddFiles()}
        canAddFiles={resolveFallbackAccountId(accounts, accountFilter) !== null}
        onToggleDrawer={() => setDrawerOpen((open) => !open)}
        drawerOpen={drawerOpen}
        onRemoveFinishedUploads={() => void removeFinishedUploads()}
        keepLastUploadPerTemplate={settings?.keep_last_upload_per_template ?? false}
        onKeepLastUploadPerTemplateChange={(value) => void applySettingsPatch({ keep_last_upload_per_template: value })}
        accounts={accounts}
        accountFilter={accountFilter}
        onAccountFilterChange={setAccountFilter}
        onNewAccount={() => setNewAccountOpen(true)}
        templates={templates}
        selectedTemplateGuid={selectedTemplateGuid}
        onSelectedTemplateChange={setSelectedTemplateGuid}
        onNewTemplate={() => setNewTemplateOpen(true)}
        playlists={playlists}
        selectedPlaylistId={selectedPlaylistId}
        onSelectedPlaylistChange={setSelectedPlaylistId}
        onImportPlaylists={() => setPlaylistImportOpen(true)}
        onCreatePlaylist={() => setPlaylistCreateOpen(true)}
        onSetPlaylists={() => void runSetPlaylists()}
        setPlaylistsBusy={setPlaylistsBusy}
        autoSetPlaylists={settings?.auto_set_playlists ?? false}
        onAutoSetPlaylistsChange={(value) => void applySettingsPatch({ auto_set_playlists: value })} // persisted; 12h scheduler reacts via update_settings
        onOpenAbout={() => setDialog("about")}
        onOpenDonate={() => setDialog("donate")}
        onOpenScheduleOverview={() => setDialog("schedule")}
      />

      <div className="app-body">
        {drawerOpen ? (
          <AdvancedDrawer
            open={drawerOpen}
            onClose={() => setDrawerOpen(false)}
            templates={templates}
            accounts={accounts}
            accountFilter={accountFilter}
            keepLastUploadPerTemplateSide={settings?.keep_last_upload_per_template_side ?? false}
            onKeepLastUploadPerTemplateSideChange={(value) => void applySettingsPatch({ keep_last_upload_per_template_side: value })}
            onError={pushError}
            onInfo={(message) => pushToast("info", message)}
            onRefresh={async () => {
              await refresh();
            }}
          />
        ) : null}

        <main id="main" className="app-main" data-loaded={loaded} tabIndex={-1} data-drawer-background>
          {/* Each tab's `aria-controls` (Ribbon) targets this section;
              only the active tab's panel is mounted (automatic
              activation), replaced by the real screens in Tasks 7-8. */}
          <section
            // The placeholder card style is only for the VIDUP tab's
            // static note; real screens must not inherit its 60ch
            // box-in-a-box constraint (Task 9).
            className={activeTab === 4 ? "screen-placeholder" : "screen"}
            role="tabpanel"
            id={`tab-panel-${activeTab}`}
            aria-labelledby={`tab-${activeTab}`}
            tabIndex={0}
            data-tab={tabName}
          >
            {activeTab === 0 ? (
              <UploadScreen
                uploads={uploads}
                overlays={uploadOverlays}
                templates={templates}
                playlists={playlists}
                accounts={accounts}
                accountFilter={accountFilter}
                resumeUploads={resumeUploads}
                onReplaceUpload={replaceUpload}
                onRemoveUpload={removeUpload}
                onReorderUploads={reorderUploadsLocal}
                onError={pushError}
              />
            ) : activeTab === 1 ? (
              <TemplateScreen
                templates={templates}
                playlists={playlists}
                accounts={accounts}
                accountFilter={accountFilter}
                selectedGuid={selectedTemplateGuid}
                onSelectGuid={setSelectedTemplateGuid}
                onReplaceTemplate={replaceTemplate}
                onRemoveTemplate={removeTemplate}
                onRefresh={() => void refresh()}
                onNewTemplate={() => setNewTemplateOpen(true)}
                onError={pushError}
                onInfo={(message) => pushToast("info", message)}
              />
            ) : activeTab === 2 ? (
              <PlaylistScreen
                playlists={playlists}
                accounts={accounts}
                accountFilter={accountFilter}
                selectedId={selectedPlaylistId}
                onSelectId={setSelectedPlaylistId}
                onReplacePlaylist={replacePlaylist}
                onRemovePlaylist={removePlaylist}
                onAddPlaylists={addPlaylistsLocal}
                onRefresh={() => void refresh()}
                importOpen={playlistImportOpen}
                onImportOpenChange={setPlaylistImportOpen}
                createOpen={playlistCreateOpen}
                onCreateOpenChange={setPlaylistCreateOpen}
                onError={pushError}
                onInfo={(message) => pushToast("info", message)}
              />
            ) : activeTab === 3 ? (
              <SettingsScreen
                accounts={accounts}
                focusedAccountGuid={focusedAccountGuid}
                settings={settings}
                uploads={uploads}
                templates={templates}
                playlists={playlists}
                onReplaceAccount={replaceAccount}
                onSettingsPatch={applySettingsPatch}
                onRefresh={() => void refresh()}
                onError={pushError}
                onInfo={(message) => pushToast("info", message)}
              />
            ) : (
              <>
                <h2 id="screen-heading">{screen.heading}</h2>
                <p>{screen.note}</p>
                <p className="field-hint tabular-nums">
                  {filteredUploads.length} uploads · {filteredTemplates.length} templates · {filteredPlaylists.length} playlists match current account filter.
                </p>
              </>
            )}
          </section>
        </main>
      </div>

      <StatusBar
        appStatus={appStatus}
        sessionResult={sessionResult}
        accounts={accounts}
        accountFilter={accountFilter}
        onAccountFilterChange={setAccountFilter}
        postUploadAction={postUploadAction}
        onPostUploadActionChange={handlePostUploadActionChange} // session-only, mirrored to server
        postponePostUploadAction={postponePostUploadAction} // session-only, mirrored to server
        onPostponePostUploadActionChange={handlePostponePostUploadActionChange}
        postponeProcessName={settings?.postpone_post_upload_action_process_name ?? ""}
        onPostponeProcessNamePersist={(name) => void applySettingsPatch({ postpone_post_upload_action_process_name: name })} // persisted
        uploads={uploads}
        resumeUploads={resumeUploads}
        stats={stats}
        networkPackageSizeInBytes={settings?.network_package_size_in_bytes ?? 0}
        onError={pushError}
        autoSettingPlaylists={autoSettingPlaylists}
        autoSettingPlaylistsMessage={autoSettingPlaylistsMessage}
        autoSettingPlaylistsSuccess={autoSettingPlaylistsSuccess}
      />

      {/* ConfirmDialog base + About/Donate (VIDUP tab); ConfirmDialog also used by AdvancedDrawer. */}
      <ConfirmDialog
        open={dialog === "about"}
        title="About"
        message={<AboutContent />}
        confirmLabel="Close"
        showCancel={false}
        onConfirm={() => setDialog(null)}
        onCancel={() => setDialog(null)}
      />
      <ConfirmDialog
        open={dialog === "donate"}
        title="Donate"
        message={<DonateContent />}
        confirmLabel="Close"
        showCancel={false}
        onConfirm={() => setDialog(null)}
        onCancel={() => setDialog(null)}
      />
      {/* Account filter shared with the status bar, read at open time. */}
      <ScheduleOverviewDialog
        open={dialog === "schedule"}
        accountFilter={accountFilter}
        onClose={() => setDialog(null)}
      />

      <NewTemplateDialog
        open={newTemplateOpen}
        accounts={accounts}
        templates={templates}
        accountFilter={accountFilter}
        onClose={() => setNewTemplateOpen(false)}
        onCreated={(view) => {
          replaceTemplate(view);
          setSelectedTemplateGuid(view.guid);
          pushToast("success", `Template “${view.name}” created.`);
        }}
        onError={pushError}
      />
      <NewAccountDialog
        open={newAccountOpen}
        onClose={() => setNewAccountOpen(false)}
        onCreated={(view) => {
          replaceAccount(view);
          setFocusedAccountGuid(view.guid);
          pushToast("success", `Account “${view.name}” added. Sign in under Settings → YouTube accounts.`);
        }}
        onError={pushError}
      />
      <ConfirmDialog
        open={autoSetResult !== null}
        title="Set playlists finished with problems"
        message={
          autoSetResult ? (
            <ul>
              {autoSetResult.messages.map((message, index) => (
                <li key={`${message.code}-${index}`}>
                  <strong>{message.code}:</strong> {message.message}
                </li>
              ))}
            </ul>
          ) : (
            ""
          )
        }
        confirmLabel="Close"
        showCancel={false}
        onConfirm={() => setAutoSetResult(null)}
        onCancel={() => setAutoSetResult(null)}
      />

      <Toast toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}

