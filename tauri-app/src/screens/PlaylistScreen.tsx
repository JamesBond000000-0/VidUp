import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { Download } from "lucide-react";

import * as api from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { CreatePlaylistDialog } from "../components/CreatePlaylistDialog";
import { KebabMenu } from "../components/KebabMenu";
import { AccountSelect, PlaylistSelect } from "../components/Selectors";
import { useDebouncedField } from "../components/useDebouncedField";
import {
  errorMessage,
  filterPlaylistsByAccount,
  resolveFallbackAccountId,
  youtubeStatusMessage,
  type AccountFilter,
} from "../logic";
import type { AccountView, PlaylistView, Uuid } from "../types";

// ---------------------------------------------------------------------------
// Screen
// ---------------------------------------------------------------------------

/**
 * Playlists screen: one playlist editor (C# `PlaylistControl` /
 * `PlaylistViewModel`) — title commits debounced 500ms via
 * `update_playlist_title` (immediate server save, never per
 * keystroke), id/account read-only, delete behind a confirmation
 * (controller ruling; C# deletes directly). The import and create
 * dialogs live here and are opened from the ribbon.
 */
export function PlaylistScreen(props: {
  playlists: PlaylistView[];
  accounts: AccountView[];
  accountFilter: AccountFilter;
  selectedId: string | null;
  onSelectId: (id: string | null) => void;
  onReplacePlaylist: (view: PlaylistView) => void;
  onRemovePlaylist: (id: string) => void;
  onAddPlaylists: (views: PlaylistView[]) => void;
  onRefresh: () => void;
  importOpen: boolean;
  onImportOpenChange: (open: boolean) => void;
  createOpen: boolean;
  onCreateOpenChange: (open: boolean) => void;
  onError: (message: string) => void;
  onInfo: (message: string) => void;
}) {
  const {
    playlists,
    accounts,
    accountFilter,
    selectedId,
    onSelectId,
    onReplacePlaylist,
    onRemovePlaylist,
    onAddPlaylists,
    onRefresh,
    importOpen,
    onImportOpenChange,
    createOpen,
    onCreateOpenChange,
    onError,
    onInfo,
  } = props;

  const baseId = useId();
  const playlist = playlists.find((candidate) => candidate.id === selectedId) ?? null;
  const filteredCount = filterPlaylistsByAccount(playlists, accountFilter).length;

  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const enqueue = useCallback((operation: () => Promise<void>) => {
    queueRef.current = queueRef.current.then(operation, operation);
  }, []);

  const commitTitle = useCallback(
    (value: string) => {
      if (!playlist) return;
      const id = playlist.id;
      enqueue(async () => {
        try {
          onReplacePlaylist(await api.updatePlaylistTitle(id, value));
        } catch (error) {
          onError(`Could not save playlist title. ${errorMessage(error)}`);
        }
      });
    },
    [enqueue, onError, onReplacePlaylist, playlist],
  );
  const [titleDraft, changeTitle, cancelTitle, flushTitle] = useDebouncedField(
    playlist?.title ?? "",
    commitTitle,
  );

  // Switching playlists drops a pending title draft of the previous one.
  const playlistId = playlist?.id ?? null;
  const firstIdRef = useRef(playlistId);
  useEffect(() => {
    if (firstIdRef.current !== playlistId) {
      firstIdRef.current = playlistId;
      cancelTitle();
    }
  }, [playlistId, cancelTitle]);

  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);

  const confirmDelete = useCallback(() => {
    setConfirmDeleteOpen(false);
    if (!playlist) return;
    const id = playlist.id;
    const title = playlist.title;
    void api
      .deletePlaylist(id)
      .then(() => {
        onRemovePlaylist(id);
        onRefresh(); // uploads/templates lost the playlist link server-side
        onInfo(`Deleted playlist “${title}”.`);
      })
      .catch((error: unknown) => onError(`Could not delete playlist. ${errorMessage(error)}`));
  }, [onError, onInfo, onRefresh, onRemovePlaylist, playlist]);

  const accountName =
    playlist !== null
      ? (accounts.find((account) => account.guid === playlist.account_id)?.name ?? "Unknown account")
      : "";

  return (
    <div className="playlist-screen">
      <div className="screen-head">
        <h2>Playlists</h2>
        <p className="screen-count">
          Playlists: {filteredCount}
          {accountFilter !== null ? ` of ${playlists.length} shown` : ""}
        </p>
      </div>

      <div className="screen-selector-row">
        <PlaylistSelect
          label="Playlist"
          playlists={playlists}
          accounts={accounts}
          accountFilter={accountFilter}
          value={playlist?.id ?? null}
          onChange={onSelectId}
          includeNone={false}
          disabled={playlists.length === 0}
        />
        <button
          type="button"
          className="btn btn-secondary"
          onClick={() => onImportOpenChange(true)}
          disabled={accounts.length === 0}
          title={accounts.length === 0 ? "Add a YouTube account first" : "Import playlists from YouTube"}
        >
          <Download aria-hidden="true" strokeWidth={1.5} size={16} />
          Import playlists
        </button>
      </div>

      {!playlist ? (
        <div className="screen-empty">
          <p className="screen-empty-title">No playlist selected</p>
          <p className="screen-empty-hint">
            {playlists.length === 0
              ? accounts.length === 0
                ? "Add a YouTube account first, then import playlists from YouTube."
                : "Import playlists from YouTube to assign them to templates and uploads."
              : "Choose a playlist above to edit it."}
          </p>
          {accounts.length > 0 ? (
            <button type="button" className="btn btn-primary" onClick={() => onImportOpenChange(true)}>
              Import playlists
            </button>
          ) : null}
        </div>
      ) : (
        <fieldset className="form-group playlist-editor">
          <legend>Playlist settings</legend>
          <div className="playlist-editor-head">
            <span className="sr-only">Playlist actions</span>
            <KebabMenu
              label="Playlist actions"
              items={[{ key: "delete", label: "Delete playlist", danger: true }]}
              onSelect={(key) => {
                if (key === "delete") setConfirmDeleteOpen(true);
              }}
            />
          </div>

          <div className="field">
            <label className="field-label" htmlFor={`${baseId}-title`}>
              Title
            </label>
            <input
              id={`${baseId}-title`}
              className="field-input"
              type="text"
              value={titleDraft}
              onChange={(event) => changeTitle(event.currentTarget.value)}
              onBlur={() => flushTitle()}
              autoComplete="off"
            />
            <span className="field-hint">For display in VidUp; it does not need to match the YouTube playlist title.</span>
          </div>

          <div className="field">
            <label className="field-label" htmlFor={`${baseId}-id`}>
              Playlist ID
            </label>
            <input id={`${baseId}-id`} className="field-input" type="text" value={playlist.id} readOnly dir="auto" />
          </div>

          <div className="field">
            <label className="field-label" htmlFor={`${baseId}-account`}>
              YouTube account
            </label>
            <input id={`${baseId}-account`} className="field-input" type="text" value={accountName} readOnly />
          </div>
        </fieldset>
      )}

      <ConfirmDialog
        open={confirmDeleteOpen}
        title={`Delete playlist “${playlist?.title ?? ""}”?`}
        message="This playlist will be removed from VidUp. Uploads and templates using it will lose the playlist link. The playlist on YouTube itself is not changed. This cannot be undone."
        confirmLabel="Delete playlist"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setConfirmDeleteOpen(false)}
      />

      <ImportPlaylistsDialog
        open={importOpen}
        accounts={accounts}
        accountFilter={accountFilter}
        playlists={playlists}
        onClose={() => onImportOpenChange(false)}
        onAdded={(views) => {
          onAddPlaylists(views);
          onInfo(views.length === 1 ? "Imported 1 playlist." : `Imported ${views.length} playlists.`);
        }}
      />

      <CreatePlaylistDialog
        open={createOpen}
        accounts={accounts}
        accountFilter={accountFilter}
        onClose={() => onCreateOpenChange(false)}
        onCreated={(view) => {
          onAddPlaylists([view]);
          // Follow the created playlist, like the import flow's
          // selection-follow keeps the selection on a visible playlist.
          onSelectId(view.id);
          onInfo(`Created playlist “${view.title}”.`);
        }}
      />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Import dialog (C# NewPlaylistControl / NewPlaylistViewModel, simple form)
// ---------------------------------------------------------------------------

interface ImportPlaylistsDialogProps {
  open: boolean;
  accounts: AccountView[];
  accountFilter: AccountFilter;
  playlists: PlaylistView[];
  onClose: () => void;
  onAdded: (views: PlaylistView[]) => void;
}

function ImportPlaylistsDialog({
  open,
  accounts,
  accountFilter,
  playlists,
  onClose,
  onAdded,
}: ImportPlaylistsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const baseId = useId();
  const [accountId, setAccountId] = useState<Uuid | "">("");
  const [loading, setLoading] = useState(false);
  const [fetched, setFetched] = useState<PlaylistView[] | null>(null);
  const [receiveError, setReceiveError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState(false);

  const fetchFor = useCallback(async (id: Uuid) => {
    setLoading(true);
    setReceiveError(null);
    setActionError(null);
    setFetched(null);
    setChecked(new Set());
    try {
      const view = await api.fetchYoutubePlaylists(id);
      setFetched(view.playlists);
      if (view.status_information !== null) setReceiveError(youtubeStatusMessage(view.status_information));
    } catch (error) {
      setReceiveError(`Playlists could not be received. ${errorMessage(error)}`);
      setFetched([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      const fallback = resolveFallbackAccountId(accounts, accountFilter);
      setAccountId(fallback ?? "");
      setSearch("");
      if (!dialog.open) dialog.showModal();
      if (fallback) void fetchFor(fallback);
      else {
        setFetched([]);
        setReceiveError("Add a YouTube account first, then import its playlists.");
      }
    } else if (dialog.open) {
      dialog.close();
    }
    // accounts/accountFilter intentionally read at open time only
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, fetchFor]);

  // C# excludes every already-registered playlist id, whichever
  // account it belongs to (`PlaylistRibbonViewModel.cs:255` passes the
  // full playlist list; `NewPlaylistViewModel.cs:135` skips ids it contains).
  const registeredIds = useMemo(() => {
    const ids = new Set<string>();
    for (const playlist of playlists) {
      ids.add(playlist.id);
    }
    return ids;
  }, [playlists]);

  const visible = useMemo(() => {
    if (fetched === null) return [];
    // No trim: C# matches the raw search text case-insensitively
    // (`NewPlaylistViewModel.cs:158,169`). Checked items stay visible.
    const searchLower = search.toLowerCase();
    const available = fetched.filter((playlist) => !registeredIds.has(playlist.id));
    const matches = available.filter(
      (playlist) =>
        checked.has(playlist.id) || searchLower === "" || playlist.title.toLowerCase().includes(searchLower),
    );
    const selected = matches.filter((playlist) => checked.has(playlist.id)).sort((a, b) => a.title.localeCompare(b.title));
    const rest = matches.filter((playlist) => !checked.has(playlist.id)).sort((a, b) => a.title.localeCompare(b.title));
    return [...selected, ...rest];
  }, [checked, fetched, registeredIds, search]);

  async function addSelected() {
    // C# ACCEPT is always enabled and simply closes with nothing
    // checked (`NewPlaylistControl.xaml:49`, `PlaylistRibbonViewModel.cs:258-270`).
    // Close without calling the server (which would also be safe with
    // empty ids) so no import toast appears.
    if (checked.size === 0) {
      onClose();
      return;
    }
    if (accountId === "") return;
    setBusy(true);
    setActionError(null);
    try {
      const views = await api.addPlaylists(accountId, [...checked]);
      onAdded(views);
      onClose();
    } catch (error) {
      setActionError(`Could not import playlists. ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={dialogRef}
      className="dialog dialog-wide"
      aria-labelledby={`${baseId}-title`}
      aria-describedby={receiveError ? `${baseId}-receive-error` : undefined}
      onCancel={(event) => {
        event.preventDefault();
        // Same guard as the create dialog: Escape must not close while
        // a request is in flight (Cancel is disabled then too).
        if (busy) return;
        onClose();
      }}
    >
      <h2 className="dialog-title" id={`${baseId}-title`}>
        Import playlists
      </h2>
      <div className="dialog-body">
        <p>Select playlists to use in VidUp:</p>
        <AccountSelect
          label="YouTube account"
          accounts={accounts}
          value={accountId === "" ? null : accountId}
          onChange={(value) => {
            setAccountId(value ?? "");
            if (value) void fetchFor(value);
          }}
          includeAll={false}
        />
        <div className="field">
          <label className="field-label" htmlFor={`${baseId}-search`}>
            Search
          </label>
          <input
            id={`${baseId}-search`}
            className="field-input"
            type="search"
            value={search}
            onChange={(event) => setSearch(event.currentTarget.value)}
            autoComplete="off"
          />
        </div>
        {receiveError ? (
          <p className="field-error" id={`${baseId}-receive-error`} role="alert">
            {receiveError}
          </p>
        ) : null}
        {loading ? <p className="field-hint">Receiving playlists…</p> : null}
        {!loading && fetched !== null && visible.length === 0 ? (
          <p className="field-hint">
            {fetched.length === 0
              ? "No playlists were returned for this account."
              : "No unregistered playlists match the search."}
          </p>
        ) : null}
        <ul className="import-list">
          {visible.map((playlist) => (
            <li key={playlist.id}>
              <label className="toggle import-item">
                <input
                  type="checkbox"
                  checked={checked.has(playlist.id)}
                  onChange={(event) => {
                    setChecked((current) => {
                      const next = new Set(current);
                      if (event.currentTarget.checked) next.add(playlist.id);
                      else next.delete(playlist.id);
                      return next;
                    });
                  }}
                />
                <span dir="auto">{playlist.title}</span>
              </label>
            </li>
          ))}
        </ul>
        {actionError ? (
          <p className="field-error" role="alert">
            {actionError}
          </p>
        ) : null}
      </div>
      <div className="dialog-actions">
        <button type="button" className="btn btn-primary" disabled={busy || loading} onClick={() => void addSelected()}>
          Add selected playlists
        </button>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={onClose}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
