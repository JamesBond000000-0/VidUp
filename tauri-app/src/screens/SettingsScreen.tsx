import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Check } from "lucide-react";

import * as api from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { KebabMenu } from "../components/KebabMenu";
import { SelectField } from "../components/Selectors";
import { useDebouncedField } from "../components/useDebouncedField";
import { errorMessage, formatThousands } from "../logic";
import type {
  AccountView,
  CultureView,
  PlaylistView,
  SettingsPatch,
  SettingsView,
  TemplateView,
  UploadView,
  Uuid,
} from "../types";

/** C# `SettingsControl.xaml` revoke-access URL. */
const REVOKE_ACCESS_URL = "https://security.google.com/settings/security/permissions";
const API_REVISION_URL =
  "https://developers.google.com/youtube/v3/revision_history#release_notes_07_28_2020";

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Opens an external http(s) link via the Tauri opener (never replaces the app). */
async function openExternal(url: string): Promise<void> {
  if (!isTauri()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  try {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } catch {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

function parseWholeNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^[+-]?(\d+|\d{1,3}(,\d{3})+)$/.test(trimmed)) return null;
  const value = Number(trimmed.replace(/,/g, ""));
  return Number.isSafeInteger(value) ? value : null;
}

// ---------------------------------------------------------------------------
// Screen
// ---------------------------------------------------------------------------

/**
 * Settings screen: per-account sections (name immediate-save via
 * `update_account_name`, sign-in/out, cascading delete, Google
 * revoke link), general tracing + network package size (kB in the
 * UI, ×1024 to bytes per C# `NetWorkPackageSizeInKiloBytes`),
 * video-language filter (selected cultures fixed on top by
 * `get_cultures`, toggles persist immediately), custom API
 * credentials (client secret write-only: never prefilled, empty
 * means unchanged, explicit Clear sends `""`), and the automation
 * execution delay. Every edit adopts the returned `SettingsView`;
 * token-cache clearing on credential changes is server-side.
 */
export function SettingsScreen(props: {
  accounts: AccountView[];
  /** Newest-created account (C# settings-selected follow); `null` = none yet. */
  focusedAccountGuid: Uuid | null;
  settings: SettingsView | null;
  uploads: UploadView[];
  templates: TemplateView[];
  playlists: PlaylistView[];
  onReplaceAccount: (view: AccountView) => void;
  onSettingsPatch: (patch: SettingsPatch) => Promise<SettingsView | null>;
  onRefresh: () => void;
  onError: (message: string) => void;
  onInfo: (message: string) => void;
}) {
  const { accounts, focusedAccountGuid, settings, uploads, templates, playlists, onReplaceAccount, onSettingsPatch, onRefresh, onError, onInfo } = props;
  const baseId = useId();

  // Scroll-once follow for the newest-created account: the section is
  // scrolled into view (never focused — creation must not steal the
  // dialog's focus return) exactly once per focused guid per mount;
  // later-tab reopen scrolls again only because the screen remounts.
  // The highlight persists until the next creation replaces the guid
  // (or the account is deleted, after which it matches nothing).
  const sectionRefs = useRef(new Map<Uuid, HTMLDivElement | null>());
  const scrolledGuidRef = useRef<Uuid | null>(null);
  useEffect(() => {
    if (focusedAccountGuid === null || scrolledGuidRef.current === focusedAccountGuid) return;
    const section = sectionRefs.current.get(focusedAccountGuid);
    if (!section) return; // accounts not yet carrying the section; retry on accounts change
    scrolledGuidRef.current = focusedAccountGuid;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    section.scrollIntoView({ behavior: reducedMotion ? "auto" : "smooth", block: "nearest" });
  }, [focusedAccountGuid, accounts]);

  const [signingInGuid, setSigningInGuid] = useState<Uuid | null>(null);
  const cancelledSignInsRef = useRef<Set<Uuid>>(new Set());
  const [pendingDelete, setPendingDelete] = useState<AccountView | null>(null);
  const [lastAccountNoticeOpen, setLastAccountNoticeOpen] = useState(false);

  const signIn = useCallback(
    (account: AccountView) => {
      cancelledSignInsRef.current.delete(account.guid);
      setSigningInGuid(account.guid);
      void api
        .signIn(account.guid)
        .then(() => {
          onRefresh();
          onInfo(`Signed in as “${account.name}”.`);
        })
        .catch(() => {
          if (cancelledSignInsRef.current.has(account.guid)) {
            onInfo("Sign-in canceled.");
          } else {
            onError("Sign-in failed. Complete sign-in in the browser window, then try again.");
          }
        })
        .finally(() => {
          setSigningInGuid((current) => (current === account.guid ? null : current));
          cancelledSignInsRef.current.delete(account.guid);
        });
    },
    [onError, onInfo, onRefresh],
  );

  const cancelSignIn = useCallback(
    (account: AccountView) => {
      cancelledSignInsRef.current.add(account.guid);
      void api.cancelSignIn(account.guid).catch(() => undefined);
    },
    [],
  );

  const signOut = useCallback(
    (account: AccountView) => {
      void api
        .signOut(account.guid)
        .then(() => {
          onRefresh();
          onInfo(`Signed out “${account.name}”.`);
        })
        .catch((error: unknown) => onError(`Could not sign out. ${errorMessage(error)}`));
    },
    [onError, onInfo, onRefresh],
  );

  const requestDelete = useCallback(
    (account: AccountView) => {
      if (accounts.length <= 1) {
        setLastAccountNoticeOpen(true);
        return;
      }
      setPendingDelete(account);
    },
    [accounts.length],
  );

  const confirmDelete = useCallback(() => {
    const target = pendingDelete;
    setPendingDelete(null);
    if (!target) return;
    void api
      .deleteAccount(target.guid)
      .then(() => {
        onRefresh();
        onInfo(`Deleted account “${target.name}” and its uploads, templates and playlists.`);
      })
      .catch((error: unknown) => onError(`Could not delete account. ${errorMessage(error)}`));
  }, [onError, onInfo, onRefresh, pendingDelete]);

  const deleteCounts = pendingDelete
    ? {
        uploads: uploads.filter((upload) => upload.youtube_account_id === pendingDelete.guid).length,
        templates: templates.filter((template) => template.youtube_account_id === pendingDelete.guid).length,
        playlists: playlists.filter((playlist) => playlist.account_id === pendingDelete.guid).length,
      }
    : null;

  return (
    <div className="settings-screen">
      <div className="screen-head">
        <h2>Settings</h2>
      </div>

      <fieldset className="form-group">
        <legend>YouTube accounts</legend>
        {accounts.length === 0 ? (
          <p className="field-hint">No YouTube account exists yet. Use “New YT Account” in the ribbon to add one.</p>
        ) : null}
        {accounts.map((account) => (
          <AccountSection
            key={account.guid}
            account={account}
            baseId={`${baseId}-acct-${account.guid}`}
            focused={account.guid === focusedAccountGuid}
            sectionRef={(element) => {
              if (element) sectionRefs.current.set(account.guid, element);
              else sectionRefs.current.delete(account.guid);
            }}
            signingIn={signingInGuid === account.guid}
            onReplaceAccount={onReplaceAccount}
            onSignIn={() => signIn(account)}
            onCancelSignIn={() => cancelSignIn(account)}
            onSignOut={() => signOut(account)}
            onDelete={() => requestDelete(account)}
            onError={onError}
          />
        ))}
      </fieldset>

      {settings === null ? (
        <p className="field-hint">Loading settings…</p>
      ) : (
        <>
          <GeneralSettings settings={settings} baseId={baseId} onSettingsPatch={onSettingsPatch} />
          <LanguageFilterSettings settings={settings} baseId={baseId} onSettingsPatch={onSettingsPatch} />
          <CredentialsSettings settings={settings} baseId={baseId} onSettingsPatch={onSettingsPatch} />
          <AutomationSettings settings={settings} baseId={baseId} onSettingsPatch={onSettingsPatch} />
        </>
      )}

      <ConfirmDialog
        open={pendingDelete !== null}
        title={`Delete account “${pendingDelete?.name ?? ""}”?`}
        message={
          deleteCounts
            ? `All content belonging to this account will be deleted: ${deleteCounts.uploads} uploads, ${deleteCounts.templates} templates and ${deleteCounts.playlists} playlists. This cannot be undone.`
            : ""
        }
        confirmLabel="Delete account"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setPendingDelete(null)}
      />
      <ConfirmDialog
        open={lastAccountNoticeOpen}
        title="Last account"
        message="You cannot delete the last YouTube account; at least one account must be left. Rename or reauthenticate (relink) the account, or add a new account first."
        confirmLabel="Close"
        showCancel={false}
        onConfirm={() => setLastAccountNoticeOpen(false)}
        onCancel={() => setLastAccountNoticeOpen(false)}
      />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Account section
// ---------------------------------------------------------------------------

function AccountSection(props: {
  account: AccountView;
  baseId: string;
  /** Newest-created account: highlighted (outline + text badge, not color-only). */
  focused: boolean;
  sectionRef: (element: HTMLDivElement | null) => void;
  signingIn: boolean;
  onReplaceAccount: (view: AccountView) => void;
  onSignIn: () => void;
  onCancelSignIn: () => void;
  onSignOut: () => void;
  onDelete: () => void;
  onError: (message: string) => void;
}) {
  const { account, baseId, focused, sectionRef, signingIn, onReplaceAccount, onSignIn, onCancelSignIn, onSignOut, onDelete, onError } = props;
  const queueRef = useRef<Promise<void>>(Promise.resolve());

  const commitName = useCallback(
    (value: string) => {
      const guid = account.guid;
      queueRef.current = queueRef.current.then(async () => {
        try {
          onReplaceAccount(await api.updateAccountName(guid, value));
        } catch (error) {
          onError(`Could not save account name. ${errorMessage(error)}`);
        }
      });
    },
    [account.guid, onError, onReplaceAccount],
  );
  const [nameDraft, changeName, , flushName] = useDebouncedField(account.name, commitName);

  return (
    <div ref={sectionRef} className={`account-section${focused ? " account-section-focused" : ""}`}>
      <div className="account-section-head">
        <div className="field account-name-field">
          <label className="field-label" htmlFor={`${baseId}-name`}>
            Name
          </label>
          <input
            id={`${baseId}-name`}
            className="field-input"
            type="text"
            value={nameDraft}
            onChange={(event) => changeName(event.currentTarget.value)}
            onBlur={() => flushName()}
            autoComplete="off"
          />
        </div>
        <span className={`auth-badge${account.is_authenticated ? " auth-badge-on" : ""}`}>
          {account.is_authenticated ? "Signed in" : "Not signed in"}
        </span>
        {focused ? <span className="auth-badge account-section-new-badge">Just added</span> : null}
        <KebabMenu
          label={`Actions for account ${account.name}`}
          items={[
            { key: "revoke", label: "Revoke access on Google…" },
            { key: "delete", label: "Delete account", danger: true, separatorBefore: true },
          ]}
          onSelect={(key) => {
            if (key === "revoke") void openExternal(REVOKE_ACCESS_URL);
            if (key === "delete") onDelete();
          }}
        />
      </div>
      <p className="field-hint account-hint">
        This name is only for display in VidUp. On sign-in, VidUp stores a refresh token. To revoke VidUp's access to
        your Google account completely, use Google's security settings:{" "}
        <a
          href={REVOKE_ACCESS_URL}
          target="_blank"
          rel="noreferrer"
          onClick={(event) => {
            event.preventDefault();
            void openExternal(REVOKE_ACCESS_URL);
          }}
        >
          Revoke VidUp access on Google
        </a>
        .
      </p>
      <div className="account-auth-row">
        {signingIn ? (
          <button type="button" className="btn btn-secondary" onClick={onCancelSignIn} title="Cancel the pending sign-in">
            Cancel sign-in
          </button>
        ) : (
          <button type="button" className="btn btn-primary" onClick={onSignIn}>
            Sign in
          </button>
        )}
        <button
          type="button"
          className="btn btn-secondary"
          disabled={!account.is_authenticated || signingIn}
          title={account.is_authenticated ? "Sign out and delete the stored refresh token" : "Not signed in"}
          onClick={onSignOut}
        >
          Sign out
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// General
// ---------------------------------------------------------------------------

function GeneralSettings(props: {
  settings: SettingsView;
  baseId: string;
  onSettingsPatch: (patch: SettingsPatch) => Promise<SettingsView | null>;
}) {
  const { settings, baseId, onSettingsPatch } = props;
  const kiloBytes = Math.trunc(settings.network_package_size_in_bytes / 1024);

  const commitPackageSize = useCallback(
    (value: string) => {
      const parsed = parseWholeNumber(value);
      if (parsed === null) return; // invalid input keeps the stored value (C# TryParse guard)
      void onSettingsPatch({ network_package_size_in_bytes: parsed * 1024 });
    },
    [onSettingsPatch],
  );
  const [packageDraft, changePackage, , flushPackage] = useDebouncedField(
    formatThousands(kiloBytes),
    commitPackageSize,
  );

  return (
    <fieldset className="form-group">
      <legend>General</legend>
      <label className="toggle">
        <input
          type="checkbox"
          checked={settings.trace}
          onChange={(event) => void onSettingsPatch({ trace: event.currentTarget.checked })}
        />
        <span>Enable tracing</span>
      </label>
      <p className="field-hint">Trace information in Documents\VidUp\trace.txt may contain useful information on problems.</p>

      <SelectField
        label="Trace level"
        value={settings.trace_level}
        onChange={(value) =>
          void onSettingsPatch({ trace_level: value as SettingsView["trace_level"] })
        }
        options={[
          { value: "Normal", label: "Normal" },
          { value: "Detailed", label: "Detailed" },
        ]}
      />
      <p className="field-hint">Detailed logs also every serialization.</p>

      <div className="field">
        <label className="field-label" htmlFor={`${baseId}-package`}>
          Network package size <span className="field-unit">(kB)</span>
        </label>
        <input
          id={`${baseId}-package`}
          className="field-input small-number-input tabular-nums"
          type="text"
          inputMode="numeric"
          value={packageDraft}
          onChange={(event) => changePackage(event.currentTarget.value)}
          onBlur={() => flushPackage()}
          aria-describedby={`${baseId}-package-hint`}
          autoComplete="off"
        />
        <span className="field-hint" id={`${baseId}-package-hint`}>
          Minimum 32 kB. Smaller values throttle better but may lower the maximum upload speed. Only powers of two
          are used by the upload client; the real value is shown after the first upload. VidUp's default is 32.
        </span>
      </div>
    </fieldset>
  );
}

// ---------------------------------------------------------------------------
// Video-language filter
// ---------------------------------------------------------------------------

function LanguageFilterSettings(props: {
  settings: SettingsView;
  baseId: string;
  onSettingsPatch: (patch: SettingsPatch) => Promise<SettingsView | null>;
}) {
  const { settings, baseId, onSettingsPatch } = props;
  const [search, setSearch] = useState("");
  const [cultures, setCultures] = useState<CultureView[] | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [pendingName, setPendingName] = useState<string | null>(null);

  const load = useCallback(async (filter: string) => {
    try {
      const result = await api.getCultures(filter === "" ? null : filter);
      setCultures(result);
      setLoadFailed(false);
    } catch {
      setCultures([]);
      setLoadFailed(true);
    }
  }, []);

  // Debounced search (300ms) against get_cultures; selected entries
  // always come first in the response (server ordering).
  useEffect(() => {
    const timer = window.setTimeout(() => void load(search), 300);
    return () => window.clearTimeout(timer);
  }, [load, search]);

  const toggle = useCallback(
    async (culture: CultureView) => {
      setPendingName(culture.name);
      const current = settings.video_languages_filter;
      const next = culture.selected
        ? current.filter((name) => name !== culture.name)
        : [...current, culture.name];
      const updated = await onSettingsPatch({ video_languages_filter: next });
      setPendingName(null);
      if (updated !== null) void load(search);
    },
    [load, onSettingsPatch, search, settings.video_languages_filter],
  );

  return (
    <fieldset className="form-group">
      <legend>Video language filter</legend>
      <p className="field-hint">
        Limit the video-language dropdown to the languages selected here. Nothing selected means no filter at all.
        Selected languages stay fixed at the top of the list.
      </p>
      <div className="field">
        <label className="field-label" htmlFor={`${baseId}-culture-search`}>
          Search
        </label>
        <input
          id={`${baseId}-culture-search`}
          className="field-input"
          type="search"
          value={search}
          onChange={(event) => setSearch(event.currentTarget.value)}
          autoComplete="off"
          placeholder="e.g. english, en-US"
        />
      </div>
      {loadFailed ? <p className="field-error">Could not load languages. Check your connection and try again.</p> : null}
      {cultures === null ? (
        <p className="field-hint">Loading languages…</p>
      ) : cultures.length === 0 ? (
        <p className="field-hint">No languages match this search.</p>
      ) : (
        <ul className="culture-list">
          {cultures.map((culture) => (
            <li key={culture.name}>
              <label className="toggle culture-item">
                <input
                  type="checkbox"
                  checked={culture.selected}
                  // Any in-flight patch disables all toggles: the next
                  // filter is built from the current settings snapshot,
                  // so a rapid second toggle would lose the first (Task 9).
                  disabled={pendingName !== null}
                  onChange={() => void toggle(culture)}
                />
                <span dir="auto">
                  {culture.name} – {culture.english_name}
                </span>
              </label>
            </li>
          ))}
        </ul>
      )}
    </fieldset>
  );
}

// ---------------------------------------------------------------------------
// Custom API credentials
// ---------------------------------------------------------------------------

function CredentialsSettings(props: {
  settings: SettingsView;
  baseId: string;
  onSettingsPatch: (patch: SettingsPatch) => Promise<SettingsView | null>;
}) {
  const { settings, baseId, onSettingsPatch } = props;
  const [secretDraft, setSecretDraft] = useState("");
  const [secretError, setSecretError] = useState<string | null>(null);

  const commitClientId = useCallback(
    (value: string) => void onSettingsPatch({ client_id: value }),
    [onSettingsPatch],
  );
  const [clientIdDraft, changeClientId, , flushClientId] = useDebouncedField(
    settings.client_id ?? "",
    commitClientId,
  );

  async function saveSecret() {
    if (secretDraft === "") {
      setSecretError("Enter a new client secret, or choose Clear client secret to remove the stored one.");
      return;
    }
    setSecretError(null);
    const updated = await onSettingsPatch({ client_secret: secretDraft });
    if (updated !== null) setSecretDraft("");
  }

  return (
    <fieldset className="form-group">
      <legend>YouTube API credentials</legend>
      <p className="field-hint">
        Please note: API credentials created after July 2020 cause uploaded videos to not be made public. See the{" "}
        <a
          href={API_REVISION_URL}
          target="_blank"
          rel="noreferrer"
          onClick={(event) => {
            event.preventDefault();
            void openExternal(API_REVISION_URL);
          }}
        >
          API Revision History
        </a>{" "}
        for details. VidUp's shared API access is limited per day; your own API login (not your YouTube/Google login)
        avoids that limit.
      </p>

      <label className="toggle">
        <input
          type="checkbox"
          checked={settings.use_custom_youtube_api_credentials}
          onChange={(event) =>
            void onSettingsPatch({ use_custom_youtube_api_credentials: event.currentTarget.checked })
          }
        />
        <span>Enable custom credentials</span>
      </label>

      <div className="field">
        <label className="field-label" htmlFor={`${baseId}-client-id`}>
          Client ID
        </label>
        <input
          id={`${baseId}-client-id`}
          className="field-input"
          type="text"
          value={clientIdDraft}
          onChange={(event) => changeClientId(event.currentTarget.value)}
          onBlur={() => flushClientId()}
          autoComplete="off"
          dir="auto"
        />
      </div>

      <div className="field">
        <label className="field-label" htmlFor={`${baseId}-client-secret`}>
          Client secret
        </label>
        <input
          id={`${baseId}-client-secret`}
          className="field-input"
          type="password"
          value={secretDraft}
          onChange={(event) => {
            setSecretDraft(event.currentTarget.value);
            if (event.currentTarget.value !== "") setSecretError(null);
          }}
          autoComplete="new-password"
          aria-describedby={`${baseId}-secret-hint${secretError ? ` ${baseId}-secret-error` : ""}`}
          placeholder={settings.has_client_secret ? "A client secret is saved — enter a new one to replace it" : "Enter the client secret"}
        />
        <span className="field-hint" id={`${baseId}-secret-hint`}>
          The stored secret is never shown. Saving stores the typed value; leaving this empty keeps the stored
          secret unchanged.
        </span>
        {secretError ? (
          <p className="field-error" id={`${baseId}-secret-error`} role="alert">
            {secretError}
          </p>
        ) : null}
        <span className="secret-indicator">
          {settings.has_client_secret ? (
            <>
              <Check aria-hidden="true" strokeWidth={1.5} size={14} /> Client secret saved
            </>
          ) : (
            "No client secret saved"
          )}
        </span>
      </div>

      <div className="form-actions-row">
        <button type="button" className="btn btn-secondary" onClick={() => void saveSecret()}>
          Save client secret
        </button>
        <button
          type="button"
          className="btn btn-secondary"
          disabled={!settings.has_client_secret}
          title={settings.has_client_secret ? "Remove the stored client secret" : "No client secret is stored"}
          onClick={() => {
            setSecretDraft("");
            setSecretError(null);
            void onSettingsPatch({ client_secret: "" });
          }}
        >
          Clear client secret
        </button>
      </div>
    </fieldset>
  );
}

// ---------------------------------------------------------------------------
// Automation delay
// ---------------------------------------------------------------------------

function AutomationSettings(props: {
  settings: SettingsView;
  baseId: string;
  onSettingsPatch: (patch: SettingsPatch) => Promise<SettingsView | null>;
}) {
  const { settings, baseId, onSettingsPatch } = props;

  const commitDelay = useCallback(
    (value: string) => {
      const parsed = parseWholeNumber(value);
      if (parsed === null) return;
      void onSettingsPatch({ automation_delay_in_seconds: parsed });
    },
    [onSettingsPatch],
  );
  const [delayDraft, changeDelay, , flushDelay] = useDebouncedField(
    String(settings.automation_delay_in_seconds),
    commitDelay,
  );

  return (
    <fieldset className="form-group">
      <legend>General automation settings</legend>
      <div className="field">
        <label className="field-label" htmlFor={`${baseId}-auto-delay`}>
          Delay between file executions <span className="field-unit">(seconds)</span>
        </label>
        <input
          id={`${baseId}-auto-delay`}
          className="field-input small-number-input tabular-nums"
          type="text"
          inputMode="numeric"
          value={delayDraft}
          onChange={(event) => changeDelay(event.currentTarget.value)}
          onBlur={() => flushDelay()}
          autoComplete="off"
        />
      </div>
    </fieldset>
  );
}

// ---------------------------------------------------------------------------
// New-account dialog (C# NewYouTubeAccountControl)
// ---------------------------------------------------------------------------

export interface NewAccountDialogProps {
  open: boolean;
  onClose: () => void;
  onCreated: (view: AccountView) => void;
  onError: (message: string) => void;
}

export function NewAccountDialog({ open, onClose, onCreated, onError }: NewAccountDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  const baseId = useId();
  const [name, setName] = useState("");
  const [nameError, setNameError] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      setName("");
      setNameError(false);
      setBusy(false);
      if (!dialog.open) dialog.showModal();
      nameRef.current?.focus();
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open]);

  async function create() {
    if (name.trim() === "") {
      setNameError(true);
      nameRef.current?.focus();
      return;
    }
    setBusy(true);
    try {
      const view = await api.createAccount(name);
      onCreated(view);
      onClose();
    } catch (error) {
      onError(`Could not create account. ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={dialogRef}
      className="dialog"
      aria-labelledby={`${baseId}-title`}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <h2 className="dialog-title" id={`${baseId}-title`}>
        New YouTube account
      </h2>
      <div className="dialog-body">
        <div className="field">
          <label className="field-label" htmlFor={`${baseId}-name`}>
            Account name
          </label>
          <input
            id={`${baseId}-name`}
            ref={nameRef}
            className="field-input"
            type="text"
            value={name}
            onChange={(event) => {
              setName(event.currentTarget.value);
              if (event.currentTarget.value.trim() !== "") setNameError(false);
            }}
            aria-invalid={nameError || undefined}
            aria-describedby={nameError ? `${baseId}-name-error` : undefined}
            autoComplete="off"
            placeholder="My channel"
          />
          {nameError ? (
            <p className="field-error" id={`${baseId}-name-error`} role="alert">
              Enter an account name.
            </p>
          ) : null}
          <span className="field-hint">
            Only for display in VidUp. Sign in afterwards under Settings → YouTube accounts.
          </span>
        </div>
      </div>
      <div className="dialog-actions">
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void create()}>
          Create account
        </button>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={onClose}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
