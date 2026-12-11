import { useEffect, useRef, useState } from "react";
import { ChevronDown, X } from "lucide-react";

import * as api from "../api";
import {
  RESET_TO_UPLOAD_STATUSES,
  RESET_WITH_UPLOAD_STATUSES_OPTIONS,
  BULK_STATUS_FILTER_OPTIONS,
  UPLOAD_TEMPLATE_ATTRIBUTES,
  UPLOAD_TEMPLATE_ATTRIBUTE_LABELS,
  UPL_STATUS_LABELS,
  confirmDeleteMessage,
  confirmResetAttributeMessage,
  confirmResetStatusMessage,
  deleteSideNeedsConfirm,
  errorMessage,
  type AccountFilter,
} from "../logic";
import type {
  BulkDeleteSpec,
  BulkResetAttributesSpec,
  BulkResetStatusSpec,
  BulkStatusFilter,
  BulkTemplateSelector,
  TemplateView,
  UploadTemplateAttribute,
  UplStatus,
} from "../types";
import { ConfirmDialog } from "./ConfirmDialog";
import { SelectField, TemplateSelect } from "./Selectors";

export interface AdvancedDrawerProps {
  open: boolean;
  onClose: () => void;
  templates: TemplateView[];
  accounts?: import("../types").AccountView[];
  accountFilter: AccountFilter;
  /** Persisted `keep_last_upload_per_template_side`. */
  keepLastUploadPerTemplateSide: boolean;
  onKeepLastUploadPerTemplateSideChange: (value: boolean) => void;
  onError: (message: string) => void;
  onInfo?: (message: string) => void;
  /** Re-fetch state after a bulk command. */
  onRefresh: () => Promise<void>;
}

interface ConfirmState {
  title: string;
  message: string;
  confirmLabel: string;
  danger: boolean;
  run: () => Promise<void>;
}

const EXPANDERS = [
  { id: "recalculate", title: "Recalculate Publish At Dates" },
  { id: "remove", title: "Remove Uploads" },
  { id: "reset-status", title: "Reset Upload Status" },
  { id: "reset-attribute", title: "Reset To Template Values" },
] as const;

function statusFilterValue(status: BulkStatusFilter): string {
  return status === null ? "__all__" : status;
}

function statusFilterFromValue(value: string): BulkStatusFilter {
  return value === "__all__" ? null : (value as UplStatus);
}

/** C# `RecalculatePublishAtFirstDate` = `DateTime.Now.AddDays(1).Date`:
 * the start-date picker does not offer today or earlier. Local wall
 * clock, matching the `NaiveDateTime` the command receives. */
function tomorrowLocalIsoDate(): string {
  const now = new Date();
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  const pad = (part: number) => String(part).padStart(2, "0");
  return `${tomorrow.getFullYear()}-${pad(tomorrow.getMonth() + 1)}-${pad(tomorrow.getDate())}`;
}

/**
 * Left advanced drawer. C# `DrawerHost.LeftDrawerContent`, four
 * expanders (single-expanded accordion, session `expanded` selection,
 * nothing persisted):
 * 1. recalculate-publish-at → `recalculate_publish_at` (no confirm)
 * 2. remove-uploads → `bulk_delete_uploads` (confirm iff status != Finished or status == All)
 * 3. reset-status → `bulk_reset_status` (always confirm)
 * 4. reset-attribute → `bulk_reset_attributes` (always confirm)
 * Fields + confirm messages transcribed from `UploadRibbonViewModel`.
 */
