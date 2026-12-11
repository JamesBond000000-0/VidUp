import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Pencil } from "lucide-react";

import * as api from "../api";
import { CharCounter } from "../components/CharCounter";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { CopyTemplateDialog } from "../components/CopyTemplateDialog";
import { FinishedUploadsDialog } from "../components/FinishedUploadsDialog";
import { KebabMenu } from "../components/KebabMenu";
import { PathField } from "../components/PathField";
import { ScheduleEditorDialog } from "../components/ScheduleEditorDialog";
import {
  AccountSelect,
  CategorySelect,
  LanguageSelect,
  PlaylistSelect,
  SelectField,
  TemplateSelect,
  VisibilitySelect,
} from "../components/Selectors";
import { useDebouncedField } from "../components/useDebouncedField";
import {
  DESCRIPTION_LIMIT,
  TAGS_LIMIT,
  TITLE_LIMIT,
  errorMessage,
  filterTemplatesByAccount,
  formatNaiveDateTime,
  hasYoutubeInvalidChars,
  imageFileNameCollides,
  naiveDateTimeDate,
  parseTagsRaw,
  resolveFallbackAccountId,
  uploadStatusLabel,
  type AccountFilter,
} from "../logic";
import type {
  AutomationSettingsView,
  Schedule,
  ScheduleFrequency,
  TemplateImageKind,
  TemplateMode,
  TemplatePatch,
  TemplateView,
  Uuid,
} from "../types";

// ---------------------------------------------------------------------------
// Banner (get_render_image blob, object URL revoked on replace/unmount)
// ---------------------------------------------------------------------------

