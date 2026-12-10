import { useEffect, useId, useState } from "react";
import type { ReactNode } from "react";

import { getCategories, getCultures } from "../api";
import {
  VISIBILITIES,
  availableTemplates,
  decodeTemplateSelector,
  encodeTemplateSelector,
  filterPlaylistsByAccount,
  visibilityLabel,
  type AccountFilter,
} from "../logic";
import type {
  AccountView,
  BulkTemplateSelector,
  CategoryView,
  CultureView,
  PlaylistView,
  TemplateView,
  Uuid,
  Visibility,
} from "../types";

// ---------------------------------------------------------------------------
// Shared list fetches
// ---------------------------------------------------------------------------

// Every upload card mounts several selects, so cache the embedded list
// per filter instead of invoking once per card. Rejected promises are
// evicted so a later mount can retry.
const culturesCache = new Map<string, Promise<CultureView[]>>();

function loadCultures(filter: string | null): Promise<CultureView[]> {
  const key = filter ?? "";
  let pending = culturesCache.get(key);
  if (pending === undefined) {
    pending = getCultures(filter).catch((error: unknown) => {
      culturesCache.delete(key);
      throw error;
    });
    culturesCache.set(key, pending);
  }
  return pending;
}

let categoriesPromise: Promise<CategoryView[]> | null = null;

function loadCategories(): Promise<CategoryView[]> {
  if (categoriesPromise === null) {
    categoriesPromise = getCategories().catch((error: unknown) => {
      categoriesPromise = null;
      throw error;
    });
  }
  return categoriesPromise;
}

// ---------------------------------------------------------------------------
// Generic labeled select
// ---------------------------------------------------------------------------

export interface SelectOption {
  value: string;
  label: string;
}

export interface SelectFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  options: SelectOption[];
  disabled?: boolean;
  id?: string;
  placeholder?: string;
  /** Optional control rendered beside the label (e.g. reset-to-template). */
  labelAction?: ReactNode;
}

