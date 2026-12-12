import { useRef } from "react";
import type { KeyboardEvent } from "react";
import {
  Calendar,
  FilePlus,
  FileUp,
  Heart,
  Info,
  ListChecks,
  ListMusic,
  Menu,
  Play,
  Plus,
  Square,
  Trash,
  UserPlus,
  type LucideIcon,
} from "lucide-react";

import { filterTemplatesByAccount } from "../logic";
import type { AccountView, PlaylistView, TemplateView, Uuid } from "../types";
import type { AccountFilter } from "../logic";
import type { AppStatus } from "../types";
import { AccountSelect, PlaylistSelect, TemplateSelect } from "./Selectors";

export const MAIN_TABS = [
  { name: "UPLOAD", icon: FileUp },
  { name: "TEMPLATES", icon: FilePlus },
  { name: "PLAYLISTS", icon: ListMusic },
  { name: "SETTINGS", icon: UserPlus },
  { name: "VIDUP", icon: Info },
] as const satisfies readonly { name: string; icon: LucideIcon }[];

export interface RibbonProps {
  activeTab: number;
  onSelectTab: (tab: number) => void;
  // UPLOAD
  appStatus: AppStatus;
  resumeUploads: boolean;
  onResumeUploadsChange: (value: boolean) => void;
  onStartUploads: () => void;
  onStopUploads: () => void;
  onAddFiles: () => void;
  canAddFiles: boolean;
  onToggleDrawer: () => void;
  drawerOpen: boolean;
  onRemoveFinishedUploads: () => void;
  keepLastUploadPerTemplate: boolean;
  onKeepLastUploadPerTemplateChange: (value: boolean) => void;
  // SETTINGS / accounts
  accounts: AccountView[];
  accountFilter: AccountFilter;
  onAccountFilterChange: (value: AccountFilter) => void;
  onNewAccount: () => void;
  // TEMPLATES
  templates: TemplateView[];
  selectedTemplateGuid: Uuid | null;
  onSelectedTemplateChange: (guid: Uuid | null) => void;
  onNewTemplate: () => void;
  onOpenScheduleOverview: () => void;
  // PLAYLISTS
  playlists: PlaylistView[];
  selectedPlaylistId: string | null;
  onSelectedPlaylistChange: (id: string | null) => void;
  onImportPlaylists: () => void;
  onCreatePlaylist: () => void;
  onSetPlaylists: () => void;
  setPlaylistsBusy: boolean;
  autoSetPlaylists: boolean;
  onAutoSetPlaylistsChange: (value: boolean) => void;
  // VIDUP
  onOpenAbout: () => void;
  onOpenDonate: () => void;
}

function RibbonButton({
  icon: Icon,
  label,
  onClick,
  disabled = false,
  title,
  ariaLabel,
  ariaExpanded,
  ariaPressed,
  id,
}: {
  icon: LucideIcon;
  label: string;
  onClick?: () => void;
  disabled?: boolean;
  title?: string;
  ariaLabel?: string;
  ariaExpanded?: boolean;
  ariaPressed?: boolean;
  id?: string;
}) {
  const reason = title ?? (disabled ? `${label} — not available yet` : label);
  return (
    <button
      type="button"
      id={id}
      className="ribbon-btn"
      onClick={disabled ? undefined : onClick}
      // `aria-disabled` (focusable + no-op) instead of native `disabled`
      // so the reason stays reachable; the reason also rides along as
      // screen-reader-only text because `title` alone is mouse-only
      // (Task 9).
      aria-disabled={disabled ? true : undefined}
      title={reason}
      aria-label={ariaLabel}
      aria-expanded={ariaExpanded}
      aria-pressed={ariaPressed}
    >
      <Icon className="ribbon-icon" aria-hidden="true" strokeWidth={1.5} size={24} />
      <span className="ribbon-label">{label}</span>
      {disabled ? <span className="sr-only"> — {reason}</span> : null}
    </button>
  );
}

function Separator() {
  return <span className="ribbon-separator" aria-hidden="true" />;
}

/**
 * 5-tab ribbon. C# `MainWindow.xaml` tab order + per-tab ribbons;
 * screens are Tasks 7-8 — controls for them render disabled with an
 * honest tooltip rather than pretending to work. Nothing renders a
 * dead button claiming function.
 */
