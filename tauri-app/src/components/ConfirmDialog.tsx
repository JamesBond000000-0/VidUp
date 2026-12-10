import { useEffect, useId, useRef } from "react";
import type { ReactNode } from "react";

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  message: ReactNode;
  confirmLabel?: string;
  cancelLabel?: string;
  showCancel?: boolean;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/**
 * Modal confirmation built on native `<dialog showModal()>`:
 * background inert, Escape cancels, focus returns to the trigger.
 * C# `ConfirmControl` parity: title + body + ACCEPT/CANCEL; here
 * verb-first labels, `showCancel` mirrors C# `showCancelButton`.
 * On open, focus lands on Cancel for danger dialogs (so Enter/Space
 * can never fire the destructive action by default) and on Confirm
 * otherwise; the browser otherwise focuses the first button in DOM
 * order, which is the destructive one (measured Task 9).
 */
export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel = "Accept",
  cancelLabel = "Cancel",
  showCancel = true,
  danger = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const confirmRef = useRef<HTMLButtonElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const id = useId();
  const titleId = `${id}-title`;
  const bodyId = `${id}-body`;

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      if (!dialog.open) dialog.showModal();
      const target = danger && showCancel ? cancelRef.current : confirmRef.current;
      target?.focus();
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open, danger, showCancel]);

  return (
    <dialog
      ref={dialogRef}
      className="dialog confirm-dialog"
      aria-labelledby={titleId}
      aria-describedby={bodyId}
      onCancel={(event) => {
        event.preventDefault();
        onCancel();
      }}
    >
      <h2 className="dialog-title" id={titleId}>
        {title}
      </h2>
      <div className="dialog-body" id={bodyId}>
        {message}
      </div>
      <div className="dialog-actions">
        <button
          type="button"
          ref={confirmRef}
          className={danger ? "btn btn-danger" : "btn btn-primary"}
          onClick={onConfirm}
        >
          {confirmLabel}
        </button>
        {showCancel ? (
          <button type="button" ref={cancelRef} className="btn btn-secondary" onClick={onCancel}>
            {cancelLabel}
          </button>
        ) : null}
      </div>
    </dialog>
  );
}