export function SelectField({ label, value, onChange, options, disabled = false, id, placeholder, labelAction }: SelectFieldProps) {
  const autoId = useId();
  const fieldId = id ?? autoId;
  return (
    <div className="field">
      <div className="field-label-row">
        <label className="field-label" htmlFor={fieldId}>
          {label}
        </label>
        {labelAction}
      </div>
      <select
        id={fieldId}
        className="field-input field-select"
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.currentTarget.value)}
      >
        {placeholder ? <option value="">{placeholder}</option> : null}
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Account selector (dummy `All` + real accounts; account-scoped lists use
// `AccountFilter`, `null` = `All`)
// ---------------------------------------------------------------------------

export interface AccountSelectProps {
  label?: string;
  accounts: AccountView[];
  value: Uuid | null;
  onChange: (value: Uuid | null) => void;
  includeAll?: boolean;
  allLabel?: string;
  disabled?: boolean;
  id?: string;
  labelAction?: ReactNode;
}

export function AccountSelect({
  label = "Account",
  accounts,
  value,
  onChange,
  includeAll = true,
  allLabel = "All",
  disabled = false,
  id,
  labelAction,
}: AccountSelectProps) {
  const options: SelectOption[] = [
    ...(includeAll ? [{ value: "", label: allLabel }] : []),
    ...accounts
      .slice()
      .sort((left, right) => left.name.localeCompare(right.name))
      .map((account) => ({ value: account.guid, label: account.name })),
  ];
  // Display-only fallback when the value was filtered out (stale guid):
  // showing a blank select would read as "nothing selected".
  const current = value ?? "";
  const safeValue = options.some((option) => option.value === current) ? current : (options[0]?.value ?? "");
  return (
    <SelectField
      label={label}
      value={safeValue}
      onChange={(next) => onChange(next === "" ? null : next)}
      options={options}
      disabled={disabled}
      id={id}
      labelAction={labelAction}
    />
  );
}

// ---------------------------------------------------------------------------
// Template selector (dummy `All`, dummy `None`, real; account-scoped; sorted)
// ---------------------------------------------------------------------------

export interface TemplateSelectProps {
  label?: string;
  templates: TemplateView[];
  accounts?: AccountView[];
  accountFilter: AccountFilter;
  value: BulkTemplateSelector;
  onChange: (value: BulkTemplateSelector) => void;
  includeAll?: boolean;
  includeNone?: boolean;
  allLabel?: string;
  noneLabel?: string;
  disabled?: boolean;
  id?: string;
  labelAction?: ReactNode;
}

export function TemplateSelect({
  label = "Template",
  templates,
  accounts = [],
  accountFilter,
  value,
  onChange,
  includeAll = true,
  includeNone = true,
  allLabel = "All",
  noneLabel = "None",
  disabled = false,
  id,
  labelAction,
}: TemplateSelectProps) {
  const accountName = (accountId: Uuid): string => accounts.find((account) => account.guid === accountId)?.name ?? "";
  const realOptions = availableTemplates(templates, accountFilter).map((template) => {
    const suffix = accountName(template.youtube_account_id);
    return {
      value: encodeTemplateSelector({ Guid: template.guid }),
      label: suffix ? `${template.name} [${suffix}]` : template.name,
    };
  });
  const options: SelectOption[] = [
    ...(includeAll ? [{ value: encodeTemplateSelector("All"), label: allLabel }] : []),
    ...(includeNone ? [{ value: encodeTemplateSelector("None"), label: noneLabel }] : []),
    ...realOptions,
  ];
  // Display-only fallback when the selected template was filtered out
  // (e.g. account switch): fall back to the first offered option.
  const current = encodeTemplateSelector(value);
  const safeValue = options.some((option) => option.value === current) ? current : (options[0]?.value ?? "");
  return (
    <SelectField
      label={label}
      value={safeValue}
      onChange={(next) => onChange(decodeTemplateSelector(next))}
      options={options}
      disabled={disabled}
      id={id}
      labelAction={labelAction}
    />
  );
}

// ---------------------------------------------------------------------------
// Playlist selector (dummy None; account-scoped; sorted; title + account)
// ---------------------------------------------------------------------------

export interface PlaylistSelectProps {
  label?: string;
  playlists: PlaylistView[];
  accounts?: AccountView[];
  accountFilter: AccountFilter;
  value: string | null;
  onChange: (value: string | null) => void;
  includeNone?: boolean;
  noneLabel?: string;
  disabled?: boolean;
  id?: string;
  labelAction?: ReactNode;
}

export function PlaylistSelect({
  label = "Playlist",
  playlists,
  accounts = [],
  accountFilter,
  value,
  onChange,
  includeNone = true,
  noneLabel = "None",
  disabled = false,
  id,
  labelAction,
}: PlaylistSelectProps) {
  const accountName = (accountId: Uuid): string => accounts.find((account) => account.guid === accountId)?.name ?? "";
  const realOptions = filterPlaylistsByAccount(playlists, accountFilter)
    .slice()
    .sort((left, right) => left.title.localeCompare(right.title))
    .map((playlist) => {
      const suffix = accountName(playlist.account_id);
      return { value: playlist.id, label: suffix ? `${playlist.title} [${suffix}]` : playlist.title };
    });
  // `value` must always match an option; fall back to None when the
  // currently selected playlist was filtered out.
  const options: SelectOption[] = [...(includeNone ? [{ value: "", label: noneLabel }] : []), ...realOptions];
  const current = value ?? "";
  const safeValue = options.some((option) => option.value === current) ? current : "";
  return (
    <SelectField
      label={label}
      value={safeValue}
      onChange={(next) => onChange(next === "" ? null : next)}
      options={options}
      disabled={disabled}
      id={id}
      labelAction={labelAction}
    />
  );
}

// ---------------------------------------------------------------------------
// Language selector (cultures; `Name - EnglishName`; dummy `None`/`All`)
// ---------------------------------------------------------------------------

export interface LanguageSelectProps {
  label?: string;
  value: string | null;
  onChange: (value: string | null) => void;
  includeNone?: boolean;
  noneLabel?: string;
  filter?: string | null;
  disabled?: boolean;
  id?: string;
  labelAction?: ReactNode;
  /** C# card combos display `EnglishName` only; settings shows both. */
  showEnglishOnly?: boolean;
}

export function LanguageSelect({
  label = "Language",
  value,
  onChange,
  includeNone = true,
  noneLabel = "None",
  filter = null,
  disabled = false,
  id,
  labelAction,
  showEnglishOnly = false,
}: LanguageSelectProps) {
  const [cultures, setCultures] = useState<CultureView[]>([]);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let disposed = false;
    setFailed(false);
    loadCultures(filter)
      .then((result) => {
        if (!disposed) setCultures(result);
      })
      .catch(() => {
        if (!disposed) setFailed(true);
      });
    return () => {
      disposed = true;
    };
  }, [filter, attempt]);

  const options: SelectOption[] = [
    ...(includeNone ? [{ value: "", label: noneLabel }] : []),
    ...cultures.map((culture) => ({
      value: culture.name,
      label: showEnglishOnly ? culture.english_name : `${culture.name} - ${culture.english_name}`,
    })),
  ];
  const current = value ?? "";
  const safeValue = options.some((option) => option.value === current) ? current : "";
  return (
    <>
      <SelectField
        label={label}
        value={safeValue}
        onChange={(next) => onChange(next === "" ? null : next)}
        options={options}
        disabled={disabled || failed}
        id={id}
        labelAction={labelAction}
      />
      {failed ? (
        <p className="field-hint field-hint-error">
          Could not load languages.{" "}
          <button type="button" className="btn btn-secondary" onClick={() => setAttempt((n) => n + 1)}>
            Retry
          </button>
        </p>
      ) : null}
    </>
  );
}

