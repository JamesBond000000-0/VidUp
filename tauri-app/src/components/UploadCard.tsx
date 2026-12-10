import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import type { DragEvent, ReactNode } from "react";
import { AlertTriangle, GripVertical, MoreVertical, RefreshCw } from "lucide-react";

import * as api from "../api";
import {
  DESCRIPTION_LIMIT,
  QUARTER_HOUR_VALUES,
  TAGS_LIMIT,
  TITLE_LIMIT,
  YOUTUBE_INVALID_CHARS_MESSAGE,
  canVerifyUpload,
  formatNaiveDateTime,
  formatUploadedTotal,
  hasYoutubeInvalidChars,
  latestStatusInformation,
  naiveDateTimeDate,
  naiveDateTimeTime,
  parseTagsRaw,
  resetPublishAtValue,
  shouldAdoptServerValue,
  statusInformationText,
  uploadStatusColorKind,
  uploadStatusLabel,
} from "../logic";
import type {
  AccountView,
  BulkTemplateSelector,
  PlaylistView,
  TemplateView,
  UploadPatch,
  UploadTemplateAttribute,
  UploadView,
  Uuid,
} from "../types";
import { CharCounter } from "./CharCounter";
import { PathField } from "./PathField";
import {
  AccountSelect,
  CategorySelect,
  LanguageSelect,
  PlaylistSelect,
  TemplateSelect,
  VisibilitySelect,
} from "./Selectors";

export interface UploadCardDragHandleProps {
  draggable: true;
  onDragStart: (event: DragEvent<HTMLElement>) => void;
  onDragEnd: () => void;
}

export interface UploadCardProps {
  upload: UploadView;
  accounts: AccountView[];
  templates: TemplateView[];
  playlists: PlaylistView[];
  /** C# `resumeUploads`: participates in the Stopped/Failed status colour only. */
  resumeUploads: boolean;
  canMoveUp: boolean;
  canMoveDown: boolean;
  /** Invoke `update_upload`; the screen replaces the DTO entry on success. */
  onPatch: (guid: Uuid, patch: UploadPatch) => Promise<void>;
  /** Invoke `apply_template_to_upload` (template selection change). */
  onApplyTemplate: (guid: Uuid, templateGuid: Uuid) => Promise<void>;
  /** Invoke `reset_upload_to_template` (per-attribute reset buttons). */
  onResetAttribute: (guid: Uuid, attribute: UploadTemplateAttribute) => Promise<void>;
  /** Invoke `reset_upload_status` (kebab Reset State). */
  onResetStatus: (guid: Uuid) => Promise<void>;
  /** Invoke `set_upload_status(Paused)` (kebab Pause). */
  onPause: (guid: Uuid) => Promise<void>;
  /** Ask the screen to confirm + delete. */
  onRequestDelete: (upload: UploadView) => void;
  /** Keyboard alternative for drag reorder (single-pointer alternative, 2.5.7). */
  onMoveUp: (guid: Uuid) => void;
  onMoveDown: (guid: Uuid) => void;
  onError: (message: string) => void;
  dragHandleProps: UploadCardDragHandleProps;
}

// ---------------------------------------------------------------------------
// Banner image (get_render_image blob; object URL revoked on replace/unmount)
// ---------------------------------------------------------------------------

