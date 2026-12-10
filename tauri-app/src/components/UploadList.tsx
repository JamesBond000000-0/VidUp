import { useState } from "react";
import type { DragEvent } from "react";

import { dragPermutation, movePermutation } from "../logic";
import type { UploadView, Uuid } from "../types";
import { UploadCard, type UploadCardProps } from "./UploadCard";

const UPLOAD_DRAG_MIME = "text/x-vidup-upload";

export interface UploadListProps {
  /** Filtered uploads in display (persisted) order. */
  uploads: UploadView[];
  /** Full upload order as persisted by App (unfiltered). */
  fullOrder: Uuid[];
  onReorder: (orderedGuids: Uuid[]) => void;
  emptyTitle: string;
  emptyHint: string;
  cardProps: Omit<
    UploadCardProps,
    "upload" | "canMoveUp" | "canMoveDown" | "onMoveUp" | "onMoveDown" | "dragHandleProps"
  >;
}

/**
 * Card list with HTML5 drag-and-drop reorder on the card header handle.
 * Under an account filter the visible cards are a subsequence of the
 * persisted list: the new visible order is computed first, then mapped
 * back into the visible slots so unshown uploads keep their positions.
 * Every reorder sends the FULL list permutation, as `reorder_uploads`
 * requires. Move Up/Down in the kebab is the single-pointer alternative.
 */
export function UploadList({
  uploads,
  fullOrder,
  onReorder,
  emptyTitle,
  emptyHint,
  cardProps,
}: UploadListProps) {
  const [draggedGuid, setDraggedGuid] = useState<Uuid | null>(null);
  const [dropTargetGuid, setDropTargetGuid] = useState<Uuid | null>(null);

  const visibleIds = uploads.map((upload) => upload.guid);

  function beginDrag(event: DragEvent<HTMLElement>, guid: Uuid) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData(UPLOAD_DRAG_MIME, guid);
    setDraggedGuid(guid);
  }

  function endDrag() {
    setDraggedGuid(null);
    setDropTargetGuid(null);
  }

  if (uploads.length === 0) {
    return (
      <div className="upload-empty">
        <p className="upload-empty-title">{emptyTitle}</p>
        <p className="upload-empty-hint">{emptyHint}</p>
      </div>
    );
  }

  return (
    <div className="upload-list" role="list" aria-label="Uploads">
      {uploads.map((upload, index) => (
        <div
          key={upload.guid}
          role="listitem"
          className={dropTargetGuid === upload.guid ? "upload-card-slot upload-card-slot-drop" : "upload-card-slot"}
          onDragOver={(event) => {
            if (!draggedGuid || draggedGuid === upload.guid) return;
            event.preventDefault();
            event.dataTransfer.dropEffect = "move";
            if (dropTargetGuid !== upload.guid) setDropTargetGuid(upload.guid);
          }}
          onDragLeave={(event) => {
            if (event.currentTarget.contains(event.relatedTarget as Node | null)) return;
            setDropTargetGuid((current) => (current === upload.guid ? null : current));
          }}
          onDrop={(event) => {
            event.preventDefault();
            const dragged = event.dataTransfer.getData(UPLOAD_DRAG_MIME) || draggedGuid;
            const target = upload.guid;
            endDrag();
            if (!dragged || dragged === target) return;
            onReorder(dragPermutation(fullOrder, visibleIds, dragged, target));
          }}
        >
          <UploadCard
            {...cardProps}
            upload={upload}
            canMoveUp={index > 0}
            canMoveDown={index < uploads.length - 1}
            onMoveUp={(guid) => onReorder(movePermutation(fullOrder, visibleIds, guid, -1))}
            onMoveDown={(guid) => onReorder(movePermutation(fullOrder, visibleIds, guid, 1))}
            dragHandleProps={{
              draggable: true,
              onDragStart: (event) => beginDrag(event, upload.guid),
              onDragEnd: endDrag,
            }}
          />
        </div>
      ))}
    </div>
  );
}
