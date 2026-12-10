import { useEffect, useRef, useState } from "react";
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
 * Persistent toast/error surface. Nothing disappears on a timer;
 * each toast has a visible dismiss control.
 *
 * Announcements go through two always-mounted, initially empty
 * live regions (polite for info/success, alert for errors):
 * dynamically inserted `role="status"` nodes are announced
 * unreliably, so the visual toasts carry no role and the stable
 * regions are updated with the newest message (Task 9).
 */
export function Toast({ toasts, onDismiss }: ToastProps) {
  const [politeText, setPoliteText] = useState("");
  const [alertText, setAlertText] = useState("");
  const announcedRef = useRef<{ polite: number; alert: number }>({ polite: 0, alert: 0 });

  useEffect(() => {
    const latestPolite = [...toasts].reverse().find((toast) => toast.kind !== "error");
    const latestError = [...toasts].reverse().find((toast) => toast.kind === "error");
    if (latestPolite && latestPolite.id !== announcedRef.current.polite) {
      announcedRef.current.polite = latestPolite.id;
      setPoliteText(latestPolite.message);
    }
    if (latestError && latestError.id !== announcedRef.current.alert) {
      announcedRef.current.alert = latestError.id;
      setAlertText(latestError.message);
    }
  }, [toasts]);

  return (
    <>
      <div className="sr-only" role="status" aria-live="polite">
        {politeText}
      </div>
      <div className="sr-only" role="alert">
        {alertText}
      </div>
      <div className="toast-region">
        {toasts.map((toast) => {
          const Icon = ICONS[toast.kind];
          return (
            <div key={toast.id} className={`toast toast-${toast.kind}`}>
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
    </>
  );
}