function useTemplateBanner(template: TemplateView | null): string | null {
  const [url, setUrl] = useState<string | null>(null);
  const urlRef = useRef<string | null>(null);
  const guid = template?.guid ?? null;
  const imagePath = template?.image_file_path ?? null;

  const replaceUrl = useCallback((next: string | null) => {
    if (urlRef.current !== null) URL.revokeObjectURL(urlRef.current);
    urlRef.current = next;
    setUrl(next);
  }, []);

  useEffect(() => {
    if (!guid) {
      replaceUrl(null);
      return;
    }
    let cancelled = false;
    api
      .getRenderImagePngBlob({ kind: "template", guid })
      .then((blob) => {
        if (!cancelled) replaceUrl(URL.createObjectURL(blob));
      })
      .catch(() => {
        if (!cancelled) replaceUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [guid, imagePath, replaceUrl]);

  useEffect(
    () => () => {
      if (urlRef.current !== null) URL.revokeObjectURL(urlRef.current);
    },
    [],
  );

  return url;
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const TEMPLATE_MODE_LABELS: Record<TemplateMode, string> = {
  FolderBased: "Folder Based",
  FileNameBased: "File Name Based",
};

const SCHEDULE_FREQUENCY_LABELS: Record<ScheduleFrequency, string> = {
  SpecificDate: "Specific Date",
  Daily: "Daily",
  Weekly: "Weekly",
  Monthly: "Monthly",
};

const DEFAULT_AUTOMATION_SETTINGS: AutomationSettingsView = {
  add_new_files_automatically: false,
  file_filter: null,
  deviating_folder_path: null,
  add_with_status: "ReadyForUpload",
  start_uploading_after_add: false,
  execute_after_each_path: null,
  execute_after_template_path: null,
  execute_after_all_path: null,
};

function scheduleTimeWithSeconds(existing: string, hhmm: string): string {
  return existing.length === 8 ? `${hhmm}${existing.slice(5)}` : `${hhmm}:00`;
}

/**
 * Current local wall clock as a wire `NaiveDateTime` (`YYYY-MM-DDTHH:MM:SS`),
 * formatted from local fields the same way `resetPublishAtValue` builds its
 * publish-at value (no `toISOString`, which would shift to UTC).
 */
function currentLocalNaiveDateTime(): string {
  const now = new Date();
  const pad = (value: number): string => String(value).padStart(2, "0");
  const year = String(now.getFullYear()).padStart(4, "0");
  return (
    `${year}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}` +
    `T${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`
  );
}

/** Uncontrolled integer field committed on blur/Enter (invalid input ignored). */
function NumberField({
  id,
  label,
  value,
  onCommit,
  hint,
}: {
  id: string;
  label: string;
  value: number;
  onCommit: (value: number) => void;
  hint?: string;
}) {
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <input
        id={id}
        key={value}
        type="number"
        className="field-input number-field-input"
        defaultValue={value}
        inputMode="numeric"
        onBlur={(event) => {
          const parsed = Number(event.currentTarget.value);
          if (Number.isInteger(parsed) && parsed !== value) onCommit(parsed);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            event.currentTarget.blur();
          }
        }}
      />
      {hint ? <span className="field-hint">{hint}</span> : null}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Screen
// ---------------------------------------------------------------------------

/**
 * Templates screen: one template editor (ribbon/screen selector picks
 * the template, C# `SelectedTemplate` parity) with the five C# field
 * groups (`TemplateControl.xaml`). Text commits debounce 500ms;
 * selects/toggles/path fields commit promptly; every returned
 * `TemplateView` replaces the App entry. The visibility↔schedule
 * interlock is server-side in `update_template`; this screen only
 * sends the changed field and adopts the returned DTO. The detailed
 * schedule editor (`ScheduleEditorDialog`) edits whole
 * `publish_at_schedule` objects through the same queued save; the basic
 * numeric/date schedule fields here stay as the inline quick edit.
 */
export function TemplateScreen(props: {
  templates: TemplateView[];
  playlists: import("../types").PlaylistView[];
  accounts: import("../types").AccountView[];
  accountFilter: AccountFilter;
  selectedGuid: Uuid | null;
  onSelectGuid: (guid: Uuid | null) => void;
  onReplaceTemplate: (view: TemplateView) => void;
  onRemoveTemplate: (guid: Uuid) => void;
  onRefresh: () => void;
  onNewTemplate: () => void;
  onError: (message: string) => void;
  onInfo: (message: string) => void;
}) {
  const {
    templates,
    playlists,
    accounts,
    accountFilter,
    selectedGuid,
    onSelectGuid,
    onReplaceTemplate,
    onRemoveTemplate,
    onRefresh,
    onNewTemplate,
    onError,
    onInfo,
  } = props;

  const template = templates.find((candidate) => candidate.guid === selectedGuid) ?? null;
  const baseId = useId();
  const bannerUrl = useTemplateBanner(template);

  // Serialize this editor's mutations so DTO replies apply in order.
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const enqueue = useCallback(
    (operation: () => Promise<void>): Promise<void> => {
      const run = queueRef.current.then(operation, operation);
      // The queue tail never rejects, so one failed save cannot wedge the
      // saves queued behind it; the caller still gets the rejection on `run`.
      queueRef.current = run.catch(() => undefined);
      return run;
    },
    [],
  );

  /**
   * Awaitable save: resolves once the server ack has been adopted, rejects
   * with the command error and reports nothing itself. Callers pick their
   * reporting: `patchTemplate` toasts, the schedule dialog shows the error
   * in-dialog (design §4.6).
   */
  const patchTemplateAwaitable = useCallback(
    (patch: TemplatePatch): Promise<void> => {
      if (!template) return Promise.reject(new Error("No template selected."));
      const guid = template.guid;
      return enqueue(async () => {
        onReplaceTemplate(await api.updateTemplate(guid, patch));
      });
    },
    [enqueue, onReplaceTemplate, template],
  );

  const patchTemplate = useCallback(
    (patch: TemplatePatch) => {
      if (!template) return;
      void patchTemplateAwaitable(patch).catch((error: unknown) => {
        onError(`Could not save template. ${errorMessage(error)}`);
      });
    },
    [onError, patchTemplateAwaitable, template],
  );

  const [imageHints, setImageHints] = useState<Partial<Record<TemplateImageKind, string>>>({});
  const setImage = useCallback(
    (kind: TemplateImageKind, path: string | null) => {
      if (!template) return;
      const guid = template.guid;
      enqueue(async () => {
        try {
          const view = await api.setTemplateImage(guid, path, kind);
          onReplaceTemplate(view);
          const stored = kind === "Banner" ? view.image_file_path : view.thumbnail_fallback_file_path;
          if (path !== null && stored !== path) {
            const base = stored?.split(/[\\/]/).pop() ?? stored;
            setImageHints((current) => ({
              ...current,
              [kind]:
                kind === "Banner"
                  ? `The file already existed there, so it was stored as “${base}” in VidUp's template images folder.`
                  : `The file already existed there, so it was stored as “${base}” in VidUp's fallback thumbnail images folder.`,
            }));
          } else {
            setImageHints((current) => ({ ...current, [kind]: undefined }));
          }
        } catch (error) {
          onError(`Could not save template image. ${errorMessage(error)}`);
        }
      });
    },
    [enqueue, onError, onReplaceTemplate, template],
  );

  // Whole-object patches must build on the latest *intended* object,
  // not the render-time DTO: rapid sequential edits queue behind the
  // first save and would otherwise lose it (Task 9). The shadow is
  // updated synchronously at commit time and re-adopts the server
  // value once no commit is ahead of it.
  const automationShadowRef = useRef<{ guid: Uuid; value: AutomationSettingsView } | null>(null);
  const automationSeenRef = useRef<AutomationSettingsView | null>(null);
  const serverAutomation = template?.automation_settings ?? null;
  useEffect(() => {
    const shadow = automationShadowRef.current;
    if (shadow && template && shadow.guid === template.guid) {
      if (JSON.stringify(shadow.value) === JSON.stringify(automationSeenRef.current)) {
        automationShadowRef.current = { guid: template.guid, value: serverAutomation ?? DEFAULT_AUTOMATION_SETTINGS };
      }
    }
    automationSeenRef.current = serverAutomation;
  }, [serverAutomation, template]);

  const commitAutomation = useCallback(
    (partial: Partial<AutomationSettingsView>) => {
      if (!template) return;
      const shadow = automationShadowRef.current;
      const base =
        shadow && shadow.guid === template.guid
          ? shadow.value
          : (template.automation_settings ?? DEFAULT_AUTOMATION_SETTINGS);
      const next = { ...base, ...partial };
      automationShadowRef.current = { guid: template.guid, value: next };
      patchTemplate({ automation_settings: next });
    },
    [patchTemplate, template],
  );

  const scheduleShadowRef = useRef<{ guid: Uuid; value: Schedule } | null>(null);
  const scheduleSeenRef = useRef<Schedule | null>(null);
  const serverSchedule = template?.publish_at_schedule ?? null;
  useEffect(() => {
    const shadow = scheduleShadowRef.current;
    if (shadow && template && shadow.guid === template.guid && serverSchedule) {
      if (JSON.stringify(shadow.value) === JSON.stringify(scheduleSeenRef.current)) {
        scheduleShadowRef.current = { guid: template.guid, value: serverSchedule };
      }
    }
    scheduleSeenRef.current = serverSchedule;
  }, [serverSchedule, template]);

  /**
   * Merge onto the intended-value shadow and save through the serialized
   * queue. Awaitable: resolves on the server ack, rejects with the command
   * error. Reporting is per path — the default (inline fields, which ignore
   * the returned promise) keeps the existing toast via the attached catch;
   * `{ reportError: false }` (schedule dialog) surfaces nothing here and
   * lets the caller show the rejection. With no template/schedule the
   * fire-and-forget path stays a silent no-op as before, while the
   * reporting-suppressed path rejects so the dialog can surface it.
   */
  const commitSchedule = useCallback(
    (partial: Partial<Schedule>, options?: { reportError?: boolean }): Promise<void> => {
      const reportError = options?.reportError !== false;
      if (!template) {
        return reportError ? Promise.resolve() : Promise.reject(new Error("No template selected."));
      }
      const shadow = scheduleShadowRef.current;
      const base =
        shadow && shadow.guid === template.guid ? shadow.value : template.publish_at_schedule;
      if (!base) {
        return reportError ? Promise.resolve() : Promise.reject(new Error("No schedule to save."));
      }
      const next = { ...base, ...partial };
      scheduleShadowRef.current = { guid: template.guid, value: next };
      const save = patchTemplateAwaitable({ publish_at_schedule: next });
      if (reportError) {
        void save.catch((error: unknown) => {
          onError(`Could not save template. ${errorMessage(error)}`);
        });
      }
      return save;
    },
    [onError, patchTemplateAwaitable, template],
  );

  // --- debounced text fields (500ms, C# Delay=500) ---
  const commitName = useCallback(
    (value: string) => {
      if (value.trim() === "") return; // server rejects blank names; field error shows instead
      patchTemplate({ name: value });
    },
    [patchTemplate],
  );
  const [nameDraft, changeName, cancelName, flushName] = useDebouncedField(template?.name ?? "", commitName);
  const nameInvalid = template !== null && nameDraft.trim() === "";

  const commitTitle = useCallback(
    (value: string) => patchTemplate({ title: value === "" ? null : value }),
    [patchTemplate],
  );
  const [titleDraft, changeTitle, cancelTitle, flushTitle] = useDebouncedField(template?.title ?? "", commitTitle);
  const [descriptionDraft, changeDescription, cancelDescription, flushDescription] = useDebouncedField(
    template?.description ?? "",
    (value: string) => patchTemplate({ description: value === "" ? null : value }),
  );
  const [tagsDraft, changeTags, cancelTags, flushTags] = useDebouncedField(
    (template?.tags ?? []).join(","),
    (value: string) => patchTemplate({ tags: parseTagsRaw(value) }),
  );
  const [partDraft, changePart, cancelPart, flushPart] = useDebouncedField(
    template?.part_of_file_name ?? "",
    (value: string) => patchTemplate({ part_of_file_name: value === "" ? null : value }),
  );
  const automationSettings = template?.automation_settings ?? null;
  const [fileFilterDraft, changeFileFilter, cancelFileFilter, flushFileFilter] = useDebouncedField(
    automationSettings?.file_filter ?? "",
    (value: string) => commitAutomation({ file_filter: value === "" ? null : value }),
    { locked: !(template?.enable_automation ?? false) },
  );

  // Switching templates drops pending text drafts of the previous one.
  const templateGuid = template?.guid ?? null;
  const firstGuidRef = useRef(templateGuid);
  useEffect(() => {
    if (firstGuidRef.current !== templateGuid) {
      firstGuidRef.current = templateGuid;
      setImageHints({});
      cancelName();
      cancelTitle();
      cancelDescription();
      cancelTags();
      cancelPart();
      cancelFileFilter();
    }
  }, [templateGuid, cancelName, cancelTitle, cancelDescription, cancelTags, cancelPart, cancelFileFilter]);

  // --- kebab actions ---
  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);
  const [copyOpen, setCopyOpen] = useState(false);
  const [scheduleEditorOpen, setScheduleEditorOpen] = useState(false);
  const [scheduleEditorNow, setScheduleEditorNow] = useState("");
  const [finishedOpen, setFinishedOpen] = useState(false);
  const [pendingAccount, setPendingAccount] = useState<Uuid | null>(null);

  const runKebab = useCallback(
    (key: string) => {
      if (!template) return;
      switch (key) {
        case "finished":
          setFinishedOpen(true);
          break;
        case "copy":
          setCopyOpen(true);
          break;
        case "remove-playlist":
          patchTemplate({ playlist_id: null });
          break;
        case "remove-video-language":
          patchTemplate({ video_language: null });
          break;
        case "remove-description-language":
          patchTemplate({ description_language: null });
          break;
        case "remove-category":
          patchTemplate({ category_id: null });
          break;
        case "delete":
          setConfirmDeleteOpen(true);
          break;
        default:
          break;
      }
    },
    [patchTemplate, template],
  );

  const confirmDelete = useCallback(() => {
    setConfirmDeleteOpen(false);
    if (!template) return;
    const guid = template.guid;
    const name = template.name;
    void api
      .deleteTemplate(guid)
      .then(() => {
        onRemoveTemplate(guid);
        onInfo(`Deleted template “${name}”.`);
      })
      .catch((error: unknown) => onError(`Could not delete template. ${errorMessage(error)}`));
  }, [onError, onInfo, onRemoveTemplate, template]);

  const confirmCopy = useCallback(
    (name: string) => {
      setCopyOpen(false);
      if (!template) return;
      const guid = template.guid;
      enqueue(async () => {
        try {
          const copy = await api.copyTemplate(guid, name);
          // App upserts the returned DTO (replace-or-append), then the
          // selection follows the new template.
          onReplaceTemplate(copy);
          onSelectGuid(copy.guid);
          onInfo(`Copied template “${copy.name}”.`);
        } catch (error) {
          onError(`Could not copy template. ${errorMessage(error)}`);
        }
      });
    },
    [enqueue, onError, onInfo, onReplaceTemplate, onSelectGuid, template],
  );

  const confirmAccountChange = useCallback(() => {
    const target = pendingAccount;
    setPendingAccount(null);
    if (!template || !target) return;
    const guid = template.guid;
    void api
      .setTemplateAccount(guid, target)
      .then((view) => {
        onReplaceTemplate(view);
        onRefresh(); // uploads were detached server-side; reload authoritative state
        onInfo("Template account changed. Uploads were detached from this template.");
      })
      .catch((error: unknown) => onError(`Could not change template account. ${errorMessage(error)}`));
  }, [onError, onInfo, onRefresh, onReplaceTemplate, pendingAccount, template]);

  /**
   * Schedule editor ACCEPT: one whole-object patch through the same queued
   * save, awaited. On rejection the shadow rolls back to the last
   * server-acknowledged schedule (`scheduleSeenRef`, kept by the adoption
   * effect above) so later inline commits build on valid state, and the
   * error rethrows so the dialog stays open showing it (design §4.6). On
   * success this parent closes the dialog.
   */
  const acceptScheduleEditor = useCallback(
    async (draft: Schedule): Promise<void> => {
      try {
        await commitSchedule(draft, { reportError: false });
      } catch (error) {
        const serverValue = scheduleSeenRef.current ?? template?.publish_at_schedule ?? null;
        if (template) {
          scheduleShadowRef.current = serverValue ? { guid: template.guid, value: serverValue } : null;
          scheduleSeenRef.current = serverValue;
        }
        throw error;
      }
      setScheduleEditorOpen(false);
    },
    [commitSchedule, template],
  );

  const filteredCount = filterTemplatesByAccount(templates, accountFilter).length;
  const schedule = template?.publish_at_schedule ?? null;
  // Draft source for the editor: the intended-value shadow (including a
  // still-queued inline edit), not the last-acked DTO — otherwise ACCEPT
  // would silently overwrite that pending edit (design §4.6).
  const intendedSchedule = (() => {
    const shadow = scheduleShadowRef.current;
    return shadow && template && shadow.guid === template.guid ? shadow.value : schedule;
  })();

  const kebabItems = template
    ? [
        { key: "finished", label: "Show finished uploads" },
        { key: "copy", label: "Copy template" },
        {
          key: "remove-playlist",
          label: "Remove playlist",
          separatorBefore: true,
          disabled: template.playlist_id === null,
          title: template.playlist_id === null ? "No playlist is set" : undefined,
        },
        {
          key: "remove-video-language",
          label: "Remove video language",
          disabled: template.video_language === null,
          title: template.video_language === null ? "No video language is set" : undefined,
        },
        {
          key: "remove-description-language",
          label: "Remove description language",
          disabled: template.description_language === null,
          title: template.description_language === null ? "No description language is set" : undefined,
        },
        {
          key: "remove-category",
          label: "Remove category",
          disabled: template.category_id === null,
          title: template.category_id === null ? "No category is set" : undefined,
        },
        { key: "delete", label: "Delete template", danger: true, separatorBefore: true },
      ]
    : [];

  return (
    <div className="template-screen">
      <div className="screen-head">
        <h2>Templates</h2>
        <p className="screen-count">
          Templates: {filteredCount}
          {accountFilter !== null ? ` of ${templates.length} shown` : ""}
        </p>
      </div>

      <div className="screen-selector-row">
        <TemplateSelect
          label="Template"
          templates={templates}
          accounts={accounts}
          accountFilter={accountFilter}
          value={template ? { Guid: template.guid } : "None"}
          onChange={(value) => onSelectGuid(value === "All" || value === "None" ? null : value.Guid)}
          includeAll={false}
          includeNone={false}
          disabled={templates.length === 0}
        />
        <button
          type="button"
          className="btn btn-secondary"
          onClick={onNewTemplate}
          disabled={accounts.length === 0}
          title={accounts.length === 0 ? "Add a YouTube account first" : "Create a new template"}
        >
          New template
        </button>
      </div>

      {!template ? (
        <div className="screen-empty">
          <p className="screen-empty-title">No template selected</p>
          <p className="screen-empty-hint">
            {templates.length === 0
              ? accounts.length === 0
                ? "Add a YouTube account first, then create a template."
                : "Create a template to reuse its title, tags, languages and playlist for uploads."
              : "Choose a template above to edit it."}
          </p>
          {accounts.length > 0 ? (
            <button type="button" className="btn btn-primary" onClick={onNewTemplate}>
              New template
            </button>
          ) : null}
        </div>
      ) : (
        <div className="template-editor">
          <div className="template-banner">
            {bannerUrl ? (
              <img className="template-banner-image" src={bannerUrl} alt="" />
            ) : (
              <div className="template-banner-placeholder" aria-hidden="true" />
            )}
            <KebabMenu label="Template actions" items={kebabItems} onSelect={runKebab} />
          </div>

          <fieldset className="form-group">
            <legend>VidUp display / settings</legend>

            <div className="field">
              <label className="field-label" htmlFor={`${baseId}-name`}>
                Name
              </label>
              <input
                id={`${baseId}-name`}
                className="field-input"
                type="text"
                value={nameDraft}
                onChange={(event) => changeName(event.currentTarget.value)}
                onBlur={() => flushName()}
                aria-invalid={nameInvalid || undefined}
                aria-describedby={nameInvalid ? `${baseId}-name-error` : undefined}
                autoComplete="off"
              />
              {nameInvalid ? (
                <p className="field-error" id={`${baseId}-name-error`}>
                  Template name must not be empty.
                </p>
              ) : null}
            </div>

            <div className="form-row">
              <SelectField
                label="Template mode"
                value={template.template_mode}
                onChange={(value) => patchTemplate({ template_mode: value as TemplateMode })}
                options={[
                  { value: "FolderBased", label: TEMPLATE_MODE_LABELS.FolderBased },
                  { value: "FileNameBased", label: TEMPLATE_MODE_LABELS.FileNameBased },
                ]}
              />
              <label className="toggle form-toggle">
                <input
                  type="checkbox"
                  checked={template.is_default}
                  onChange={(event) => patchTemplate({ is_default: event.currentTarget.checked })}
                />
                <span>Default template</span>
              </label>
            </div>
            <p className="field-hint">
              How this template is assigned automatically: by project folder, or by part of the file name. A
              default template is used for files outside every project folder.
            </p>

            {template.template_mode === "FolderBased" ? (
              <PathField
                label="Project root folder"
                value={template.root_folder_path}
                kind="folder"
                onChange={(value) => patchTemplate({ root_folder_path: value })}
                onError={onError}
              />
            ) : (
              <div className="field">
                <label className="field-label" htmlFor={`${baseId}-part`}>
                  Part of file name
                </label>
                <input
                  id={`${baseId}-part`}
                  className="field-input"
                  type="text"
                  value={partDraft}
                  onChange={(event) => changePart(event.currentTarget.value)}
                  onBlur={() => flushPart()}
                  autoComplete="off"
                />
                <span className="field-hint">
                  Files whose name contains this text get this template automatically.
                </span>
              </div>
            )}

            <PathField
              label="Image"
              value={template.image_file_path}
              kind="image"
              onChange={(value) => setImage("Banner", value)}
              onError={onError}
            />
            {imageHints.Banner ? <p className="field-hint">{imageHints.Banner}</p> : null}
            <p className="field-hint">Banner shown on uploads in the upload list. Recommended size: 620 × 50 px.</p>

            <PathField
              label="Thumbnail folder"
              value={template.thumbnail_folder_path}
              kind="folder"
              onChange={(value) => patchTemplate({ thumbnail_folder_path: value })}
              onError={onError}
            />
            <p className="field-hint">
              Thumbnails are matched by file name (without extension) in this folder, then in the video's folder.
            </p>

            <PathField
              label="Fallback thumbnail"
              value={template.thumbnail_fallback_file_path}
              kind="image"
              onChange={(value) => setImage("FallbackThumbnail", value)}
              onError={onError}
            />
            {imageHints.FallbackThumbnail ? (
              <p className="field-hint">{imageHints.FallbackThumbnail}</p>
            ) : null}

            <PathField
              label="Placeholder folder"
              value={template.placeholder_folder_path}
              kind="folder"
              onChange={(value) => patchTemplate({ placeholder_folder_path: value })}
              onError={onError}
            />
            <p className="field-hint">
              Folder with placeholder text files named like the video (without extension), for #0#, #1# replacements.
            </p>

            <AccountSelect
              label="YouTube account"
              accounts={accounts}
              value={template.youtube_account_id}
              onChange={(value) => {
                if (value !== null && value !== template.youtube_account_id) setPendingAccount(value);
              }}
              includeAll={false}
            />
          </fieldset>

          <fieldset className="form-group">
            <legend>YouTube standard</legend>

            <div className="field">
              <div className="field-label-row">
                <label className="field-label" htmlFor={`${baseId}-title`}>
                  Title
                </label>
                <span className="field-counter">
                  <CharCounter id={`${baseId}-title-counter`} value={titleDraft} max={TITLE_LIMIT} />
                </span>
              </div>
              <input
                id={`${baseId}-title`}
                className="field-input"
                type="text"
                value={titleDraft}
                onChange={(event) => changeTitle(event.currentTarget.value)}
                onBlur={() => flushTitle()}
                aria-invalid={hasYoutubeInvalidChars(titleDraft) || undefined}
                aria-describedby={`${baseId}-title-counter${hasYoutubeInvalidChars(titleDraft) ? ` ${baseId}-title-error` : ""}`}
                autoComplete="off"
                title="Placeholders #0#, #1#, … are replaced from the file name and placeholder files."
              />
              {hasYoutubeInvalidChars(titleDraft) ? (
                <p className="field-error" id={`${baseId}-title-error`}>
                  Characters &lt; and &gt; not allowed.
                </p>
              ) : null}
            </div>

            <div className="field">
              <div className="field-label-row">
                <label className="field-label" htmlFor={`${baseId}-description`}>
                  Description
                </label>
                <span className="field-counter">
                  <CharCounter
                    id={`${baseId}-description-counter`}
                    value={descriptionDraft}
                    max={DESCRIPTION_LIMIT}
                  />
                </span>
              </div>
              <textarea
                id={`${baseId}-description`}
                className="field-input upload-textarea"
                rows={4}
                value={descriptionDraft}
                onChange={(event) => changeDescription(event.currentTarget.value)}
                onBlur={() => flushDescription()}
                aria-invalid={hasYoutubeInvalidChars(descriptionDraft) || undefined}
                aria-describedby={`${baseId}-description-counter${hasYoutubeInvalidChars(descriptionDraft) ? ` ${baseId}-description-error` : ""}`}
              />
              {hasYoutubeInvalidChars(descriptionDraft) ? (
                <p className="field-error" id={`${baseId}-description-error`}>
                  Characters &lt; and &gt; not allowed.
                </p>
              ) : null}
            </div>

            <div className="field">
              <div className="field-label-row">
                <label className="field-label" htmlFor={`${baseId}-tags`}>
                  Tags
                </label>
                <span className="field-counter">
                  <CharCounter id={`${baseId}-tags-counter`} kind="tags" value={tagsDraft} max={TAGS_LIMIT} />
                </span>
              </div>
              <input
                id={`${baseId}-tags`}
                className="field-input"
                type="text"
                value={tagsDraft}
                onChange={(event) => changeTags(event.currentTarget.value)}
                onBlur={() => flushTags()}
                aria-invalid={hasYoutubeInvalidChars(tagsDraft) || undefined}
                aria-describedby={`${baseId}-tags-counter${hasYoutubeInvalidChars(tagsDraft) ? ` ${baseId}-tags-error` : ""}`}
                autoComplete="off"
                title="Enter tags comma separated, e.g. 'tag 1,tag 2,tag 3'."
              />
              {hasYoutubeInvalidChars(tagsDraft) ? (
                <p className="field-error" id={`${baseId}-tags-error`}>
                  Characters &lt; and &gt; not allowed.
                </p>
              ) : null}
            </div>

            <VisibilitySelect
              label="Visibility"
              value={template.visibility}
              onChange={(value) => patchTemplate({ visibility: value })}
            />

            <div className="field">
              <label className="toggle">
                <input
                  type="checkbox"
                  checked={template.use_publish_at_schedule}
                  onChange={(event) =>
                    patchTemplate({ use_publish_at_schedule: event.currentTarget.checked })
                  }
                />
                <span>Use publish-at schedule</span>
              </label>
              {template.use_publish_at_schedule ? (
                <span className="field-hint">A publish-at schedule keeps visibility Private.</span>
              ) : null}
            </div>

            {schedule ? (
              <div className="schedule-basic">
                <div className="form-row">
                  <SelectField
                    label="Schedule frequency"
                    value={schedule.scheduleFrequency}
                    onChange={(value) =>
                      commitSchedule({ scheduleFrequency: value as ScheduleFrequency })
                    }
                    options={(Object.keys(SCHEDULE_FREQUENCY_LABELS) as ScheduleFrequency[]).map((key) => ({
                      value: key,
                      label: SCHEDULE_FREQUENCY_LABELS[key],
                    }))}
                  />
                  <button
                    type="button"
                    className="btn btn-secondary schedule-edit-btn"
                    onClick={() => {
                      setScheduleEditorNow(currentLocalNaiveDateTime());
                      setScheduleEditorOpen(true);
                    }}
                  >
                    <Pencil aria-hidden="true" strokeWidth={1.5} size={14} />
                    Edit schedule…
                  </button>
                </div>
                <p className="field-hint">
                  Basic fields save right away. Use “Edit schedule…” for the days and time slots of each frequency.
                </p>

                <div className="form-row">
                  <div className="field">
                    <label className="field-label" htmlFor={`${baseId}-sched-start`}>
                      Start date
                    </label>
                    <input
                      id={`${baseId}-sched-start`}
                      type="date"
                      className="field-input"
                      value={naiveDateTimeDate(schedule.startDate)}
                      onChange={(event) => {
                        const date = event.currentTarget.value;
                        if (!date) return;
                        commitSchedule({ startDate: `${date}${schedule.startDate.slice(10) || "T00:00:00"}` });
                      }}
                    />
                  </div>
                  <div className="field">
                    <span className="field-label">Uploaded until</span>
                    <span className="field-readonly tabular-nums">
                      {formatNaiveDateTime(schedule.uploadedUntil)}
                    </span>
                  </div>
                </div>
                {schedule.ignoreUploadsBefore ? (
                  <p className="field-hint tabular-nums">
                    Ignore uploads before: {formatNaiveDateTime(schedule.ignoreUploadsBefore)}
                  </p>
                ) : null}

                {schedule.scheduleFrequency === "SpecificDate" ? (
                  <div className="form-row">
                    <div className="field">
                      <label className="field-label" htmlFor={`${baseId}-sched-specific-date`}>
                        Specific date
                      </label>
                      <input
                        id={`${baseId}-sched-specific-date`}
                        type="date"
                        className="field-input"
                        value={naiveDateTimeDate(schedule.specificDateDateTime)}
                        onChange={(event) => {
                          const date = event.currentTarget.value;
                          if (!date) return;
                          commitSchedule({
                            specificDateDateTime: `${date}${schedule.specificDateDateTime.slice(10) || "T00:00:00"}`,
                          });
                        }}
                      />
                    </div>
                    <div className="field">
                      <label className="field-label" htmlFor={`${baseId}-sched-specific-time`}>
                        Time
                      </label>
                      <input
                        id={`${baseId}-sched-specific-time`}
                        type="time"
                        className="field-input"
                        value={schedule.specificDateDateTime.slice(11, 16)}
                        onChange={(event) => {
                          const time = event.currentTarget.value;
                          if (!time) return;
                          commitSchedule({
                            specificDateDateTime: `${naiveDateTimeDate(schedule.specificDateDateTime)}T${scheduleTimeWithSeconds(schedule.specificDateDateTime.slice(11), time)}`,
                          });
                        }}
                      />
                    </div>
                  </div>
                ) : null}

                {schedule.scheduleFrequency === "Daily" ? (
                  <div className="form-row">
                    <NumberField
                      id={`${baseId}-sched-daily-freq`}
                      label="Every N days"
                      value={schedule.dailyDayFrequency}
                      onCommit={(value) => commitSchedule({ dailyDayFrequency: value })}
                    />
                    <div className="field">
                      <label className="field-label" htmlFor={`${baseId}-sched-daily-time`}>
                        Default time
                      </label>
                      <input
                        id={`${baseId}-sched-daily-time`}
                        type="time"
                        className="field-input"
                        value={schedule.dailyDefaultTime.slice(0, 5)}
                        onChange={(event) => {
                          const time = event.currentTarget.value;
                          if (time) commitSchedule({ dailyDefaultTime: scheduleTimeWithSeconds(schedule.dailyDefaultTime, time) });
                        }}
                      />
                    </div>
                  </div>
                ) : null}

                {schedule.scheduleFrequency === "Weekly" ? (
                  <div className="form-row">
                    <NumberField
                      id={`${baseId}-sched-weekly-freq`}
                      label="Every N weeks"
                      value={schedule.weeklyWeekFrequency}
                      onCommit={(value) => commitSchedule({ weeklyWeekFrequency: value })}
                    />
                    <div className="field">
                      <label className="field-label" htmlFor={`${baseId}-sched-weekly-time`}>
                        Default time
                      </label>
                      <input
                        id={`${baseId}-sched-weekly-time`}
                        type="time"
                        className="field-input"
                        value={schedule.weeklyDefaultTime.slice(0, 5)}
                        onChange={(event) => {
                          const time = event.currentTarget.value;
                          if (time) commitSchedule({ weeklyDefaultTime: scheduleTimeWithSeconds(schedule.weeklyDefaultTime, time) });
                        }}
                      />
                    </div>
                  </div>
                ) : null}

                {schedule.scheduleFrequency === "Monthly" ? (
                  <>
                    <div className="form-row">
                      <NumberField
                        id={`${baseId}-sched-monthly-freq`}
                        label="Every N months"
                        value={schedule.monthlyMonthFrequency}
                        onCommit={(value) => commitSchedule({ monthlyMonthFrequency: value })}
                      />
                      <div className="field">
                        <label className="field-label" htmlFor={`${baseId}-sched-monthly-time`}>
                          Default time
                        </label>
                        <input
                          id={`${baseId}-sched-monthly-time`}
                          type="time"
                          className="field-input"
                          value={schedule.monthlyDefaultTime.slice(0, 5)}
                          onChange={(event) => {
                            const time = event.currentTarget.value;
                            if (time) commitSchedule({ monthlyDefaultTime: scheduleTimeWithSeconds(schedule.monthlyDefaultTime, time) });
                          }}
                        />
                      </div>
                    </div>
                    <label className="toggle">
                      <input
                        type="checkbox"
                        checked={schedule.monthlyMonthDateBased}
                        onChange={(event) =>
                          commitSchedule({ monthlyMonthDateBased: event.currentTarget.checked })
                        }
                      />
                      <span>Date based (days of month)</span>
                    </label>
                  </>
                ) : null}
              </div>
            ) : null}
          </fieldset>

          <fieldset className="form-group">
            <legend>YouTube advanced</legend>
            <div className="form-row">
              <LanguageSelect
                label="Video language"
                value={template.video_language}
                onChange={(value) => patchTemplate({ video_language: value })}
                showEnglishOnly
              />
              <CategorySelect
                label="Category"
                value={template.category_id}
                onChange={(value) => patchTemplate({ category_id: value })}
              />
            </div>
            <LanguageSelect
              label="Description language"
              value={template.description_language}
              onChange={(value) => patchTemplate({ description_language: value })}
              showEnglishOnly
            />
            <p className="field-hint">Video language is the default audio track; description language covers title and description.</p>
          </fieldset>

          <fieldset className="form-group">
            <legend>YouTube playlist</legend>
            <PlaylistSelect
              label="Playlist"
              playlists={playlists}
              accounts={accounts}
              accountFilter={template.youtube_account_id}
              value={template.playlist_id}
              onChange={(value) => patchTemplate({ playlist_id: value })}
            />
            <label className="toggle">
              <input
                type="checkbox"
                checked={template.set_playlist_after_publication}
                onChange={(event) =>
                  patchTemplate({ set_playlist_after_publication: event.currentTarget.checked })
                }
              />
              <span>Set playlist after publication</span>
            </label>
            <p className="field-hint">
              The playlist is then not set at upload time; use “Set Playlists” in the Playlists tab to add published
              videos afterwards.
            </p>
          </fieldset>

          <fieldset className="form-group">
            <legend>Automation</legend>
            <label className="toggle">
              <input
                type="checkbox"
                checked={template.enable_automation}
                onChange={(event) => patchTemplate({ enable_automation: event.currentTarget.checked })}
              />
              <span>Enable automation</span>
            </label>
            <p className="field-hint">After changing automation settings, restart VidUp to take over the change.</p>

            <fieldset className="form-subgroup" disabled={!template.enable_automation}>
              <legend className="sr-only">Automation options</legend>
              <label className="toggle">
                <input
                  type="checkbox"
                  checked={automationSettings?.add_new_files_automatically ?? false}
                  onChange={(event) =>
                    commitAutomation({ add_new_files_automatically: event.currentTarget.checked })
                  }
                />
                <span>Add new files automatically</span>
              </label>

              <div className="field">
                <label className="field-label" htmlFor={`${baseId}-auto-filter`}>
                  File filter
                </label>
                <input
                  id={`${baseId}-auto-filter`}
                  className="field-input"
                  type="text"
                  value={fileFilterDraft}
                  onChange={(event) => changeFileFilter(event.currentTarget.value)}
                  onBlur={() => flushFileFilter()}
                  autoComplete="off"
                  placeholder="*.mkv, *rendered.mkv"
                />
                <span className="field-hint">Comma-separated patterns; only matching files are added automatically.</span>
              </div>

              <PathField
                label="Deviating folder"
                value={automationSettings?.deviating_folder_path ?? null}
                kind="folder"
                onChange={(value) => commitAutomation({ deviating_folder_path: value })}
                onError={onError}
                disabled={!template.enable_automation}
              />

              <SelectField
                label="Add with status"
                value={automationSettings?.add_with_status ?? "ReadyForUpload"}
                onChange={(value) =>
                  commitAutomation({
                    add_with_status: value as AutomationSettingsView["add_with_status"],
                  })
                }
                options={["ReadyForUpload", "Paused", "Stopped"].map((status) => ({
                  value: status,
                  label: uploadStatusLabel(status as AutomationSettingsView["add_with_status"]),
                }))}
              />

              <label className="toggle">
                <input
                  type="checkbox"
                  checked={automationSettings?.start_uploading_after_add ?? false}
                  onChange={(event) =>
                    commitAutomation({ start_uploading_after_add: event.currentTarget.checked })
                  }
                />
                <span>Start upload after a Ready-for-Upload file was added</span>
              </label>

              <p className="form-subheading">Execute after…</p>
              <PathField
                label="Each upload"
                value={automationSettings?.execute_after_each_path ?? null}
                kind="file"
                onChange={(value) => commitAutomation({ execute_after_each_path: value })}
                onError={onError}
                disabled={!template.enable_automation}
              />
              <PathField
                label="All template uploads"
                value={automationSettings?.execute_after_template_path ?? null}
                kind="file"
                onChange={(value) => commitAutomation({ execute_after_template_path: value })}
                onError={onError}
                disabled={!template.enable_automation}
              />
              <PathField
                label="All uploads"
                value={automationSettings?.execute_after_all_path ?? null}
                kind="file"
                onChange={(value) => commitAutomation({ execute_after_all_path: value })}
                onError={onError}
                disabled={!template.enable_automation}
              />
            </fieldset>
          </fieldset>
        </div>
      )}
      <CopyTemplateDialog
        open={copyOpen}
        initialName={template ? `Copy of ${template.name}` : ""}
        onConfirm={confirmCopy}
        onCancel={() => setCopyOpen(false)}
      />
      <ConfirmDialog
        open={confirmDeleteOpen}
        title={`Delete template “${template?.name ?? ""}”?`}
        message="This template will be removed. Uploads that used it keep their values but lose the template link. This cannot be undone."
        confirmLabel="Delete template"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setConfirmDeleteOpen(false)}
      />
      <ConfirmDialog
        open={pendingAccount !== null}
        title="Change template account?"
        message="WARNING! If you change the account, the template will be removed from all uploads belonging to this template until now!"
        confirmLabel="Change account"
        danger
        onConfirm={confirmAccountChange}
        onCancel={() => setPendingAccount(null)}
      />
      {intendedSchedule ? (
        <ScheduleEditorDialog
          open={scheduleEditorOpen}
          schedule={intendedSchedule}
          now={scheduleEditorNow}
          onAccept={acceptScheduleEditor}
          onCancel={() => setScheduleEditorOpen(false)}
        />
      ) : null}
      <FinishedUploadsDialog
        open={finishedOpen}
        templateGuid={template?.guid ?? null}
        onClose={() => setFinishedOpen(false)}
      />
    </div>
  );
}

// ---------------------------------------------------------------------------
// New-template dialog (C# NewTemplateControl / NewTemplateViewModel)
// ---------------------------------------------------------------------------

export interface NewTemplateDialogProps {
  open: boolean;
  accounts: import("../types").AccountView[];
  templates: TemplateView[];
  accountFilter: AccountFilter;
  onClose: () => void;
  onCreated: (view: TemplateView) => void;
  onError: (message: string) => void;
}

export function NewTemplateDialog({ open, accounts, templates, accountFilter, onClose, onCreated, onError }: NewTemplateDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  const baseId = useId();
  const [name, setName] = useState("");
  const [imagePath, setImagePath] = useState<string | null>(null);
  const [accountId, setAccountId] = useState<Uuid | "">("");
  const [mode, setMode] = useState<TemplateMode>("FolderBased");
  const [rootFolder, setRootFolder] = useState<string | null>(null);
  const [partOfName, setPartOfName] = useState("");
  const [nameError, setNameError] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      setName("");
      setImagePath(null);
      setMode("FolderBased");
      setRootFolder(null);
      setPartOfName("");
      setNameError(false);
      setBusy(false);
      setAccountId(resolveFallbackAccountId(accounts, accountFilter) ?? "");
      if (!dialog.open) dialog.showModal();
      nameRef.current?.focus();
    } else if (dialog.open) {
      dialog.close();
    }
    // accounts/accountFilter intentionally read at open time only
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  async function create() {
    if (name.trim() === "") {
      setNameError(true);
      nameRef.current?.focus();
      return;
    }
    if (accountId === "") {
      onError("Choose a YouTube account for the new template.");
      return;
    }
    setBusy(true);
    try {
      // C# passes both mode fields as entered regardless of the active
      // mode (`TemplateRibbonViewModel.cs:239`); Rust stores both as
      // given (`create_template_impl`). Switching mode keeps the
      // inactive field's state, so submit both unchanged.
      const view = await api.createTemplate({
        name,
        image_file_path: imagePath,
        template_mode: mode,
        root_folder_path: rootFolder,
        part_of_file_name: partOfName || null,
        youtube_account_id: accountId,
      });
      onCreated(view);
      onClose();
    } catch (error) {
      onError(`Could not create template. ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  // C# shows an info icon when the chosen file's name already exists in
  // the template images folder (`StringIsNullOrNotFileExistsCollapsedConverter`
  // + `NewTemplateControl.xaml:35` tooltip). The frontend approximates the
  // filesystem check against existing templates' image file names.
  const imageCollides = imageFileNameCollides(templates, imagePath);

  return (
    <dialog
      ref={dialogRef}
      className="dialog"
      aria-labelledby={`${baseId}-title`}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <h2 className="dialog-title" id={`${baseId}-title`}>
        New template
      </h2>
      <div className="dialog-body">
        <div className="field">
          <label className="field-label" htmlFor={`${baseId}-name`}>
            Template name
          </label>
          <input
            id={`${baseId}-name`}
            ref={nameRef}
            className="field-input"
            type="text"
            value={name}
            onChange={(event) => {
              setName(event.currentTarget.value);
              if (event.currentTarget.value.trim() !== "") setNameError(false);
            }}
            aria-invalid={nameError || undefined}
            aria-describedby={nameError ? `${baseId}-name-error` : undefined}
            autoComplete="off"
          />
          {nameError ? (
            <p className="field-error" id={`${baseId}-name-error`} role="alert">
              Enter a template name.
            </p>
          ) : null}
        </div>

        <PathField label="Template image" value={imagePath} kind="image" onChange={setImagePath} onError={onError} />
        {imageCollides ? (
          <p className="field-hint">File does exist. Current file will be renamed in VidUp&rsquo;s template images folder.</p>
        ) : null}
        <p className="field-hint">Banner for uploads in the upload list. Recommended size: 618 × 50 px.</p>

        <AccountSelect
          label="YouTube account"
          accounts={accounts}
          value={accountId === "" ? null : accountId}
          onChange={(value) => setAccountId(value ?? "")}
          includeAll={false}
        />

        <SelectField
          label="Mode"
          value={mode}
          onChange={(value) => setMode(value as TemplateMode)}
          options={[
            { value: "FolderBased", label: TEMPLATE_MODE_LABELS.FolderBased },
            { value: "FileNameBased", label: TEMPLATE_MODE_LABELS.FileNameBased },
          ]}
        />
        {mode === "FolderBased" ? (
          <PathField label="Root folder" value={rootFolder} kind="folder" onChange={setRootFolder} onError={onError} />
        ) : (
          <div className="field">
            <label className="field-label" htmlFor={`${baseId}-part`}>
              Part of file name
            </label>
            <input
              id={`${baseId}-part`}
              className="field-input"
              type="text"
              value={partOfName}
              onChange={(event) => setPartOfName(event.currentTarget.value)}
              autoComplete="off"
            />
          </div>
        )}
      </div>
      <div className="dialog-actions">
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void create()}>
          Create template
        </button>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={onClose}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
