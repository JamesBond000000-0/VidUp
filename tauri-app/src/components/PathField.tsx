import { useId } from "react";
import { FolderOpen, X } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";

export type PathFieldKind = "file" | "folder" | "image";

export interface PathFieldProps {
  label: string;
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  kind?: PathFieldKind;
  disabled?: boolean;
  placeholder?: string;
  id?: string;
  /**
   * Error surface for a failed browse (dialog unavailable). Required:
   * every consumer must decide where the failure is shown instead of
   * silently swallowing it (Task 6 review deferral).
   */
  onError: (message: string) => void;
}

/**
 * Display + clear + browse path picker. `kind="folder"` picks a
 * directory; `kind="image"` filters `.png/.jpg/.jpeg`; `kind="file"`
 * picks any file. `onChange(null)` means cleared.
 */
export function PathField({
  label,
  value,
  onChange,
  kind = "file",
  disabled = false,
  placeholder = "No file selected",
  id,
  onError,
}: PathFieldProps) {
  const autoId = useId();
  const fieldId = id ?? autoId;
  const current = value ?? "";

  async function browse() {
    if (disabled) return;
    try {
      const selected = await openDialog({
        directory: kind === "folder",
        multiple: false,
        filters:
          kind === "image"
            ? [{ name: "Images", extensions: ["png", "jpg", "jpeg"] }]
            : undefined,
        title: label,
      });
      if (typeof selected === "string") onChange(selected);
    } catch (error) {
      onError(
        `Could not open picker for ${label}. ${error instanceof Error ? error.message : String(error)}`,
      );
    }
  }

  return (
    <div className="field path-field">
      <label className="field-label" htmlFor={fieldId}>
        {label}
      </label>
      <div className="path-field-row">
        <input
          id={fieldId}
          className="field-input path-field-input"
          type="text"
          readOnly
          value={current}
          placeholder={placeholder}
          disabled={disabled}
          title={current || undefined}
        />
        <button
          type="button"
          className="icon-btn"
          aria-label={`Clear ${label}`}
          title={`Clear ${label}`}
          disabled={disabled || current === ""}
          onClick={() => onChange(null)}
        >
          <X aria-hidden="true" strokeWidth={1.5} size={16} />
        </button>
        <button
          type="button"
          className="btn btn-secondary path-field-browse"
          disabled={disabled}
          onClick={() => void browse()}
        >
          <FolderOpen aria-hidden="true" strokeWidth={1.5} size={16} />
          Browse
        </button>
      </div>
    </div>
  );
}
