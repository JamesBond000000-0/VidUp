import { useEffect, useRef, useState } from "react";
import { MoreVertical } from "lucide-react";

export interface KebabItem {
  key: string;
  label: string;
  danger?: boolean;
  disabled?: boolean;
  title?: string;
  /** Render a separator above this item. */
  separatorBefore?: boolean;
}

export interface KebabMenuProps {
  /** Accessible name of the trigger, e.g. "Template actions". */
  label: string;
  items: KebabItem[];
  onSelect: (key: string) => void;
}

/**
 * Overflow ("kebab") menu on a native `<details>`/`<summary>`, the
 * same pattern as the upload card: outside-click and Escape close
 * (Escape restores focus to the trigger), items are real buttons.
 * Used by the template / playlist / settings screens where C# has a
 * `PopupBox` overflow menu.
 */
export function KebabMenu({ label, items, onSelect }: KebabMenuProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDetailsElement>(null);
  const triggerRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (!open) return;
    function handlePointerDown(event: PointerEvent) {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) setOpen(false);
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setOpen(false);
        triggerRef.current?.focus();
      }
    }
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

  return (
    <details className="upload-kebab kebab-menu" ref={rootRef} open={open}>
      <summary
        ref={triggerRef}
        className="icon-btn upload-kebab-trigger"
        aria-label={label}
        aria-expanded={open}
        title={label}
        onClick={(event) => {
          event.preventDefault();
          setOpen((value) => !value);
        }}
      >
        <MoreVertical aria-hidden="true" strokeWidth={1.5} size={16} />
      </summary>
      <div className="upload-kebab-menu kebab-menu-list">
        {items.map((item) => (
          <span key={item.key}>
            {item.separatorBefore ? <hr className="upload-kebab-separator" /> : null}
            <button
              type="button"
              className={item.danger ? "upload-kebab-item upload-kebab-danger" : "upload-kebab-item"}
              disabled={item.disabled}
              title={item.title}
              onClick={() => {
                setOpen(false);
                onSelect(item.key);
                // Closing hides the focused item; return focus to the
                // trigger (a dialog opened by onSelect reclaims focus
                // in its own open effect) (Task 9).
                triggerRef.current?.focus();
              }}
            >
              {item.label}
            </button>
          </span>
        ))}
      </div>
    </details>
  );
}
