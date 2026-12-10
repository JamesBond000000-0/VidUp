import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import * as api from "../api";
import type { UnlistenFn } from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { UploadList } from "../components/UploadList";
import { errorMessage, filterUploadsByAccount, type AccountFilter } from "../logic";
import type {
  AccountView,
  PlaylistView,
  TemplateView,
  UploadPatch,
  UploadTemplateAttribute,
  UploadView,
  UplStatus,
  Uuid,
} from "../types";

/** Render-time overlay for live per-upload events; the DTO objects stay untouched. */
interface UploadOverlay {
  status?: UplStatus;
  bytes_sent?: number;
  has_resumable_session?: boolean;
}

export interface UploadScreenProps {
  /** Full upload list in persisted order (App state). */
  uploads: UploadView[];
  /** Increments on every full state reload; clears event overlays. */
  uploadsVersion: number;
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
 * a status block. Owns the per-upload event overlays and the upload
 * command invocations; App keeps the authoritative upload list and is
 * updated from every returned `UploadView` DTO.
 */
export function UploadScreen(props: UploadScreenProps) {
  const {
    uploads,
    uploadsVersion,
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

  // ------------------------------------------------------------------
  // Live per-upload overlays (bytes-sent/status), merged at render
  // ------------------------------------------------------------------

  const [overlays, setOverlays] = useState<Record<Uuid, UploadOverlay>>({});
  const pendingOverlaysRef = useRef<Record<Uuid, UploadOverlay>>({});
  const frameRef = useRef<number | null>(null);

  /** Coalesce high-volume bytes-sent events to one state update per frame. */
  const enqueueOverlay = useCallback((guid: Uuid, patch: UploadOverlay) => {
    pendingOverlaysRef.current[guid] = { ...pendingOverlaysRef.current[guid], ...patch };
    if (frameRef.current !== null) return;
    frameRef.current = window.requestAnimationFrame(() => {
      frameRef.current = null;
      const pending = pendingOverlaysRef.current;
      pendingOverlaysRef.current = {};
      setOverlays((current) => {
        const next = { ...current };
        for (const [pendingGuid, pendingPatch] of Object.entries(pending)) {
          next[pendingGuid] = { ...next[pendingGuid], ...pendingPatch };
        }
        return next;
      });
    });
  }, []);

  useEffect(
    () => () => {
      if (frameRef.current !== null) window.cancelAnimationFrame(frameRef.current);
    },
    [],
  );

  // A full reload brings authoritative DTOs; drop the overlays then.
  useEffect(() => {
    pendingOverlaysRef.current = {};
    setOverlays({});
  }, [uploadsVersion]);

  useEffect(() => {
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];
    async function subscribe() {
      const registrations = await Promise.all([
        api.onUploadStarting((payload) => enqueueOverlay(payload.upload_guid, { status: "Uploading" })),
        api.onUploadFinished((payload) => enqueueOverlay(payload.upload_guid, { status: "Finished" })),
        api.onUploadBytesSent((payload) => enqueueOverlay(payload.upload_guid, { bytes_sent: payload.bytes_sent })),
        api.onResumableSessionUriSet((payload) =>
          enqueueOverlay(payload.upload_guid, { has_resumable_session: true }),
        ),
      ]);
      if (disposed) registrations.forEach((unlisten) => unlisten());
      else unlisteners.push(...registrations);
    }
    void subscribe().catch(() => {
      // Overlays are best-effort; the shell reports session-level event failures.
    });
    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [enqueueOverlay]);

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
