import { useEffect, useId, useRef, useState } from "react";

import * as api from "../api";
import { errorMessage } from "../logic";
import type { TemplateFinishedUploadView, Uuid } from "../types";

export interface FinishedUploadsDialogProps {
  open: boolean;
  /** Template whose finished uploads are listed (the kebab's current template). */
  templateGuid: Uuid | null;
  onClose: () => void;
}

/**
 * Finished uploads of one template (C# `TemplateViewModel.showFinishedUploadsCore`):
 * one text line per upload, `"{VideoId} | {Title} | {ExistsOnYouTube}"`, in the
 * order the command returns them. A missing video id renders `-`; the boolean
 * renders the C# way (`True`/`False`). Fetch happens on every open; loading,
 * empty and failure states are distinct, and a failure keeps Close available
 * instead of pretending the list is empty. Native `<dialog>`: Escape closes
 * via `onCancel`, focus starts on Close and returns to the kebab trigger when
 * the dialog closes.
 */
export function FinishedUploadsDialog({ open, templateGuid, onClose }: FinishedUploadsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  // Monotonic request id: a response is applied only while it is still the
  // newest request, so closing or reopening discards stale results.
  const requestRef = useRef(0);
  const titleId = useId();
  const [loading, setLoading] = useState(false);
  const [uploads, setUploads] = useState<TemplateFinishedUploadView[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (!open) {
      if (dialog.open) dialog.close();
      requestRef.current += 1; // invalidate in-flight responses
      setLoading(false);
      setUploads(null);
      setError(null);
      return;
    }
    if (!dialog.open) dialog.showModal();
    closeRef.current?.focus();
    if (templateGuid === null) {
      requestRef.current += 1; // invalidate in-flight responses
      setLoading(false);
      setUploads(null);
      setError("No template is selected.");
      return;
    }
    const request = ++requestRef.current;
    setLoading(true);
    setUploads(null);
    setError(null);
    void api
      .getTemplateFinishedUploads(templateGuid)
      .then((rows) => {
        if (requestRef.current !== request) return;
        setUploads(rows);
      })
      .catch((reason: unknown) => {
        if (requestRef.current !== request) return;
        setError(errorMessage(reason));
      })
      .finally(() => {
        if (requestRef.current === request) setLoading(false);
      });
  }, [open, templateGuid]);

  return (
    <dialog
      ref={dialogRef}
      className="dialog dialog-wide finished-uploads-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <h2 className="dialog-title" id={titleId}>
        Finished uploads
      </h2>
      <div className="dialog-body">
        {loading ? (
          <p className="finished-uploads-status" role="status">
            Loading finished uploads…
          </p>
        ) : null}
        {error !== null ? (
          <p className="field-error" role="alert">
            Finished uploads could not be loaded. {error}
          </p>
        ) : null}
        {uploads !== null && uploads.length === 0 ? (
          <p className="finished-uploads-empty">No finished uploads.</p>
        ) : null}
        {uploads !== null && uploads.length > 0 ? (
          <>
            <p className="finished-uploads-header">Video Id | Title | Exists on YouTube</p>
            <ul className="finished-uploads-list">
              {uploads.map((upload, index) => (
                <li key={`${upload.video_id ?? "no-video-id"}-${index}`} className="finished-uploads-line">
                  {upload.video_id ?? "-"} | {upload.title} | {upload.exists_on_youtube ? "True" : "False"}
                </li>
              ))}
            </ul>
          </>
        ) : null}
      </div>
      <div className="dialog-actions">
        <button ref={closeRef} type="button" className="btn btn-primary" onClick={onClose}>
          Close
        </button>
      </div>
    </dialog>
  );
}