export function AdvancedDrawer({
  open,
  onClose,
  templates,
  accounts = [],
  accountFilter,
  keepLastUploadPerTemplateSide,
  onKeepLastUploadPerTemplateSideChange,
  onError,
  onInfo,
  onRefresh,
}: AdvancedDrawerProps) {
  const [expanded, setExpanded] = useState<number | null>(0);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [busy, setBusy] = useState(false);

  // Recalculate Publish At Dates
  const [recalcTemplate, setRecalcTemplate] = useState<BulkTemplateSelector>("All");
  const [recalcStartDate, setRecalcStartDate] = useState<string>(""); // `YYYY-MM-DD`, null when empty

  // Remove Uploads
  const [deleteTemplate, setDeleteTemplate] = useState<BulkTemplateSelector>("All");
  const [deleteStatus, setDeleteStatus] = useState<BulkStatusFilter>("Finished");

  // Reset Upload Status
  const [resetWithTemplate, setResetWithTemplate] = useState<BulkTemplateSelector>("All");
  const [resetWithStatus, setResetWithStatus] = useState<BulkStatusFilter>("Paused");
  const [resetToStatus, setResetToStatus] = useState<UplStatus>("ReadyForUpload");

  // Reset To Template Values
  const [resetAttribute, setResetAttribute] = useState<UploadTemplateAttribute>("All");
  const [resetAttributeTemplate, setResetAttributeTemplate] = useState<BulkTemplateSelector>("All");

  // C# `selectedYoutubeAccountChanged`: reset drawer selections when the
  // account filter changes.
  useEffect(() => {
    setRecalcTemplate("All");
    setRecalcStartDate("");
    setDeleteTemplate("All");
    setDeleteStatus("Finished");
    setResetWithTemplate("All");
    setResetWithStatus("Paused");
    setResetToStatus("ReadyForUpload");
    setResetAttribute("All");
    setResetAttributeTemplate("All");
  }, [accountFilter]);

  const closeRef = useRef<HTMLButtonElement>(null);

  // At the overlay breakpoint (<=720px, where `.drawer` is
  // `position: fixed`) the drawer is modal: everything behind it is
  // `inert` while open so Tab can only land inside the drawer
  // (Task 9 fix round 1). Desktop keeps the side-by-side layout
  // non-inert. Declared before the focus effect so inert is applied
  // before focus moves into the drawer.
  useEffect(() => {
    if (!open) return;
    const query = window.matchMedia("(max-width: 720px)");
    const applied: HTMLElement[] = [];
    function applyInert() {
      if (query.matches) {
        document.querySelectorAll<HTMLElement>("[data-drawer-background]").forEach((element) => {
          if (!element.inert) applied.push(element);
          element.inert = true;
        });
      } else {
        applied.forEach((element) => {
          element.inert = false;
        });
        applied.length = 0;
      }
    }
    applyInert();
    query.addEventListener("change", applyInert);
    return () => {
      query.removeEventListener("change", applyInert);
      applied.forEach((element) => {
        element.inert = false;
      });
    };
  }, [open]);

  // The drawer mounts only while open: move focus into it on open
  // (measured: focus previously stayed on <body>) and return focus
  // when closed from inside the drawer.
  useEffect(() => {
    if (open) closeRef.current?.focus();
  }, [open]);

  const drawerRef = useRef<HTMLElement>(null);

  // Strict Tab cycle inside the overlay drawer at <=720px: inert
  // alone still lets sequential focus wrap through <body> once per
  // cycle (measured). Desktop (side-by-side) is untouched, and an
  // open ConfirmDialog traps Tab itself.
  useEffect(() => {
    if (!open) return;
    function onTab(event: KeyboardEvent) {
      if (event.key !== "Tab" || confirm !== null) return;
      if (!window.matchMedia("(max-width: 720px)").matches) return;
      const root = drawerRef.current;
      if (!root) return;
      const focusables = [...root.querySelectorAll<HTMLElement>(
        'button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
      )].filter((element) => element.offsetParent !== null || element === document.activeElement);
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = document.activeElement;
      if (event.shiftKey && (active === first || !root.contains(active))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (active === last || !root.contains(active))) {
        event.preventDefault();
        first.focus();
      }
    }
    document.addEventListener("keydown", onTab);
    return () => document.removeEventListener("keydown", onTab);
  }, [open, confirm]);

  function handleClose() {
    onClose();
    // Defer until the drawer has unmounted and any overlay inert
    // has been removed — focusing into an inert subtree is a no-op.
    // The ribbon toggle exists only on the Upload tab (the drawer
    // persists across tabs), so fall back to the active tab rather
    // than dropping focus to <body>.
    window.setTimeout(() => {
      const toggle = document.getElementById("ribbon-advanced-options");
      const activeTab = document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
      (toggle ?? activeTab)?.focus();
    }, 0);
  }

  useEffect(() => {
    if (!open) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      if (confirm !== null) return; // ConfirmDialog handles Escape itself
      handleClose();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, onClose, confirm]);

  if (!open) return null;

  async function run(action: () => Promise<void>, successMessage?: string) {
    setBusy(true);
    try {
      await action();
      await onRefresh();
      if (successMessage) onInfo?.(successMessage);
    } catch (error) {
      onError(`Could not complete this action. ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function recalculatePublishAt() {
    const startDate = recalcStartDate === "" ? null : `${recalcStartDate}T00:00:00`;
    await run(() => api.recalculatePublishAt(recalcTemplate, startDate, accountFilter).then(() => undefined));
  }

  function requestDeleteSide() {
    const spec: BulkDeleteSpec = {
      template: deleteTemplate,
      status: deleteStatus,
      keep_last: keepLastUploadPerTemplateSide,
      account_filter: accountFilter,
    };
    if (deleteSideNeedsConfirm(deleteStatus)) {
      setConfirm({
        title: "Remove uploads?",
        message: confirmDeleteMessage(templates, deleteTemplate, deleteStatus),
        confirmLabel: "Remove uploads",
        danger: true,
        run: () => run(() => api.bulkDeleteUploads(spec).then(() => undefined)),
      });
    } else {
      void run(() => api.bulkDeleteUploads(spec).then(() => undefined));
    }
  }

  function requestResetStatus() {
    const spec: BulkResetStatusSpec = {
      template: resetWithTemplate,
      status: resetWithStatus,
      account_filter: accountFilter,
      reset_to_status: resetToStatus,
    };
    setConfirm({
      title: "Reset upload status?",
      message: confirmResetStatusMessage(templates, resetWithTemplate, resetWithStatus, resetToStatus),
      confirmLabel: "Reset status",
      danger: false,
      run: () => run(() => api.bulkResetStatus(spec).then(() => undefined)),
    });
  }

  function requestResetAttribute() {
    const spec: BulkResetAttributesSpec = {
      template: resetAttributeTemplate,
      attribute: resetAttribute,
      account_filter: accountFilter,
    };
    setConfirm({
      title: "Reset attributes?",
      message: confirmResetAttributeMessage(templates, resetAttributeTemplate, resetAttribute),
      confirmLabel: "Reset attributes",
      danger: false,
      run: () => run(() => api.bulkResetAttributes(spec).then(() => undefined)),
    });
  }

  return (
    <>
      <aside ref={drawerRef} className="drawer" aria-label="Advanced options">
        <div className="drawer-header">
          <h2 className="drawer-title">Advanced</h2>
          <button type="button" ref={closeRef} className="icon-btn" aria-label="Close advanced menu" title="Close advanced menu." onClick={handleClose}>
            <X aria-hidden="true" strokeWidth={1.5} size={18} />
          </button>
        </div>
        <div className="drawer-scroll">
          {EXPANDERS.map((expander, index) => {
            const isExpanded = expanded === index;
            const panelId = `drawer-panel-${expander.id}`;
            const triggerId = `drawer-trigger-${expander.id}`;
            return (
              <section className="expander" key={expander.id}>
                <button
                  type="button"
                  className="expander-trigger"
                  id={triggerId}
                  aria-expanded={isExpanded}
                  aria-controls={isExpanded ? panelId : undefined}
                  onClick={() => setExpanded(isExpanded ? null : index)}
                >
                  <span>{expander.title}</span>
                  <ChevronDown className={isExpanded ? "expander-chevron expander-chevron-open" : "expander-chevron"} aria-hidden="true" strokeWidth={1.5} size={16} />
                </button>
                {isExpanded ? (
                  <div className="expander-panel" id={panelId} role="region" aria-labelledby={triggerId}>
                    {expander.id === "recalculate" ? (
                      <div className="expander-fields">
                        <TemplateSelect
                          label="Template"
                          templates={templates}
                          accounts={accounts}
                          accountFilter={accountFilter}
                          value={recalcTemplate}
                          onChange={setRecalcTemplate}
                          includeNone={false}
                          id="recalc-template"
                        />
                        <div className="field">
                          <label className="field-label" htmlFor="recalc-start-date">
                            Start Date
                          </label>
                          <div className="field-row-inline">
                            <button
                              type="button"
                              className="icon-btn"
                              aria-label="Clear value"
                              title="Clear value."
                              disabled={recalcStartDate === ""}
                              onClick={() => setRecalcStartDate("")}
                            >
                              <X aria-hidden="true" strokeWidth={1.5} size={14} />
                            </button>
                            <input
                              id="recalc-start-date"
                              className="field-input"
                              type="date"
                              min={tomorrowLocalIsoDate()}
                              value={recalcStartDate}
                              onChange={(event) => setRecalcStartDate(event.currentTarget.value)}
                            />
                          </div>
                        </div>
                        <button
                          type="button"
                          className="btn btn-secondary btn-block"
                          disabled={busy}
                          onClick={() => void recalculatePublishAt()}
                        >
                          Recalculate Uploads with:
                        </button>
                      </div>
                    ) : null}

                    {expander.id === "remove" ? (
                      <div className="expander-fields">
                        <TemplateSelect
                          label="Template"
                          templates={templates}
                          accounts={accounts}
                          accountFilter={accountFilter}
                          value={deleteTemplate}
                          onChange={setDeleteTemplate}
                          id="delete-template"
                        />
                        <SelectField
                          label="Status"
                          value={statusFilterValue(deleteStatus)}
                          onChange={(next) => setDeleteStatus(statusFilterFromValue(next))}
                          options={[
                            { value: "__all__", label: "All" },
                            ...BULK_STATUS_FILTER_OPTIONS.filter((option) => option.value !== null).map((option) => ({
                              value: option.value as string,
                              label: option.label,
                            })),
                          ]}
                          id="delete-status"
                        />
                        <label className="toggle">
                          <input
                            type="checkbox"
                            checked={keepLastUploadPerTemplateSide}
                            onChange={(event) => onKeepLastUploadPerTemplateSideChange(event.currentTarget.checked)}
                          />
                          <span>Keep last upload</span>
                        </label>
                        <p className="field-hint">Keep last upload per template for better overview of upload progress.</p>
                        <button type="button" className="btn btn-secondary btn-block" disabled={busy} onClick={requestDeleteSide}>
                          Remove Uploads with:
                        </button>
                      </div>
                    ) : null}

                    {expander.id === "reset-status" ? (
                      <div className="expander-fields">
                        <SelectField
                          label="To"
                          value={resetToStatus}
                          onChange={(next) => setResetToStatus(next as UplStatus)}
                          options={RESET_TO_UPLOAD_STATUSES.map((status) => ({ value: status, label: UPL_STATUS_LABELS[status] }))}
                          id="reset-to-status"
                        />
                        <SelectField
                          label="With Status"
                          value={statusFilterValue(resetWithStatus)}
                          onChange={(next) => setResetWithStatus(statusFilterFromValue(next))}
                          options={RESET_WITH_UPLOAD_STATUSES_OPTIONS.map((option) => ({
                            value: option.value === null ? "__all__" : option.value,
                            label: option.label,
                          }))}
                          id="reset-with-status"
                        />
                        <TemplateSelect
                          label="With Template"
                          templates={templates}
                          accounts={accounts}
                          accountFilter={accountFilter}
                          value={resetWithTemplate}
                          onChange={setResetWithTemplate}
                          id="reset-with-template"
                        />
                        <button type="button" className="btn btn-secondary btn-block" disabled={busy} onClick={requestResetStatus}>
                          Reset Uploads to:
                        </button>
                      </div>
                    ) : null}

                    {expander.id === "reset-attribute" ? (
                      <div className="expander-fields">
                        <SelectField
                          label="Attribute"
                          value={resetAttribute}
                          onChange={(next) => setResetAttribute(next as UploadTemplateAttribute)}
                          options={UPLOAD_TEMPLATE_ATTRIBUTES.map((attribute) => ({
                            value: attribute,
                            label: UPLOAD_TEMPLATE_ATTRIBUTE_LABELS[attribute],
                          }))}
                          id="reset-attribute-kind"
                        />
                        <TemplateSelect
                          label="With Template"
                          templates={templates}
                          accounts={accounts}
                          accountFilter={accountFilter}
                          value={resetAttributeTemplate}
                          onChange={setResetAttributeTemplate}
                          id="reset-attribute-template"
                        />
                        <button type="button" className="btn btn-secondary btn-block" disabled={busy} onClick={requestResetAttribute}>
                          Reset Attribute:
                        </button>
                      </div>
                    ) : null}
                  </div>
                ) : null}
              </section>
            );
          })}
        </div>
      </aside>
      <ConfirmDialog
        open={confirm !== null}
        title={confirm?.title ?? ""}
        message={confirm?.message ?? ""}
        confirmLabel={confirm?.confirmLabel ?? "Accept"}
        danger={confirm?.danger ?? false}
        onConfirm={() => {
          const pending = confirm;
          setConfirm(null);
          if (pending) void pending.run();
        }}
        onCancel={() => setConfirm(null)}
      />
    </>
  );
}
