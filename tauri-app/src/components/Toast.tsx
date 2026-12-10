import { CircleCheck, CircleX, Info, X } from "lucide-react";

export type ToastKind = "info" | "success" | "error";

export interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}

export interface ToastProps {
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}

const ICONS = {
  info: Info,
  success: CircleCheck,
  error: CircleX,
} as const;

/**
 * Persistent toast/error surface. Informational/success toasts are
 * `role="status"` (polite); errors are `role="alert"`. Nothing
 * disappears on a timer; each toast has a visible dismiss control.
 */
export function Toast({ toasts, onDismiss }: ToastProps) {
  return (
    <div className="toast-region" aria-label="Notifications">
      {toasts.map((toast) => {
        const Icon = ICONS[toast.kind];
        return (
          <div key={toast.id} className={`toast toast-${toast.kind}`} role={toast.kind === "error" ? "alert" : "status"}>
            <Icon className="toast-icon" aria-hidden="true" strokeWidth={1.5} size={18} />
            <p className="toast-message">{toast.message}</p>
            <button
              type="button"
              className="icon-btn toast-dismiss"
              aria-label="Dismiss notification"
              onClick={() => onDismiss(toast.id)}
            >
              <X aria-hidden="true" strokeWidth={1.5} size={16} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