// ---------------------------------------------------------------------------
// Category selector
// ---------------------------------------------------------------------------

export interface CategorySelectProps {
  label?: string;
  value: number | null;
  onChange: (value: number | null) => void;
  includeNone?: boolean;
  noneLabel?: string;
  disabled?: boolean;
  id?: string;
  labelAction?: ReactNode;
}

export function CategorySelect({
  label = "Category",
  value,
  onChange,
  includeNone = true,
  noneLabel = "None",
  disabled = false,
  id,
  labelAction,
}: CategorySelectProps) {
  const [categories, setCategories] = useState<CategoryView[]>([]);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let disposed = false;
    setFailed(false);
    loadCategories()
      .then((result) => {
        if (!disposed) setCategories(result);
      })
      .catch(() => {
        if (!disposed) setFailed(true);
      });
    return () => {
      disposed = true;
    };
  }, [attempt]);

  const options: SelectOption[] = [
    ...(includeNone ? [{ value: "", label: noneLabel }] : []),
    ...categories.map((category) => ({ value: String(category.id), label: category.name })),
  ];
  const current = value === null ? "" : String(value);
  const safeValue = options.some((option) => option.value === current) ? current : "";
  return (
    <>
      <SelectField
        label={label}
        value={safeValue}
        onChange={(next) => onChange(next === "" ? null : Number(next))}
        options={options}
        disabled={disabled || failed}
        id={id}
        labelAction={labelAction}
      />
      {failed ? (
        <p className="field-hint field-hint-error">
          Could not load categories.{" "}
          <button type="button" className="btn btn-secondary" onClick={() => setAttempt((n) => n + 1)}>
            Retry
          </button>
        </p>
      ) : null}
    </>
  );
}

// ---------------------------------------------------------------------------
// Visibility selector
// ---------------------------------------------------------------------------

export interface VisibilitySelectProps {
  label?: string;
  value: Visibility;
  onChange: (value: Visibility) => void;
  disabled?: boolean;
  id?: string;
  labelAction?: ReactNode;
}

export function VisibilitySelect({ label = "Visibility", value, onChange, disabled = false, id, labelAction }: VisibilitySelectProps) {
  const options: SelectOption[] = VISIBILITIES.map((visibility) => ({
    value: visibility,
    label: visibilityLabel(visibility),
  }));
  return (
    <SelectField
      label={label}
      value={value}
      onChange={(next) => onChange(next as Visibility)}
      options={options}
      disabled={disabled}
      id={id}
      labelAction={labelAction}
    />
  );
}
