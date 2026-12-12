import { useEffect, useId, useRef, useState } from "react";

import * as api from "../api";
import { errorMessage, resolveFallbackAccountId, youtubeStatusMessage, type AccountFilter } from "../logic";
import type { AccountView, PlaylistPrivacy, PlaylistView, Uuid } from "../types";
import { SelectField } from "./Selectors";

const PRIVACY_OPTIONS: { value: PlaylistPrivacy; label: string }[] = [
  { value: "public", label: "Public" },
  { value: "unlisted", label: "Unlisted" },
  { value: "private", label: "Private" },
];

export interface CreatePlaylistDialogProps {
  open: boolean;
  accounts: AccountView[];
  accountFilter: AccountFilter;
  onClose: () => void;
  /** Called once the backend registered the new playlist. */
  onCreated: (view: PlaylistView) => void;
}

/**
 * Create-playlist dialog (Phase 7a §4.1; new feature, no C# precedent).
 *
 * The target account is resolved at open time with the import dialog's
 * rule (`resolveFallbackAccountId`: the account filter value, or the
 * first account when the filter is All) and shown as fixed text - no
 * selector. Title is required (trim-blank disables Create), description
 * is optional, privacy defaults to `private` (the safe side: nothing is
 * published by accident). Native `<dialog>`: Escape cancels through
 * `onCancel`, and the browser restores focus to the ribbon trigger.
 *
 * Failures never close the dialog: an auth/quota `status_information`
 * is rendered with the same guidance mapping the import dialog uses,
 * and an invoke rejection (`Err(String)`) is rendered inline as well.
 * Inline is the single report surface for create failures on purpose
 * (no toast), so one failure is never announced twice.
 */
export function CreatePlaylistDialog({
  open,
  accounts,
  accountFilter,
  onClose,
  onCreated,
}: CreatePlaylistDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleRef = useRef<HTMLInputElement>(null);
  const baseId = useId();
  const [accountId, setAccountId] = useState<Uuid | null>(null);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [privacy, setPrivacy] = useState<PlaylistPrivacy>("private");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      // Accounts/account filter are intentionally read at open time
      // only (mirrors ImportPlaylistsDialog).
      setAccountId(resolveFallbackAccountId(accounts, accountFilter));
      setTitle("");
      setDescription("");
      setPrivacy("private");
      setBusy(false);
      setError(null);
      if (!dialog.open) dialog.showModal();
      titleRef.current?.focus();
    } else if (dialog.open) {
      dialog.close();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const accountName = accountId === null ? "" : (accounts.find((account) => account.guid === accountId)?.name ?? "");
  const formValid = title.trim() !== "" && accountId !== null;

  async function submit() {
    if (!formValid || busy || accountId === null) return;
    setBusy(true);
    setError(null);
    try {
      const view = await api.createYoutubePlaylist(
        accountId,
        // Title exactly as entered; the backend registers the request value.
        title,
        // Empty description becomes absent on the wire (backend `Option`).
        description.trim() === "" ? null : description,
        privacy,
      );
      if (view.playlist !== null) {
        onCreated(view.playlist);
        onClose();
      } else if (view.status_information !== null) {
        setError(youtubeStatusMessage(view.status_information));
      } else {
        setError("YouTube returned no playlist. Try again.");
      }
    } catch (invokeError) {
      setError(`Could not create playlist. ${errorMessage(invokeError)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={dialogRef}
      className="dialog dialog-wide"
      aria-labelledby={`${baseId}-title`}
      onCancel={(event) => {
        event.preventDefault();
        // Escape must not close the dialog while the create request is
        // in flight (the Cancel button is disabled for the same reason):
        // a reopen would reset `busy` and allow an interleaved second
        // create. The handler is re-created per render, so this reads
        // the current state.
        if (busy) return;
        onClose();
      }}
    >
      <h2 className="dialog-title" id={`${baseId}-title`}>
        Create playlist
      </h2>
      <div className="dialog-body">
        {accountId !== null ? (
          <div className="field">
            <label className="field-label" htmlFor={`${baseId}-account`}>
              YouTube account
            </label>
            <input id={`${baseId}-account`} className="field-input" type="text" value={accountName} readOnly />
          </div>
        ) : (
          <p className="field-hint">Add a YouTube account first, then create a playlist.</p>
        )}

        <div className="field">
          <label className="field-label" htmlFor={`${baseId}-name`}>
            Title
          </label>
          <input
            id={`${baseId}-name`}
            ref={titleRef}
            className="field-input"
            type="text"
            value={title}
            onChange={(event) => setTitle(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                void submit();
              }
            }}
            required
            aria-describedby={title.trim() === "" ? `${baseId}-name-hint` : undefined}
            autoComplete="off"
          />
          {title.trim() === "" ? (
            <p className="field-hint" id={`${baseId}-name-hint`}>
              Enter a title to create the playlist.
            </p>
          ) : null}
        </div>

        <div className="field">
          <label className="field-label" htmlFor={`${baseId}-description`}>
            Description (optional)
          </label>
          <textarea
            id={`${baseId}-description`}
            className="field-input"
            rows={3}
            value={description}
            onChange={(event) => setDescription(event.currentTarget.value)}
          />
        </div>

        <SelectField
          label="Privacy"
          value={privacy}
          onChange={(next) => setPrivacy(next as PlaylistPrivacy)}
          options={PRIVACY_OPTIONS}
          id={`${baseId}-privacy`}
        />
        <p className="field-hint">Private keeps the playlist hidden on YouTube; you can change it there later.</p>

        {error ? (
          <p className="field-error" role="alert">
            {error}
          </p>
        ) : null}
      </div>
      <div className="dialog-actions">
        <button type="button" className="btn btn-primary" disabled={!formValid || busy} onClick={() => void submit()}>
          Create playlist
        </button>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={onClose}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