function useUploadBanner(upload: UploadView, templateImagePath: string | null): string | null {
  const [url, setUrl] = useState<string | null>(null);
  const urlRef = useRef<string | null>(null);

  const replaceUrl = useCallback((next: string | null) => {
    if (urlRef.current !== null) URL.revokeObjectURL(urlRef.current);
    urlRef.current = next;
    setUrl(next);
  }, []);

  // Template image path is a dependency so editing the template's
  // banner re-renders this card's banner (Task 7 minor, Task 9 fix).
  useEffect(() => {
    let cancelled = false;
    api
      .getRenderImagePngBlob({ kind: "upload", guid: upload.guid })
      .then((blob) => {
        if (!cancelled) replaceUrl(URL.createObjectURL(blob));
      })
      .catch(() => {
        // Neutral placeholder; no per-card error toast spam.
        if (!cancelled) replaceUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [upload.guid, upload.thumbnail_file_path, upload.template_id, templateImagePath, replaceUrl]);

  useEffect(
    () => () => {
      if (urlRef.current !== null) {
        URL.revokeObjectURL(urlRef.current);
        urlRef.current = null;
      }
    },
    [],
  );

  return url;
}

// ---------------------------------------------------------------------------
// Debounced text field (local draft; 500ms then commit)
// ---------------------------------------------------------------------------

/**
 * Keeps a local draft while the user types and commits it after
 * `delay` ms (controller ruling 2: text edits debounce 500ms, selects
 * and toggles invoke promptly). Server values are adopted when the
 * draft is untouched, already equal, or equal to the value last
 * committed (the server may normalize it, e.g. a blank title becomes the
 * file-name stem). `cancel` drops a pending commit and reverts to the
 * last server value; it is called before a prompt command for the field
 * and automatically when `locked` (ControlsEnabled) turns false.
 */
function useDebouncedField(
  serverValue: string,
  commit: (value: string) => void,
  options: { delay?: number; locked?: boolean } = {},
): [string, (value: string) => void, () => void] {
  const { delay = 500, locked = false } = options;
  const [draft, setDraft] = useState(serverValue);
  const draftRef = useRef(serverValue);
  const lastServerRef = useRef(serverValue);
  const lastCommittedRef = useRef<string | null>(null);
  const timerRef = useRef<number | null>(null);
  const commitRef = useRef(commit);
  commitRef.current = commit;

  const cancel = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    lastCommittedRef.current = null;
    draftRef.current = lastServerRef.current;
    setDraft(lastServerRef.current);
  }, []);

  useEffect(() => {
    const currentDraft = draftRef.current;
    if (shouldAdoptServerValue(currentDraft, lastServerRef.current, serverValue, lastCommittedRef.current)) {
      lastCommittedRef.current = null;
      draftRef.current = serverValue;
      setDraft(serverValue);
    }
    lastServerRef.current = serverValue;
  }, [serverValue]);

  // ControlsEnabled flipped false: an unsavable pending edit must not fire.
  useEffect(() => {
    if (locked) cancel();
  }, [locked, cancel]);

  useEffect(
    () => () => {
      // Flush a pending edit on unmount (e.g. immediate tab switch)
      // instead of silently dropping it (Task 9).
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
        if (draftRef.current !== lastServerRef.current && draftRef.current !== lastCommittedRef.current) {
          lastCommittedRef.current = draftRef.current;
          commitRef.current(draftRef.current);
        }
      }
    },
    [],
  );

  const change = useCallback(
    (value: string) => {
      draftRef.current = value;
      setDraft(value);
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null;
        lastCommittedRef.current = draftRef.current;
        commitRef.current(draftRef.current);
      }, delay);
    },
    [delay],
  );

  return [draft, change, cancel];
}

// ---------------------------------------------------------------------------
// Small building blocks
// ---------------------------------------------------------------------------

function ResetToTemplateButton({
  label,
  disabled,
  onClick,
}: {
  label: string;
  disabled: boolean;
  onClick: () => void;
}) {
  const action = `Reset ${label} to template value`;
  return (
    <button
      type="button"
      className="icon-btn upload-reset-btn"
      aria-label={action}
      title={`${action}.`}
      disabled={disabled}
      onClick={onClick}
    >
      <RefreshCw aria-hidden="true" strokeWidth={1.5} size={14} />
    </button>
  );
}

