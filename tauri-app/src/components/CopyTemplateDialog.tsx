import { useEffect, useId, useRef, useState } from "react";

export interface CopyTemplateDialogProps {
  open: boolean;
  /** Prefill shown when the dialog opens, e.g. `Copy of {template name}`. */
  initialName: string;
  onConfirm: (name: string) => void;
  onCancel: () => void;
}

/**
 * Rename-on-copy dialog (C# `CopyTemplateControl` / `CopyTemplateViewModel`):
 * the name starts as `Copy of {original}` and may be edited; ACCEPT is
 * disabled while the trimmed name is empty (`FormValid` parity) and
 * Escape/Cancel copies nothing. Not a danger dialog, so focus starts in
 * the name field (selected, so typing replaces the default) per the
 * Task 9 focus rules.
 */
export function CopyTemplateDialog({
  open,
  initialName,
  onConfirm,
  onCancel,
}: CopyTemplateDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const baseId = useId();
  const [name, setName] = useState(initialName);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      setName(initialName);
      if (!dialog.open) dialog.showModal();
      inputRef.current?.focus();
      inputRef.current?.select();
    } else if (dialog.open) {
      dialog.close();
    }
    // initialName intentionally read at open time only
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const formValid = name.trim() !== "";

  function confirm() {
    if (!formValid) return;
    onConfirm(name);
  }

  return (
    <dialog
      ref={dialogRef}
      className="dialog copy-template-dialog"
      aria-labelledby={`${baseId}-title`}
      onCancel={(event) => {
        event.preventDefault();
        onCancel();
      }}
    >
      <h2 className="dialog-title" id={`${baseId}-title`}>
        Copy template
      </h2>
      <div className="dialog-body">
        <div className="field">
          <label className="field-label" htmlFor={`${baseId}-name`}>
            Template name
          </label>
          <input
            id={`${baseId}-name`}
            ref={inputRef}
            className="field-input"
            type="text"
            value={name}
            onChange={(event) => setName(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                confirm();
              }
            }}
            aria-invalid={!formValid || undefined}
            aria-describedby={!formValid ? `${baseId}-name-error` : undefined}
            autoComplete="off"
          />
          {!formValid ? (
            <p className="field-error" id={`${baseId}-name-error`} role="alert">
              Enter a template name.
            </p>
          ) : null}
        </div>
      </div>
      <div className="dialog-actions">
        <button type="button" className="btn btn-primary" disabled={!formValid} onClick={confirm}>
          Copy template
        </button>
        <button type="button" className="btn btn-secondary" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
