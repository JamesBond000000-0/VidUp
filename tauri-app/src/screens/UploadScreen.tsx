import { useCallback, useMemo, useState } from "react";

import * as api from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { UploadList } from "../components/UploadList";
import { errorMessage, filterUploadsByAccount, type AccountFilter } from "../logic";
import type {
  AccountView,
  PlaylistView,
  TemplateView,
  UploadOverlay,
  UploadPatch,
  UploadTemplateAttribute,
  UploadView,
  Uuid,
} from "../types";

export interface UploadScreenProps {
  /** Full upload list in persisted order (App state). */
  uploads: UploadView[];
  /** Live per-upload event overlays owned by the shell (App). */
  overlays: Record<Uuid, UploadOverlay>;
  templates: TemplateView[];
  playlists: PlaylistView[];
  accounts: AccountView[];
  accountFilter: AccountFilter;
  resumeUploads: boolean;
  /** Replace one upload entry with a returned DTO. */
  onReplaceUpload: (view: UploadView) => void;
  /** Drop one upload from App state after a successful delete. */
  onRemoveUpload: (guid: Uuid) => void;
  /** App re-orders its upload list after a successful `reorder_uploads`. */
  onReorderUploads: (orderedGuids: Uuid[]) => void;
  onError: (message: string) => void;
}

/**
 * Uploads screen: cards in persisted order with drag reorder, template
 * and account selectors, debounced text edits, publish-at controls and
 * a status block. App owns the authoritative upload list and the live
 * per-upload overlays (so tab switches never lose them); this screen
 * invokes the commands and replaces entries from every returned
 * `UploadView` DTO.
 */
export function UploadScreen(props: UploadScreenProps) {
  const {
    uploads,
    overlays,
    templates,
    playlists,
    accounts,
    accountFilter,
    resumeUploads,
    onReplaceUpload,
    onRemoveUpload,
    onReorderUploads,
    onError,
  } = props;

  const mergedUploads = useMemo(
    () =>
      uploads.map((upload) => {
        const overlay = overlays[upload.guid];
        return overlay ? { ...upload, ...overlay } : upload;
      }),
    [uploads, overlays],
  );

  const visibleUploads = useMemo(
    () => filterUploadsByAccount(mergedUploads, accountFilter),
    [mergedUploads, accountFilter],
  );

  const fullOrder = useMemo(() => uploads.map((upload) => upload.guid), [uploads]);

  // ------------------------------------------------------------------
  // Commands (DTO replaces the local entry on success)
  // ------------------------------------------------------------------

  const patchUpload = useCallback(
    async (guid: Uuid, patch: UploadPatch) => {
      try {
        onReplaceUpload(await api.updateUpload(guid, patch));
      } catch (error) {
        onError(`Could not update upload. ${errorMessage(error)}`);
      }
    },
    [onError, onReplaceUpload],
  );

  const applyTemplate = useCallback(
    async (guid: Uuid, templateGuid: Uuid) => {
      try {
        onReplaceUpload(await api.applyTemplateToUpload(guid, templateGuid));
      } catch (error) {
        onError(`Could not apply template. ${errorMessage(error)}`);
      }
    },
    [onError, onReplaceUpload],
  );

  const resetAttribute = useCallback(
    async (guid: Uuid, attribute: UploadTemplateAttribute) => {
      try {
        onReplaceUpload(await api.resetUploadToTemplate(guid, attribute));
      } catch (error) {
        onError(`Could not reset to template value. ${errorMessage(error)}`);
      }
    },
    [onError, onReplaceUpload],
  );

  const resetStatus = useCallback(
    async (guid: Uuid) => {
      try {
        onReplaceUpload(await api.resetUploadStatus(guid));
      } catch (error) {
        onError(`Could not reset upload status. ${errorMessage(error)}`);
      }
    },
    [onError, onReplaceUpload],
  );

  const pauseUpload = useCallback(
    async (guid: Uuid) => {
      try {
        onReplaceUpload(await api.setUploadStatus(guid, "Paused"));
      } catch (error) {
        onError(`Could not pause upload. ${errorMessage(error)}`);
      }
    },
    [onError, onReplaceUpload],
  );

  const reorder = useCallback(
    async (orderedGuids: Uuid[]) => {
      try {
        await api.reorderUploads(orderedGuids);
        onReorderUploads(orderedGuids);
      } catch (error) {
        onError(`Could not reorder uploads. ${errorMessage(error)}`);
      }
    },
    [onError, onReorderUploads],
  );

  // ------------------------------------------------------------------
  // Delete confirmation (single-card delete is destructive)
  // ------------------------------------------------------------------

  const [pendingDelete, setPendingDelete] = useState<UploadView | null>(null);

  const confirmDelete = useCallback(() => {
    const target = pendingDelete;
    setPendingDelete(null);
    if (!target) return;
    void api
      .deleteUpload(target.guid)
      .then(() => onRemoveUpload(target.guid))
      .catch((error: unknown) => onError(`Could not delete upload. ${errorMessage(error)}`));
  }, [onError, onRemoveUpload, pendingDelete]);

  // ------------------------------------------------------------------
  // Render
  // ------------------------------------------------------------------

  const filtered = accountFilter !== null;
  const emptyTitle = filtered ? "No uploads for this account" : "No uploads yet";
  const emptyHint = filtered
    ? "Choose All in the account filter to see every upload."
    : accounts.length === 0
      ? "Add a YouTube account first, then add files from the ribbon or drop them here."
      : "Add files from the ribbon, or drop video files anywhere in the window.";

  return (
    <div className="upload-screen">
      <div className="upload-screen-head">
        <h2>Uploads</h2>
        <p className="upload-count">
          Uploads: {visibleUploads.length}
          {filtered ? ` of ${uploads.length} shown` : ""}
        </p>
      </div>

      <UploadList
        uploads={visibleUploads}
        fullOrder={fullOrder}
        onReorder={(orderedGuids) => void reorder(orderedGuids)}
        emptyTitle={emptyTitle}
        emptyHint={emptyHint}
        cardProps={{
          accounts,
          templates,
          playlists,
          resumeUploads,
          onPatch: patchUpload,
          onApplyTemplate: applyTemplate,
          onResetAttribute: resetAttribute,
          onResetStatus: resetStatus,
          onPause: pauseUpload,
          onRequestDelete: setPendingDelete,
          onError,
        }}
      />

      <ConfirmDialog
        open={pendingDelete !== null}
        title="Delete upload?"
        message={
          pendingDelete
            ? `The upload entry for “${pendingDelete.title}” will be removed. The video file stays on disk.`
            : ""
        }
        confirmLabel="Delete upload"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setPendingDelete(null)}
      />
    </div>
  );
}