function TextFieldHead({
  label,
  htmlFor,
  reset,
  counter,
}: {
  label: string;
  htmlFor: string;
  reset?: ReactNode;
  counter?: ReactNode;
}) {
  return (
    <div className="upload-field-head">
      {reset}
      <label className="field-label" htmlFor={htmlFor}>
        {label}
      </label>
      {counter ? <span className="upload-field-counter">{counter}</span> : null}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Card
// ---------------------------------------------------------------------------

/**
 * One upload card, transcribed from C# `UploadControl.xaml` +
 * `UploadViewModel`. Field enable rules: edit controls follow
 * `ControlsEnabled` (no resumable session); the kebab keeps its own
 * C# rules (Reset State also needs a verifiable upload, Pause/Delete
 * need status != Uploading, remove-combo items need `ControlsEnabled`).
 */
export function UploadCard(props: UploadCardProps) {
  const {
    upload,
    accounts,
    templates,
    playlists,
    resumeUploads,
    canMoveUp,
    canMoveDown,
    onPatch,
    onApplyTemplate,
    onResetAttribute,
    onResetStatus,
    onPause,
    onRequestDelete,
    onMoveUp,
    onMoveDown,
    onError,
    dragHandleProps,
  } = props;

  const baseId = useId();
  const titleId = `${baseId}-title`;
  const descriptionId = `${baseId}-description`;
  const tagsId = `${baseId}-tags`;

  const cardTemplate = upload.template_id
    ? (templates.find((candidate) => candidate.guid === upload.template_id) ?? null)
    : null;
  const bannerUrl = useUploadBanner(upload, cardTemplate?.image_file_path ?? null);
  const controlsEnabled = !upload.has_resumable_session;

  // Serializes this card's mutations so DTO replies apply in order
  // (each reply is a full UploadView snapshot).
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const enqueue = useCallback((operation: () => Promise<void>) => {
    queueRef.current = queueRef.current.then(operation, operation);
  }, []);

  const commitTitle = useCallback(
    (value: string) => {
      if (hasYoutubeInvalidChars(value)) return;
      enqueue(() => onPatch(upload.guid, { title: value }));
    },
    [enqueue, onPatch, upload.guid],
  );
  const commitDescription = useCallback(
    (value: string) => {
      if (hasYoutubeInvalidChars(value)) return;
      enqueue(() => onPatch(upload.guid, { description: value }));
    },
    [enqueue, onPatch, upload.guid],
  );
  const commitTags = useCallback(
    (value: string) => {
      if (hasYoutubeInvalidChars(value)) return;
      enqueue(() => onPatch(upload.guid, { tags: parseTagsRaw(value) }));
    },
    [enqueue, onPatch, upload.guid],
  );

  const [titleDraft, changeTitle, cancelTitle] = useDebouncedField(upload.title, commitTitle, {
    locked: !controlsEnabled,
  });
  const [descriptionDraft, changeDescription, cancelDescription] = useDebouncedField(
    upload.description ?? "",
    commitDescription,
    { locked: !controlsEnabled },
  );
  const [tagsDraft, changeTags, cancelTags] = useDebouncedField(upload.tags.join(","), commitTags, {
    locked: !controlsEnabled,
  });

  const titleInvalid = hasYoutubeInvalidChars(titleDraft);
  const descriptionInvalid = hasYoutubeInvalidChars(descriptionDraft);
  const tagsInvalid = hasYoutubeInvalidChars(tagsDraft);

  // --- kebab menu ---
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDetailsElement>(null);
  const menuTriggerRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    function handlePointerDown(event: PointerEvent) {
      if (menuRef.current && !menuRef.current.contains(event.target as Node)) setMenuOpen(false);
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setMenuOpen(false);
        menuTriggerRef.current?.focus();
      }
    }
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [menuOpen]);

  function runMenuAction(action: () => void) {
    setMenuOpen(false);
    action();
    // Closing hides the focused menu item; return focus to the
    // trigger (Task 9). A confirm dialog opened by the action
    // reclaims focus in its own open effect.
    menuTriggerRef.current?.focus();
  }

  // --- enable rules (C# UploadViewModel) ---
  const stateCommandsEnabled = upload.status !== "Uploading";
  const resetStateEnabled = stateCommandsEnabled && canVerifyUpload(upload);
  const canResetToTemplate = controlsEnabled && upload.template_id !== null;

  const commitPatch = useCallback(
    (patch: UploadPatch) => {
      enqueue(() => onPatch(upload.guid, patch));
    },
    [enqueue, onPatch, upload.guid],
  );

  function handleTemplateChange(selector: BulkTemplateSelector) {
    if (selector === "All") return;
    if (selector === "None") {
      commitPatch({ template_id: null });
    } else {
      const templateGuid = selector.Guid;
      // Applying a template replaces title/description/tags server-side:
      // never let a pending debounce overwrite the applied values.
      cancelTitle();
      cancelDescription();
      cancelTags();
      enqueue(() => onApplyTemplate(upload.guid, templateGuid));
    }
  }

  function resetAttribute(attribute: UploadTemplateAttribute) {
    // A prompt reset wins over any pending debounced edit of the same field.
    if (attribute === "All" || attribute === "Title") cancelTitle();
    if (attribute === "All" || attribute === "Description") cancelDescription();
    if (attribute === "All" || attribute === "Tags") cancelTags();
    enqueue(() => onResetAttribute(upload.guid, attribute));
  }

  // --- derived display ---
  const headerTitle = titleDraft.length > TITLE_LIMIT ? titleDraft.slice(0, TITLE_LIMIT) : titleDraft;
  const displayTitle = headerTitle || upload.file_path.split(/[\\/]/).pop() || "Untitled upload";

  const template = cardTemplate;
  const showPlaylistHint =
    upload.playlist_id === null &&
    template !== null &&
    template.set_playlist_after_publication &&
    template.playlist_id !== null;

  const account = accounts.find((candidate) => candidate.guid === upload.youtube_account_id) ?? null;
  const accountAuthenticated = account?.is_authenticated ?? false;

  const statusColor = uploadStatusColorKind(upload.status, resumeUploads);
  const statusAnimating = upload.status === "Uploading";

  const latestInfo = latestStatusInformation(upload);
  const latestInfoText = latestInfo ? statusInformationText(latestInfo) : "";

  // --- publish at ---
  const publishAt = upload.publish_at;
  const publishDate = publishAt ? naiveDateTimeDate(publishAt) : "";
  const publishTime = publishAt ? naiveDateTimeTime(publishAt) : "";
  const timeOptions = useMemo(() => {
    if (publishTime === "" || QUARTER_HOUR_VALUES.includes(publishTime)) return QUARTER_HOUR_VALUES;
    return [...QUARTER_HOUR_VALUES, publishTime].sort();
  }, [publishTime]);

  return (
    <article
      className="upload-card"
      aria-labelledby={`${baseId}-card-title`}
      data-controls-enabled={controlsEnabled ? "true" : "false"}
    >
      <header className="upload-card-header">
        {/* Pointer-only drag affordance; Move Up/Down in the kebab menu is
            the single-pointer/keyboard alternative (WCAG 2.5.7). */}
        <span className="upload-drag-handle" title="Drag to reorder upload." aria-hidden="true" {...dragHandleProps}>
          <GripVertical strokeWidth={1.5} size={16} />
        </span>
        <h3 className="upload-card-title" id={`${baseId}-card-title`} title={upload.title}>
          {displayTitle}
        </h3>
        <details className="upload-kebab" ref={menuRef} open={menuOpen}>
          <summary
            ref={menuTriggerRef}
            className="icon-btn upload-kebab-trigger"
            aria-label="Upload actions"
            aria-expanded={menuOpen}
            title="Upload actions"
            onClick={(event) => {
              event.preventDefault();
              setMenuOpen((open) => !open);
            }}
          >
            <MoreVertical aria-hidden="true" strokeWidth={1.5} size={16} />
          </summary>
          <div className="upload-kebab-menu">
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!resetStateEnabled}
              onClick={() => runMenuAction(() => enqueue(() => onResetStatus(upload.guid)))}
            >
              Reset State
            </button>
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!stateCommandsEnabled}
              onClick={() => runMenuAction(() => enqueue(() => onPause(upload.guid)))}
            >
              Pause
            </button>
            <hr className="upload-kebab-separator" />
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!controlsEnabled}
              onClick={() => runMenuAction(() => commitPatch({ template_id: null }))}
            >
              Remove Template
            </button>
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!controlsEnabled}
              onClick={() => runMenuAction(() => commitPatch({ playlist_id: null }))}
            >
              Remove Playlist
            </button>
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!controlsEnabled}
              onClick={() => runMenuAction(() => commitPatch({ video_language: null }))}
            >
              Remove Video Language
            </button>
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!controlsEnabled}
              onClick={() => runMenuAction(() => commitPatch({ description_language: null }))}
            >
              Remove Description Language
            </button>
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!controlsEnabled}
              onClick={() => runMenuAction(() => commitPatch({ category_id: null }))}
            >
              Remove Category
            </button>
            <hr className="upload-kebab-separator" />
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!canMoveUp}
              onClick={() => runMenuAction(() => onMoveUp(upload.guid))}
            >
              Move Up
            </button>
            <button
              type="button"
              className="upload-kebab-item"
              disabled={!canMoveDown}
              onClick={() => runMenuAction(() => onMoveDown(upload.guid))}
            >
              Move Down
            </button>
            <hr className="upload-kebab-separator" />
            <button
              type="button"
              className="upload-kebab-item upload-kebab-danger"
              disabled={!stateCommandsEnabled}
              onClick={() => runMenuAction(() => onRequestDelete(upload))}
            >
              Delete
            </button>
          </div>
        </details>
      </header>

      <div className="upload-banner">
        {bannerUrl ? (
          <img className="upload-banner-image" src={bannerUrl} alt="" />
        ) : (
          <div className="upload-banner-placeholder" aria-hidden="true" />
        )}
      </div>

      <div className="upload-card-body">
        <div className="upload-field">
          <span className="field-label">File</span>
          <p className="upload-file-path" dir="auto">
            {upload.file_path}
          </p>
          {!upload.file_exists ? (
            <p className="upload-file-warning">
              <AlertTriangle aria-hidden="true" strokeWidth={1.5} size={14} />
              File does not exist. Restore it at this path before uploading.
            </p>
          ) : null}
        </div>

        <fieldset className="upload-edit-fields" disabled={!controlsEnabled}>
          <legend className="sr-only">Upload settings</legend>
          {!controlsEnabled ? (
            <p className="upload-locked-hint">Editing is locked while this upload has an active upload session.</p>
          ) : null}

          <div className="upload-field">
            <TextFieldHead
              label="Title"
              htmlFor={titleId}
              reset={
                <ResetToTemplateButton
                  label="title"
                  disabled={!canResetToTemplate}
                  onClick={() => resetAttribute("Title")}
                />
              }
              counter={<CharCounter id={`${titleId}-counter`} value={titleDraft} max={TITLE_LIMIT} />}
            />
            <input
              id={titleId}
              className="field-input"
              type="text"
              value={titleDraft}
              onChange={(event) => changeTitle(event.currentTarget.value)}
              aria-invalid={titleInvalid || undefined}
              aria-describedby={titleInvalid ? `${titleId}-counter ${titleId}-error` : `${titleId}-counter`}
              autoComplete="off"
              title="You can use placeholders #0#, #1#, … in the title."
            />
            {titleInvalid ? (
              <p className="field-error" id={`${titleId}-error`}>
                {YOUTUBE_INVALID_CHARS_MESSAGE}
              </p>
            ) : null}
          </div>

          <PathField
            label="Thumbnail"
            value={upload.thumbnail_file_path}
            kind="image"
            onChange={(value) => commitPatch({ thumbnail_file_path: value })}
            onError={onError}
          />

          <div className="upload-field">
            <TextFieldHead
              label="Description"
              htmlFor={descriptionId}
              reset={
                <ResetToTemplateButton
                  label="description"
                  disabled={!canResetToTemplate}
                  onClick={() => resetAttribute("Description")}
                />
              }
              counter={
                <CharCounter id={`${descriptionId}-counter`} value={descriptionDraft} max={DESCRIPTION_LIMIT} />
              }
            />
            <textarea
              id={descriptionId}
              className="field-input upload-textarea"
              rows={3}
              value={descriptionDraft}
              onChange={(event) => changeDescription(event.currentTarget.value)}
              aria-invalid={descriptionInvalid || undefined}
              aria-describedby={
                descriptionInvalid ? `${descriptionId}-counter ${descriptionId}-error` : `${descriptionId}-counter`
              }
              title="You can use placeholders in the same way as in the title."
            />
            {descriptionInvalid ? (
              <p className="field-error" id={`${descriptionId}-error`}>
                {YOUTUBE_INVALID_CHARS_MESSAGE}
              </p>
            ) : null}
          </div>

          <div className="upload-field">
            <TextFieldHead
              label="Tags"
              htmlFor={tagsId}
              reset={
                <ResetToTemplateButton
                  label="tags"
                  disabled={!canResetToTemplate}
                  onClick={() => resetAttribute("Tags")}
                />
              }
              counter={<CharCounter id={`${tagsId}-counter`} kind="tags" value={tagsDraft} max={TAGS_LIMIT} />}
            />
            <input
              id={tagsId}
              className="field-input"
              type="text"
              value={tagsDraft}
              onChange={(event) => changeTags(event.currentTarget.value)}
              aria-invalid={tagsInvalid || undefined}
              aria-describedby={tagsInvalid ? `${tagsId}-counter ${tagsId}-error` : `${tagsId}-counter`}
              autoComplete="off"
              title="Enter tags comma separated, e.g. 'tag 1,tag 2,tag 3'."
            />
            {tagsInvalid ? (
              <p className="field-error" id={`${tagsId}-error`}>
                {YOUTUBE_INVALID_CHARS_MESSAGE}
              </p>
            ) : null}
          </div>

          <TemplateSelect
            label="Template"
            templates={templates}
            accounts={accounts}
            accountFilter={upload.youtube_account_id}
            value={upload.template_id ? { Guid: upload.template_id } : "None"}
            onChange={handleTemplateChange}
            includeAll={false}
            includeNone
            labelAction={
              <ResetToTemplateButton
                label="all values"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("All")}
              />
            }
          />

          <AccountSelect
            label="YouTube Account"
            accounts={accounts}
            value={upload.youtube_account_id}
            onChange={(value) => {
              if (value !== null) commitPatch({ youtube_account_id: value });
            }}
            includeAll={false}
          />
          {!accountAuthenticated ? (
            <p className="upload-account-warning">
              <AlertTriangle aria-hidden="true" strokeWidth={1.5} size={14} />
              Account is not signed in. Sign in at Settings → YouTube Account.
            </p>
          ) : null}

          <VisibilitySelect
            label="Visibility"
            value={upload.visibility}
            onChange={(value) => commitPatch({ visibility: value })}
            labelAction={
              <ResetToTemplateButton
                label="visibility"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("Visibility")}
              />
            }
          />
          {publishAt !== null ? <p className="field-hint">Publish At keeps visibility Private.</p> : null}

          <div className="upload-field">
            <div className="upload-field-head">
              <ResetToTemplateButton
                label="publish at"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("PublishAt")}
              />
              <label className="toggle">
                <input
                  type="checkbox"
                  checked={publishAt !== null}
                  onChange={(event) =>
                    commitPatch({
                      publish_at: event.currentTarget.checked ? resetPublishAtValue(new Date()) : null,
                    })
                  }
                />
                <span>Publish At</span>
              </label>
            </div>
            <div className="upload-publish-row">
              <input
                type="date"
                className="field-input upload-date-input"
                aria-label="Publish date"
                value={publishDate}
                disabled={publishAt === null}
                onChange={(event) => {
                  const nextDate = event.currentTarget.value;
                  if (!nextDate) {
                    commitPatch({ publish_at: null });
                    return;
                  }
                  commitPatch({ publish_at: `${nextDate}T${publishTime || "00:00"}:00` });
                }}
              />
              <select
                className="field-input upload-time-select"
                aria-label="Publish time"
                value={publishTime}
                disabled={publishAt === null}
                onChange={(event) => {
                  if (!publishDate) return;
                  commitPatch({ publish_at: `${publishDate}T${event.currentTarget.value}:00` });
                }}
              >
                {timeOptions.map((time) => (
                  <option key={time} value={time}>
                    {time}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <PlaylistSelect
            label="Playlist"
            playlists={playlists}
            accounts={accounts}
            accountFilter={upload.youtube_account_id}
            value={upload.playlist_id}
            onChange={(value) => commitPatch({ playlist_id: value })}
            labelAction={
              <ResetToTemplateButton
                label="playlist"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("Playlist")}
              />
            }
          />
          {showPlaylistHint ? <p className="field-hint">Playlist will be set after publication.</p> : null}

          <LanguageSelect
            label="Video Language"
            value={upload.video_language}
            onChange={(value) => commitPatch({ video_language: value })}
            showEnglishOnly
            labelAction={
              <ResetToTemplateButton
                label="video language"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("VideoLanguage")}
              />
            }
          />

          <LanguageSelect
            label="Description Language"
            value={upload.description_language}
            onChange={(value) => commitPatch({ description_language: value })}
            showEnglishOnly
            labelAction={
              <ResetToTemplateButton
                label="description language"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("DescriptionLanguage")}
              />
            }
          />

          <CategorySelect
            label="Category"
            value={upload.category_id}
            onChange={(value) => commitPatch({ category_id: value })}
            labelAction={
              <ResetToTemplateButton
                label="category"
                disabled={!canResetToTemplate}
                onClick={() => resetAttribute("Category")}
              />
            }
          />
        </fieldset>

        <div className="upload-status">
          <div className="upload-status-line">
            <span
              className="upload-status-dot"
              data-color={statusColor}
              data-animating={statusAnimating ? "true" : "false"}
              aria-hidden="true"
            />
            <span className="upload-status-label">{uploadStatusLabel(upload.status)}</span>
            {upload.upload_start ? <span>Started {formatNaiveDateTime(upload.upload_start)}</span> : null}
            {upload.upload_end ? <span>Ended {formatNaiveDateTime(upload.upload_end)}</span> : null}
          </div>
          <div className="upload-status-line">
            <span>Uploaded:</span>
            <span className="tabular-nums">{formatUploadedTotal(upload.bytes_sent, upload.file_length)}</span>
            {upload.file_length > 0 ? (
              <span className="tabular-nums">
                ({Math.min(100, Math.round((upload.bytes_sent / upload.file_length) * 100))}%)
              </span>
            ) : null}
          </div>
          {latestInfo ? (
            <p className="upload-error">
              <AlertTriangle aria-hidden="true" strokeWidth={1.5} size={14} />
              <span className="upload-error-text">{latestInfoText}</span>
            </p>
          ) : null}
        </div>
      </div>
    </article>
  );
}