export function Ribbon(props: RibbonProps) {
  const { activeTab, onSelectTab } = props;
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);

  function selectTab(index: number) {
    const clamped = (index + MAIN_TABS.length) % MAIN_TABS.length;
    onSelectTab(clamped);
    tabRefs.current[clamped]?.focus();
  }

  function onTabKeyDown(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown":
        event.preventDefault();
        selectTab(index + 1);
        break;
      case "ArrowLeft":
      case "ArrowUp":
        event.preventDefault();
        selectTab(index - 1);
        break;
      case "Home":
        event.preventDefault();
        selectTab(0);
        break;
      case "End":
        event.preventDefault();
        selectTab(MAIN_TABS.length - 1);
        break;
      default:
        break;
    }
  }

  return (
    <div className="ribbon-shell" data-drawer-background>
      <div className="tablist-wrap">
        <div role="tablist" aria-label="Main sections" className="tablist">
          {MAIN_TABS.map((tab, index) => {
            const TabIcon = tab.icon;
            const selected = activeTab === index;
            return (
              <button
                key={tab.name}
                ref={(node) => {
                  tabRefs.current[index] = node;
                }}
                type="button"
                role="tab"
                id={`tab-${index}`}
                aria-selected={selected}
                // Only the active tab's panel is mounted; naming a
                // nonexistent panel on inactive tabs dangles (Task 9).
                aria-controls={selected ? `tab-panel-${index}` : undefined}
                tabIndex={selected ? 0 : -1}
                className={selected ? "tab tab-active" : "tab"}
                onClick={() => onSelectTab(index)}
                onKeyDown={(event) => onTabKeyDown(event, index)}
              >
                <TabIcon className="tab-icon" aria-hidden="true" strokeWidth={1.5} size={16} />
                <span>{tab.name}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* The ribbon is a toolbar for the active tab, not the tabpanel:
          each tab's `aria-controls` points at the screen section in
          `App` (`tab-panel-<index>`), which owns `role="tabpanel"`. */}
      <div className="ribbon" role="region" aria-label={`${MAIN_TABS[activeTab]?.name ?? ""} ribbon`}>
        <div className="ribbon-panel" data-active-tab={activeTab}>
          {activeTab === 0 ? renderUpload(props) : null}
          {activeTab === 1 ? renderTemplates(props) : null}
          {activeTab === 2 ? renderPlaylists(props) : null}
          {activeTab === 3 ? renderSettings(props) : null}
          {activeTab === 4 ? renderVidup(props) : null}
        </div>
      </div>
    </div>
  );
}

function renderUpload(props: RibbonProps) {
  const running = props.appStatus === "running";
  return (
    <div className="ribbon-groups">
      <div className="ribbon-group">
        <RibbonButton
          id="ribbon-advanced-options"
          icon={Menu}
          label="Advanced Options"
          title="Advanced Options."
          onClick={props.onToggleDrawer}
          ariaExpanded={props.drawerOpen}
        />
      </div>
      <Separator />
      <div className="ribbon-group">
        <RibbonButton
          icon={FilePlus}
          label="Add Files"
          title={
            props.canAddFiles
              ? "Add files; you can also drop files anywhere on the menu."
              : "Add Files — no YouTube account exists yet. Add an account first."
          }
          onClick={props.onAddFiles}
          disabled={!props.canAddFiles}
        />
      </div>
      <Separator />
      <div className="ribbon-group">
        <RibbonButton
          icon={Play}
          label="Start Upload"
          onClick={props.onStartUploads}
          disabled={running}
          title={running ? "An upload session is already running" : "Start Upload"}
        />
        <label className="toggle toggle-stacked">
          <input
            type="checkbox"
            checked={props.resumeUploads}
            onChange={(event) => props.onResumeUploadsChange(event.currentTarget.checked)}
          />
          <span>Resume Upload</span>
        </label>
      </div>
      <RibbonButton
        icon={Square}
        label="Stop Upload"
        onClick={props.onStopUploads}
        disabled={!running}
        title={running ? "Stop Upload" : "No upload session is running"}
      />
      <Separator />
      <div className="ribbon-group">
        <RibbonButton icon={Trash} label="Remove Uploads" onClick={props.onRemoveFinishedUploads} />
        <label className="toggle toggle-stacked">
          <input
            type="checkbox"
            checked={props.keepLastUploadPerTemplate}
            onChange={(event) => props.onKeepLastUploadPerTemplateChange(event.currentTarget.checked)}
          />
          <span>Keep last upload</span>
        </label>
      </div>
    </div>
  );
}

function renderTemplates(props: RibbonProps) {
  const filtered = filterTemplatesByAccount(props.templates, props.accountFilter);
  const firstValue = filtered[0] ? ({ Guid: filtered[0].guid } as const) : ("All" as const);
  const value = props.selectedTemplateGuid ? ({ Guid: props.selectedTemplateGuid } as const) : firstValue;
  const noAccounts = props.accounts.length === 0;
  return (
    <div className="ribbon-groups">
      <div className="ribbon-group">
        <RibbonButton
          icon={Plus}
          label="New Template"
          onClick={props.onNewTemplate}
          disabled={noAccounts}
          title={noAccounts ? "New Template — add a YouTube account first" : "Create a new template"}
        />
      </div>
      <Separator />
      <div className="ribbon-group ribbon-group-wide">
        <TemplateSelect
          label="Template"
          templates={props.templates}
          accounts={props.accounts}
          accountFilter={props.accountFilter}
          value={value}
          onChange={(selected) =>
            props.onSelectedTemplateChange(selected === "All" || selected === "None" ? null : selected.Guid)
          }
          includeAll={false}
          includeNone={false}
          disabled={filtered.length === 0}
        />
      </div>
      <Separator />
      <div className="ribbon-group">
        <RibbonButton
          icon={Calendar}
          label="Schedule Overview"
          onClick={props.onOpenScheduleOverview}
          title="Show this month's publish schedule"
        />
      </div>
    </div>
  );
}

function renderPlaylists(props: RibbonProps) {
  const noAccounts = props.accounts.length === 0;
  return (
    <div className="ribbon-groups">
      <div className="ribbon-group">
        <RibbonButton
          icon={Plus}
          label="New Playlist"
          onClick={props.onCreatePlaylist}
          disabled={noAccounts}
          title={noAccounts ? "New Playlist — add a YouTube account first" : "Create a playlist on YouTube"}
        />
        <RibbonButton
          icon={ListMusic}
          label="Import Playlist"
          onClick={props.onImportPlaylists}
          disabled={noAccounts}
          title={noAccounts ? "Import Playlist — add a YouTube account first" : "Import playlists from YouTube"}
        />
      </div>
      <Separator />
      <div className="ribbon-group ribbon-group-wide">
        <PlaylistSelect
          label="Playlist"
          playlists={props.playlists}
          accounts={props.accounts}
          accountFilter={props.accountFilter}
          value={props.selectedPlaylistId}
          onChange={props.onSelectedPlaylistChange}
          includeNone={false}
          disabled={props.playlists.length === 0}
        />
      </div>
      <Separator />
      <div className="ribbon-group">
        <RibbonButton
          icon={ListChecks}
          label="Set Playlists"
          onClick={props.onSetPlaylists}
          disabled={props.setPlaylistsBusy || noAccounts}
          title={
            props.setPlaylistsBusy
              ? "Setting playlists is running…"
              : noAccounts
                ? "Set Playlists — add a YouTube account first"
                : "Add published videos to their template playlists"
          }
        />
        <label className="toggle toggle-stacked">
          <input
            type="checkbox"
            checked={props.autoSetPlaylists}
            onChange={(event) => props.onAutoSetPlaylistsChange(event.currentTarget.checked)}
          />
          <span>Auto Set Playlists</span>
        </label>
      </div>
      {/* Auto-setting-playlists indicator lives on the status bar (C# right side). */}
    </div>
  );
}

function renderSettings(props: RibbonProps) {
  return (
    <div className="ribbon-groups">
      <div className="ribbon-group">
        <RibbonButton
          icon={UserPlus}
          label="New YT Account"
          onClick={props.onNewAccount}
          title="Add a new YouTube account"
        />
      </div>
      <Separator />
      <div className="ribbon-group ribbon-group-wide">
        <AccountSelect
          label="Account"
          accounts={props.accounts}
          value={props.accountFilter}
          onChange={props.onAccountFilterChange}
          includeAll
        />
      </div>
    </div>
  );
}

function renderVidup(props: RibbonProps) {
  return (
    <div className="ribbon-groups">
      <div className="ribbon-group">
        <RibbonButton icon={Heart} label="Donate" onClick={props.onOpenDonate} />
      </div>
      <Separator />
      <div className="ribbon-group">
        <RibbonButton icon={Info} label="About" onClick={props.onOpenAbout} />
      </div>
    </div>
  );
}

