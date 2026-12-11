# Tauri Phase 5a Report — Remaining Dialogs Completed

Date: 2026-12-11
Branch: `feat/tauri-phase0-spike` (continued; PR #4 updated by push at phase end)
Base before Task 1: `6622c72` (Phase 5a design+plan docs commit)
Last Phase 5a code commit before this report: `c716062`
Scope of this report: documentation only. No Rust, frontend, or C# code was changed for this report.

This report accounts for the six Phase 5a dialog surfaces (CopyTemplate rename,
Schedule Overview, Finished-uploads, and the NewTemplate / playlist-import /
NewYouTubeAccount parity polish), records a fresh verification re-run, rolls up
the Tasks 1–5 manual checks, and consolidates residuals. Phase 1–4 coverage
accounting is **not** re-derived here: the 130-case reconciliation in
`PHASE4_REPORT.md` (92 ported / 12 superseded / 24 deferred / 2 pin-pending)
is unchanged by Phase 5a, which added no C# test cases to that accounting.
Phase 4 residuals are inherited by pointer (§Residuals D), with the deltas
Phase 5a (and the pre-5a fix wave `d90afa8`) closed stated explicitly.

## Executive summary

- Phase 5a Tasks 1–5 are code-complete and review-clean per the SDD ledger
  (`progress.md`), including one fix round in Task 5 (`c716062`, minimal
  NewAccount follow per controller ruling (b)). Task 6 is this report.
- Fresh full Rust suite for this report (GNU+MinGW procedure in
  `tauri-app/TOOLCHAIN.md`): **571 passed, 0 failed** (544 lib + 0 bin + 18
  domain_scenarios + 9 task5_events + 0 doc-tests), exit code 0.
  `npm run build` green (2243 modules transformed; only the pre-existing
  `INEFFECTIVE_DYNAMIC_IMPORT` warning for plugin-dialog). See “Fresh
  verification run”. The 571 total matches the Task 2 completion state;
  Tasks 3–5 changed no Rust.
- Dialog outcomes: CopyTemplate rename dialog, Schedule Overview
  (server-computed month projection + calendar dialog + ribbon enablement),
  and the Finished-uploads dialog are new in Phase 5a; NewTemplate,
  playlist import, and NewYouTubeAccount received the C# parity polish
  scoped in the design (§3). Every surface is **complete** or
  **complete-with-documented-deviation** per the table in “Per-dialog
  completion”; none is partial as implementation — but playlist import’s
  exclusion/search and NewTemplate’s inactive-root side are
  implementation-complete with a runtime pass still owed (code-inspected
  only; see the per-dialog table and §Residuals C), not live-exercised.
  Documented deviations:
  deterministic FNV-1a overflow colors (design §4.3, intentional); weekday
  header row present in Tauri but absent in C# (brief-required, adjudicated
  harmless); untrimmed name storage in copy (adjudicated parity-correct);
  import zero-check silent close by no-call; NewAccount minimal follow
  (scroll + highlight, no C#-style selection state) per controller ruling;
  collision-hint basename approximation limits.
- Runtime evidence: Tasks 1, 3, 4, 5 (incl. fix round) each ran a bounded
  GNU `tauri dev` launch driven over CDP against isolated
  `VIDUP_FOLDER_SUFFIX` data dirs. Loading paint (Tasks 3/4), the
  reduced-motion branch (Task 5 fix), and import exclusion/search without a
  signed-in account (Task 5) remain **code-inspected only**. The Phase 4
  template-change live path (card selector) is still unexercised live.
- Residuals: the PublishAtSchedule editor remains Phase 5b (frontend-only;
  backend ready); create-playlist-on-YouTube is an unimplemented **new
  feature** with no C# precedent (owner decision pending — not parity debt);
  17 Phase 5a ledger deferred minors are consolidated in §Residuals C for
  final-review triage; Phase 4 CARRY items are inherited by pointer in
  §Residuals D (with `d90afa8` and Phase 5a deltas). Gates unchanged: **MSVC
  release build still never linked**, **screen-reader walk still not
  reviewed**, **.NET JSON harness still never executed**.

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`. One
environment note, recorded plainly: at run start the canonical winlibs path
(`C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin`) had
**neither `ld.exe` nor `gcc.exe`** (verified by existence check for this
report), so — as in Phase 4 Tasks 6–9 and Phase 5a Tasks 3–5 — the
re-expanded restore tree (`…\winlibs-restore\mingw64\bin`, `ld.exe` present)
was prepended instead. Both variables are shell-only; nothing was committed.

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs-restore\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 544 tests
test result: ok. 544 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 544 + 0 + 18 + 9 + 0 = **571 passed**, by suite: lib 544, bin 0,
`tests/domain_scenarios.rs` 18, `tests/task5_events.rs` 9, doc-tests 0.
Reconciliation: 528 lib at the Phase 4 report → 544 lib now = +7 from the
post-report fix wave `d90afa8` (five test names grep-verified in
§Residuals D; the +7 is arithmetic) + 2 new in Task 1 + 7 new in Task 2;
Tasks 3–5 added no Rust. The total matches the Task 2 completion result
(571) recorded in `task-2-report.md` and the ledger.

Frontend (from `tauri-app/`): `npm run build` (`tsc && vite build`) →
**exit 0**, 2243 modules transformed, `dist/assets/index-*.js` ≈ 363.17 kB.
Only warning: the pre-existing `INEFFECTIVE_DYNAMIC_IMPORT` notice for
`@tauri-apps/plugin-dialog` (dynamic import in `App.tsx`, static in
`PathField.tsx`). There is still no frontend test framework (documented
tradeoff inherited from Phase 4): frontend verification is `tsc`/build,
node-executed `logic.ts` assertions (Tasks 3, 5), Rust command tests where
the backend changed (Tasks 1–2), and the recorded manual/CDP checks rolled
up below.

## Phase 5a task inventory (all numbers trace to task reports / ledger)

Commit SHAs below were verified against `git log` for this report
(`6622c72..c716062`); they match the controller’s list.

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `1c2eccf` | CopyTemplate rename: Rust `copy_template` name parameter + `CopyTemplateDialog.tsx`; kebab copy now opens the dialog | 537 lib + 18 + 9 = 564; npm build green (2241 modules) |
| 2 | `0177850` | `get_schedule_overview` command + DTOs + deterministic palette/overflow (7 `schedule_overview_*` tests) | 544 lib + 18 + 9 = 571; no frontend change |
| 3 | `7cf1698` | `ScheduleOverviewDialog.tsx` + DTO mirrors + ribbon enablement + swatch contrast helper | no Rust change (571); npm build green (2242 modules) |
| 4 | `7c2bfd7` | `FinishedUploadsDialog.tsx` over the existing `get_template_finished_uploads` command | no Rust change (571); npm build green (2243 modules) |
| 5 | `6e2c5e2`, fix `c716062` | Parity polish (NewTemplate collision hint / both-fields / 618×50; import all-account exclusion, no-trim search, zero-check silent close); fix round adds the minimal NewAccount follow (ruling (b)) | no Rust change (571); npm build green (2243 modules) |
| 6 | this report | `PHASE5A_REPORT.md` (dialog coverage, manual rollup, residuals) | fresh run above: 571 passed |

## Scope delivered

### Command registry delta (41 commands)

Phase 4 shipped 40 commands (`PHASE4_REPORT.md` §Scope). Phase 5a changes:

- `copy_template` signature: gains `name: Option<String>`
  (`copy_template_impl`, `commands.rs:2224`; wrapper `commands.rs:2305`).
  `None`/omitted keeps the Phase 4 naming `Copy of {name}`; `Some(name)`
  with trimmed-blank content is rejected before any side effect. The
  command name/registration is unchanged.
- New command `get_schedule_overview(account_filter)` (1), registered in
  `generate_handler!` (`lib.rs:219`) — read-only, no persistence.

Total: **41** (40 + 1; verified by reading the handler list, `lib.rs:195-235`).
No other Phase 1–4 Rust API changed; `create_template` was verified (not
modified) to store both mode fields as given (`commands.rs:2048-2049`).

### Frontend dialogs

New components: `CopyTemplateDialog.tsx` (Task 1), `ScheduleOverviewDialog.tsx`
(Task 3), `FinishedUploadsDialog.tsx` (Task 4). Modified surfaces:
`TemplateScreen.tsx` (kebab copy/finished wiring, NewTemplate polish),
`PlaylistScreen.tsx` (import polish), `SettingsScreen.tsx` + `App.tsx`
(NewAccount follow, fix round), `Ribbon.tsx` (Schedule Overview enabled),
`api.ts`/`types.ts`/`logic.ts`/`styles.css` (wrappers, DTO mirrors, pure
helpers, dialog styles). The detailed PublishAtSchedule editor remains the
Phase-5 placeholder dialog on the Template screen
(`TemplateScreen.tsx:1179`) — Phase 5b (§Residuals A).

## Per-dialog completion

Method, as in `PHASE4_REPORT.md`: a surface counts complete only where the
named Rust tests and/or the recorded manual check exercise the operation and
outcome cited. “Code-inspected only” rows are stated as such, never upgraded.

| Dialog | C# source | Tauri implementation (files) | Evidence | Parity status |
|---|---|---|---|---|
| **CopyTemplate** (rename) | `CopyTemplateViewModel.cs:49-57` (initial `Copy of {name}`, `IsNullOrWhiteSpace` → `FormValid=false`); invoker `TemplateRibbonViewModel.cs:110-135` | Rust: `copy_template_impl` name resolution + wrapper (`commands.rs:2224,2305`). Frontend: `components/CopyTemplateDialog.tsx`, `api.ts` `copyTemplate(guid, name?)`, `TemplateScreen.tsx` kebab wiring | Rust: `copy_template_name_parameter_defaults_applies_and_rejects_blank` (None → `Copy of Original`; `Some("Renamed")`; whitespace → exact error, count unchanged; duplicate name allowed) and `copy_template_clones_schedule_automation_and_copies_banner` (clones, `is_default=false`, banner collision copy). Pre-existing `template_crud_copy_account_delete_and_finished_uploads` caller mechanically updated to `None`. Manual: Task 1 CDP (initial name, focus+select-all, blank gate, rename persisted to `templatelist.json`) | **Complete-with-documented-deviation** — untrimmed storage (below) |
| **Schedule Overview** | `DisplayScheduleControlViewModel.cs` (ctor `:64-230`, 22-color palette `:20-43`, month-start −1 min iteration `:86-126`); invoker `TemplateRibbonViewModel.cs:260-269` | Rust: DTOs (`dto.rs`), `get_schedule_overview_impl` + wrapper + palette/overflow helpers (`commands.rs:2462-2652`), registration (`lib.rs:219`). Frontend: `components/ScheduleOverviewDialog.tsx`, DTO mirrors (`types.ts`), `api.ts`, `Ribbon.tsx` enablement, `App.tsx` dialog ownership | Rust (7, all grep-verified): `schedule_overview_specific_date_in_month_yields_one_entry_out_of_month_none`, `schedule_overview_daily_spans_month_without_gaps_or_duplicates`, `schedule_overview_excludes_unused_or_missing_schedule_and_is_read_only`, `schedule_overview_account_filter_scopes_templates`, `schedule_overview_week_shape_monday_first_with_dummy_cells`, `schedule_overview_legend_only_templates_with_events_and_colors_match_chips`, `schedule_overview_overflow_color_is_deterministic_beyond_palette` (pins `#302769` for `Uuid::from_u128(23)`, whole-view determinism). Manual: Task 3 CDP (DTO↔DOM equality under All / account-B / no-template filters; focus open/return) | **Complete-with-documented-deviation** — deterministic overflow colors; weekday header row (below) |
| **Finished-uploads** | `TemplateViewModel.cs:806-822` `showFinishedUploadsCore`: header `Video Id \| Title \| Exists on YouTube`, rows `$"{VideoId} \| {Title} \| {!NotExistsOnYoutube}"`, `ConfirmControl(..., 800)` | Frontend only: `components/FinishedUploadsDialog.tsx`, `TemplateScreen.tsx` kebab wiring. Backend pre-existing (Phase 3/4): `get_template_finished_uploads_impl` (`commands.rs:2402`), `TemplateFinishedUploadView` (`dto.rs:284`, `exists_on_youtube = !not_exists_on_youtube`) | Rust (pre-existing, grep-verified): `template_crud_copy_account_delete_and_finished_uploads` asserts finished-only filtering and `!exists_on_youtube` inversion (`commands.rs:6154-6158`). Manual: Task 4 CDP two launches (True/False casing, null and non-null `video_id`, long-line wrap without horizontal overflow, empty state, deleted-template error state, focus return) | **Complete-with-documented-deviation** — header omitted when empty; null `video_id` renders `-`; effective width 480px vs C# 800px (below) |
| **NewTemplate** (polish) | `NewTemplateControl.xaml` / `NewTemplateViewModel.cs`; invoker `TemplateRibbonViewModel.cs:230-239` (passes both `RootFolderPath` and `PartOfFileName`); collision converter `StringIsNullOrNotFileExistsCollapsedConverter.cs:56-75`; size hint `NewTemplateControl.xaml:38` (618×50) | Frontend only (Task 5): `TemplateScreen.tsx` `NewTemplateDialog` (templates prop, collision hint, unconditional both-fields submit, 618×50 hint), `logic.ts` `fileNameOfPath`/`imageFileNameCollides` (`logic.ts:312,325`), `App.tsx` passes templates. Rust `create_template` verified unchanged (`commands.rs:2048-2049`) | Manual: Task 5 CDP via the real native picker (colliding `banner.png` shows the hint; `unique.png` does not) + node-executed helper assertions (backslash/slash/case basename, null cases). Inactive-part preservation exercised live end-to-end (UI create → IPC readback `part_of_file_name: "inactive-part-text"`); inactive-root side code-inspected only (symmetric handling) | **Complete-with-documented-deviation** — collision-hint basename approximation (below) |
| **Playlist import** (“NewPlaylist”) | `NewPlaylistViewModel.cs` (`:135` exclusion, `:158,169` raw search); `PlaylistRibbonViewModel.cs:255,258-270` (all registered ids; 0 checked = close no-op); `NewPlaylistControl.xaml:49` (no ACCEPT enablement condition) | Frontend only (Task 5) on the Phase 4 dialog: `PlaylistScreen.tsx` (all-account exclusion set, untrimmed search, zero-check close without calling `addPlaylists`). Backend pre-existing: `fetch_youtube_playlists` / `add_playlists` | Manual: Task 5 CDP exercised the zero-check silent close (dialog closed, no error, no “Imported 0 playlists.” toast) against an **empty** fetched list (seeded accounts not Google-signed-in). Exclusion scope and leading-space search are **code-inspected only** — no new Rust test (frontend-only change; logic mirrors the cited C# lines) | **Complete-with-documented-deviation** — zero-check silent close via no-call (below); runtime exclusion/search pass still owed (§Residuals C) |
| **NewYouTubeAccount** (follow) | `SettingsRibbonViewModel.cs:110-114` sets `SelectedYoutubeAccount` (settings combobox, `MainWindow.xaml:385`; distinct from the status-bar filter, `MainWindow.xaml:430`); `NewYouTubeAccountControl` | Phase 4 dialog + `create_account` (unchanged); Task 5 fix round: `App.tsx` `focusedAccountGuid` state (`App.tsx:208,989`), `SettingsScreen.tsx` scroll-once effect + “Just added” badge (`SettingsScreen.tsx:83-99,309`), styles. `accountFilter` untouched | Manual: Task 5 CDP (create via dialog; filter stayed `""`/All); fix-round CDP (7 seeded accounts + scroll-to-top before create: exactly one focused section with badge, container scrollTop 0 → ~1362, focus returned to the ribbon trigger, second create moves highlight, filter unchanged). Reduced-motion branch and tab-remount re-scroll code-inspected only | **Complete-with-documented-deviation** — minimal follow per controller ruling (below); no C#-style selection state exists in Tauri’s all-accounts Settings design |

### Documented deviations (explicit)

- **Deterministic overflow colors (Schedule Overview).** C# assigns random
  RGB beyond the 22-color palette (`DisplayScheduleControlViewModel.cs:83,110-113,137-139`).
  Tauri derives overflow colors by FNV-1a 32-bit over the template GUID
  (`schedule_overview_overflow_color`, `commands.rs:2476`), pinned to
  `#302769` for `Uuid::from_u128(23)`. Intentional per design §4.3: the same
  template keeps the same color across opens. Accepted limit: 24-bit FNV
  slices can theoretically collide for distinct GUIDs (stability, not
  uniqueness, is the requirement).
- **Weekday header row (Schedule Overview).** The Tauri dialog renders a
  Mon…Sun header row (full names sr-only); the C# `DisplayScheduleControl`
  XAML has no header row. Implemented per the Task 3 brief as a deliberate
  addition; ledger-adjudicated harmless brief-compliance positive. Content
  and order of days/chips are unaffected.
- **Finished-uploads rendering.** The header line
  (`Video Id | Title | Exists on YouTube`) is omitted when the list is
  empty (C# always emits it); a null `video_id` renders as `-`; and the
  dialog’s effective width is 480px (the base `.dialog` max-width caps
  the intended wider dialog) vs C#’s 800px, so long lines wrap instead of
  widening the dialog.
- **Untrimmed name storage (CopyTemplate).** The dispatch phrase “trimmed
  name” was deliberately not followed: C# passes the textbox value unchanged
  and Rust `create_template`/`update_template` validate trimmed-emptiness
  but store the value as entered. The dialog gates ACCEPT on
  trim-nonempty, so a whitespace-only name can never be submitted. Ledger
  adjudication: parity-correct. Residual pin gap in §Residuals C (T1-1).
- **Import zero-check silent close via no-call (playlist import).** With 0
  checked, ACCEPT closes the dialog **without** calling `addPlaylists`
  (verified server-safe for empty ids, but calling it would toast
  “Imported 0 playlists.”). C# parity: ACCEPT has no enablement condition
  and the ribbon loops 0 items = close, no-op. The ≥1-checked server-error
  path is unchanged.
- **NewAccount minimal follow (controller ruling (b)).** Task 5 round 0
  closed item 3 confirm-only; review round 1 found the brief’s confirm-only
  condition unmet (no settings selection exists to follow — Important,
  fixed). Ruling: implement minimal follow, not vacuous confirm. Tauri’s
  all-accounts Settings design has no C# `SelectedYoutubeAccount` state, so
  the follow is `focusedAccountGuid` in App + scroll-once + non-color-only
  “Just added” badge in Settings; `accountFilter` untouched; no element is
  focused (preserves native dialog focus return). Cost if wrong, per the
  ruling: cosmetic, removable without data impact.
- **Collision-hint basename approximation (NewTemplate).** C# checks the
  filesystem (`TemplateImages` folder). Tauri approximates per design §4.5:
  case-insensitive basename equality against existing templates’
  `image_file_path` values (no filesystem probing). Known deltas:
  (i) a chosen file already inside `TemplateImages` will show the hint here
  if its basename matches a template’s — C# collapses that case;
  (ii) orphan files in the folder with no referencing template will not
  trigger. Both follow the brief-prescribed rule; hint text is visible
  (keyboard/SR-reachable) rather than C#’s hover-only tooltip.

## Manual-check records rollup (Tasks 1–5)

All live checks ran GNU-toolchain dev builds (`tauri dev` with
`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`, winlibs-restore on PATH —
the documented winlibs tree lacks `ld.exe` in every Phase 5a session —
shell-only `RUSTFLAGS`) against isolated `VIDUP_FOLDER_SUFFIX` data dirs;
the real `Documents\VidUp` was verified untouched (mtime checks) in Tasks
1, 3, 4, 5. Screenshots/driver scripts were deleted after each task; quoted
probe values are the surviving evidence (ledger-adjudicated, same pattern
as Phase 4).

| Task | Environment | Exercised live (evidence) | Not exercised live (honest gaps) |
|---|---|---|---|
| 1 (CopyTemplate) | Bounded `tauri dev` + CDP, isolated suffix dir, template seeded via IPC | Kebab → Copy opens dialog: initial `Copy of Manual Check Template`, name field focused with select-all, blank disables ACCEPT + inline alert, rename accepted, dialog closes, new name in list + in `templatelist.json` on disk, new template selected | Screen-reader announcements (structure only: label, `aria-invalid`, `role="alert"`). The `None`-name IPC path is Rust-tested at the impl; the live check exercised the `Some` path |
| 2 (Schedule backend) | — (backend only, no launch) | — | No frontend existed yet; all evidence is the 7 Rust tests. By design, not a gap |
| 3 (Schedule dialog) | Bounded `tauri dev` + CDP, seeded via IPC (`create_account`/`create_template`/`update_template`), isolated suffix | Ribbon button enabled; All-accounts render matches `get_schedule_overview({accountFilter: null})` DOM-for-DOM (Dec 2026 heading, weekday headers, 5 rows, filler `-` cells, `#E6194B` day-1 chip, DTO-order legend); account-B filter (Mon-only chips, palette restart) matches DTO; empty-account month (31 `-` chips, empty-legend caption, no error); focus enters on Close and returns to the ribbon button | **Loading paint, fetch-failure error path, dark scheme, 320px/200% zoom, real SR announcements: code-inspected only.** Escape exercised by dispatching the native `cancel` event, not a real keypress |
| 4 (Finished uploads) | Bounded `tauri dev` + CDP, two launches, isolated suffix; second launch after a direct `uploads.json` store edit for `video_id`/`not_exists` variants | Rows `- \| video-a \| True` and the long-title wrap (`clientWidth == scrollWidth == 446`, no horizontal overflow); launch 2: non-null long `video_id`, `False` casing, null `video_id` → `-`; empty state (`No finished uploads.`); error state (template deleted via IPC → message inside dialog, Close available); focus on Close on open, return to kebab trigger on Escape (`cancel` event dispatched) | **Visible loading paint: code-inspected only** (local fetch resolves immediately; `__TAURI_INTERNALS__.invoke` is non-writable so it cannot be delayed). Dark scheme, 320px/zoom, real SR: code-inspected only |
| 5 (parity polish) | Bounded `tauri dev` + CDP + native-picker `SendKeys`, isolated suffix; accounts/templates seeded via IPC, one template image pre-stored | 618×50 hint text (no 620×50 in dialog); collision hint via the real picker (colliding → shown, unique → absent); inactive-part preservation end-to-end (mode round-trip retains value; UI create → IPC readback `part_of_file_name: "inactive-part-text"`); zero-check import ACCEPT closes silently (empty fetched list — auth error, no signed-in account) | **Cross-account exclusion and leading-space (no-trim) search: code-inspected only** (fetched list empty without a signed-in account; runtime pass still owed, §Residuals C). Inactive-root side code-inspected only. SR not reviewed |
| 5 fix (NewAccount follow) | Bounded `tauri dev` + CDP, 7 IPC-seeded accounts + scrolled-to-top Settings container, isolated suffix | Created “Follow Check” via the real dialog: dialog closes, focus returns to the “New YT Account” ribbon trigger (no theft), exactly one focused section with “Just added” badge, rect inside viewport, container scrollTop 0 → ~1362 (scroll follow proven); `accountFilter` stayed `""` (All); second create moves highlight+badge to the newest section | **Reduced-motion branch (`behavior: "auto"`): code-inspected only** (launch ran without that emulation; smooth path executed). Tab-remount re-scroll follows from the per-mount guard by inspection; creation from a non-Settings tab was not separately driven |

Template-change live path, for the record: the Phase 4 residual
(`apply_template_to_upload` from the upload-card selector **never driven
live**) is **still unexercised live** at Phase 5a end. Task 4’s seeding
called `apply_template_to_upload` via IPC to prepare data — that is
command-level setup, not the card-selector UI path, and no Task 1–5 record
drives that selector. It remains Rust-tested at command level.

## Controller rulings and ⚠️ adjudications applied (Phase 5a)

Rulings (ledger): continue on `feat/tauri-phase0-spike` / PR #4, push only at
Phase 5a completion; Task 5 item 3 — minimal follow (option (b)), NOT
vacuous confirm: App holds a focused/newest-account guid on create,
SettingsScreen scrolls to and highlights that section, `accountFilter`
untouched (rationale: the follow’s user-visible intent is achievable
minimally; `SelectedYoutubeAccount` has no Tauri counterpart; cost if wrong
is cosmetic).

⚠️ adjudications (ledger, summarized): Task 1 — cargo/npm/CDP claims
accepted as inspection-consistent; runtime focus-return rests on the native
dialog restore mechanism verified in code; untrimmed storage adjudicated
parity-correct. Task 2 — test counts (7 new, 571 total) accepted from
implementer evidence, verified by reviewer inspection (palette recompute,
boundary logic); ledger pre-flight already ruled deterministic overflow a
documented deviation, not a defect. Task 3 — CDP claims accepted as
inspection-consistent; loading/error/dark/narrow/SR paths code-inspected
only, carried as residuals; weekday header adjudicated harmless
brief-compliance positive. Task 4 — build/CDP claims accepted as
inspection-consistent; loading paint code-inspected only (disclosed).
Task 5 — round 1: confirm-only invalid (Important, the brief’s confirm
condition was unmet) → fix loop under ruling (b), 1 addressed / 0 open;
items 1–2 verified compliant end-to-end (Rust inactive-field storage claim
independently verified by the reviewer).

## Residuals rollup

### A. Phase 5b — PublishAtSchedule editor (not started)

Scope and sizing (design §2, plan follow-up list): the C# editor view model
`PublishAtScheduleViewModel` is **2,716 lines**
(`VidUp.UI/ViewModels/PublishAtScheduleViewModel.cs`) carrying **~90
enablement properties** — display conversion and the validation matrix are
the bulk, and in the parent design it is one half of the duplicated
schedule conversion (`Schedule.cs` 1,761 lines backend + 2,716 lines UI).
Phase 5b is an independent plan: frontend-only state machine reconciled
against Rust pure functions as the authority (golden-test style). **The
backend is ready** — `TemplatePatch.publish_at_schedule` and the schedule
DTO/engine are complete (Phases 1/3); what remains is the editor UI plus
its display↔domain conversion/validation. Current Tauri state is unchanged
from Phase 4: basic schedule fields edit and save, and “Edit schedule…”
opens the honest placeholder dialog (`TemplateScreen.tsx:1179`, wording
still says “Phase 5” — a cosmetic label carried into 5b). Phase 5a shipped
the Schedule Overview *projection*, which reuses the same engine
read-only; it does not reduce the editor’s conversion surface.

### B. Create-playlist-on-YouTube — unimplemented new feature (not parity debt)

Creating a playlist **on YouTube** has no C# precedent: the C# “NewPlaylist”
is an *import* dialog (fetch + select + register locally), which Phase 5a
polished. A create-on-YouTube capability would need, from scratch: service
POST, DTO, command, and error-code design, then owner decision (design
§3.2, plan follow-up list item 2). Recorded here so final review does not
book it as missing parity. Owner decision pending; no phase currently owns
it (earliest: alongside/after Phase 5b, if adopted at all).

### C. Final-review triage list — all Phase 5a ledger deferred minors (Tasks 1–5 + fix round)

Source: `progress.md` deferred-minor lines (incl. fix-round minors),
cross-checked line-by-line for this report. 17 items (9 ledger lines split
per-item: T1×2, T2×3, T3×4, T4×3, T5×4, T5-fix×1).
All are **open at HEAD `c716062`** unless marked otherwise; none was fixed
in this documentation task.

| # | Ledger item | Status at HEAD |
|---|---|---|
| 1 | T1: named-copy test uses `"Renamed"` without surrounding whitespace — store-raw (untrimmed) parity semantics unpinned; a future `.trim()` refactor would pass silently | Open |
| 2 | T1: blank-name test asserts only template count, not full graph unchanged | Open |
| 3 | T2: invalid-schedule walk truncation (keeps collected slots vs C# ctor throw → no dialog at all under BUG-20; reachable only with malformed persisted schedules; silent + untested) | Open — optional pin test or discard-partial fix |
| 4 | T2: non-advance guard runs after `slots.push` (one duplicate possible in a hypothetical non-advancing engine case; unreachable now + 1024 bound) | Open — move check before push |
| 5 | T2: no 00:00-slot boundary test (day-1 00:00 inclusion / next-month 00:00 exclusion unpinned; code mirrors C# −1 min verbatim) | Open |
| 6 | T3: legend list CSS specificity — `.dialog-body ul` forces column layout overriding the intended row-wrap (content/order unaffected) | Open (cosmetic) |
| 7 | T3: disclosed divergence — empty-legend caption (`No scheduled templates this month.`) has no C# counterpart (C# renders heading only) | Open (cosmetic; remove if strict parity preferred) |
| 8 | T3: disclosed divergence — empty-day `-` chips are painted (`bg-subtle`/muted) vs C# transparent struct-default color (content parity kept) | Open (cosmetic) |
| 9 | T3: `swatchTextTone` fallback contrast unguaranteed for unparsable colors (unreachable under the DTO contract; helper verified ≥4.58:1 by construction for valid `#RRGGBB`) | Open (unreachable today) |
| 10 | T4: dialog state not cleared on close + null-guid branch doesn’t invalidate the in-flight request (unreachable via UI today; a stale reply could then repopulate alongside the error) | Open — clear/invalidate hardening |
| 11 | T4: header caption omitted when empty (C# always emits the header line) | Open (parity call disclosed in the Task 4 report) |
| 12 | T4: dialog-wide effective width 480px, not the intended 560px (base `.dialog` max-width caps it) vs C# 800px | Open (long lines wrap instead of widening) |
| 13 | T5: collision-hint approximation deltas vs C# filesystem check (in-storage file false-positive; orphan-file false-negative — brief-prescribed basename rule, accepted-by-spec) | Open (accepted-by-spec; listed for final-review visibility) |
| 14 | T5: empty part-of-name normalizes to `null` vs C# `""` as entered (pre-existing; no functional delta) | Open |
| 15 | T5: hint apostrophe curly (`VidUp’s`) vs C# straight quote (cosmetic) | Open (cosmetic) |
| 16 | T5: import exclusion/search runtime pass still owed once a signed-in account exists in a manual-check suffix (2a/2b code-inspected only, §Manual rollup) | Open — owed runtime check |
| 17 | T5 fix: focused-account highlight/scroll re-fires once per Settings tab remount and “Just added” persists until the next creation (deleted guid matches nothing; no loop, no focus theft) | Open (cosmetic) |

For completeness, two Phase 5a items that are **not** deferred minors:
the weekday header row (adjudicated harmless brief-compliance positive —
recorded as a deviation above, not an open defect) and the T2 invalid-schedule
truncation’s sibling choices already pinned by tests (deterministic overflow,
equal-time name tie-break).

### D. Phase 4 CARRY inheritance (pointer + deltas)

Canonical Phase 4 residuals stay in `PHASE4_REPORT.md` §D (triage list
#1–#51), §E (Task 9 LOW list), §F (unverified-rendered), §H (Phase 6),
§I (Phase 7β/8 distribution gates), and §J (inherited Phase 1 / Phase 2+3
pointers). Phase 5a changed **none** of the backend CARRY gaps by design
(design §3.2: Account reset-to-template enum, `thumbnail_exists` DTO, etc.
stay CARRY). Deltas since the Phase 4 report text — stated here so the
pointer does not mislead:

- **Closed before Phase 5a by `d90afa8`** (“thumbnail cleanup completeness,
  exit flush, and final-review one-liners”, in the Phase 5a base `6622c72`;
  note `PHASE4_REPORT.md` §B/TH-17/TH-19 text at HEAD still describes the
  pre-fix state): fallback-thumbnail cleanup now runs on `delete_upload` /
  `bulk_delete_uploads` — grep-verified tests
  `delete_upload_deletes_stored_fallback_thumbnail_when_last_reference_removed`,
  `delete_upload_keeps_stored_fallback_thumbnail_when_template_still_references`,
  `bulk_delete_uploads_deletes_stored_fallback_thumbnail_when_last_reference_removed`,
  `bulk_delete_uploads_keeps_stored_fallback_thumbnail_when_another_upload_references`
  (`commands.rs:6899-7013`), plus the window-close save flush
  (`flush_pending_saves_writes_scheduled_uploads_edit_without_debounce_wait`,
  `commands.rs:7110`). The remaining pin-pending image cases (Phase 4 §B)
  are unaffected by Phase 5a and stay open there. (Whether the live
  real-window-close flush has been *runtime*-probed is still **unknown**
  from the records — the code path and unit test landed in `d90afa8`; no
  Phase 5a task re-probed a real close.)
- **Closed by Phase 5a** (Phase 4 §G dialog placeholders + §D rows):
  CopyTemplate rename dialog (§D #42 **closed**); Schedule Overview ribbon
  dialog (§G, wired + enabled); Finished-uploads dialog UI (§G, placeholder
  replaced); NewTemplate full parity polish (§G); playlist-import parity
  polish (§G “fuller C# `NewPlaylistControl` polish”); NewYouTubeAccount
  (Phase 4 §D #43 “new account not auto-selected” — **addressed** by the
  minimal follow, Task 5 fix round; the C#-style selection state itself
  remains absent by Tauri design, deviation recorded above).
- **Still open from Phase 4 §G**: PublishAtSchedule editor (§A above) and
  the About dialog’s bundled `license.rtf`/`privacy.rtf` links (omitted in
  Phase 4 — no bundled-resource opener; untouched by Phase 5a).
- Everything else in §D/§E/§F/§H/§I/§J is inherited **unchanged** by
  reference, including the 22 pin-pending image/`FirstStart` test gaps,
  the backend gaps (§C there), Phase 6 OS integration, and the Phase 7β/8
  gates. The Phase 4 report’s §A gates are restated as unchanged in §E
  below because Phase 5a re-verified none of them.

### E. Recorded gates — unchanged

- **MSVC release re-verify: still open.** All Phase 5a verification used
  GNU dev builds/tests (winlibs-restore tree; the canonical winlibs path
  lacks `ld.exe`/`gcc.exe`). No MSVC build has ever linked on this machine
  (`link.exe not found`); the MSVC release build (`tauri build`),
  size/memory re-measurement, and the Phase 4 runtime smokes under MSVC
  remain unverified. Owner: pre-distribution gate (Phase 7/8), as in
  `PHASE4_REPORT.md` §A.
- **Screen-reader walk: still not reviewed.** No SR was available in any
  Phase 5a task; dialog announcements/focus behavior are verified only
  structurally (roles, names, DOM/CDP probes, dispatched `cancel` events).
  Real-keyboard Escape injection likewise remains unprobed (Tasks 3/4 used
  the native `cancel` event). Owner: hardening.
- **.NET harness: still not run.** `VidUp.JsonHarness` remains
  code-complete, **never compiled or executed** (no .NET SDK in this
  environment; none installed). Bidirectional .NET↔Rust file compatibility
  is still unverified. Owner: CI gate setup / Phase 7β, as in
  `PHASE4_REPORT.md` §A.
- Inherited with §D by reference: real-Google E2E execution (owner beta,
  Phase 7β), `powercfg` elevation check (Phase 6), culture-list provenance
  caveat, and the GNU linker `.rsrc` warning note.

## Conclusion

Phase 5a completes the dialog layer inherited from Phase 4: a named
CopyTemplate dialog over a name-parameterized `copy_template`, a
server-computed Schedule Overview (new `get_schedule_overview`, 41st
command) rendered by a calendar dialog with the ribbon button enabled, a
Finished-uploads dialog over the existing command, and the C# parity polish
for NewTemplate (618×50, both-fields preserved, collision hint), playlist
import (all-account exclusion, untrimmed search, silent zero-check), and
NewYouTubeAccount (minimal scroll+highlight follow per controller ruling) —
pinned by 571 green Rust tests (544 lib, +9 new in this phase), a green
frontend build, and bounded live CDP launches for every dialog surface.
The stated risks are unchanged in kind: loading-paint/reduced-motion/import
runtime paths remain partly code-inspected, the template-change card path
is still never driven live, and the MSVC, screen-reader, and .NET-harness
gates are exactly as open as Phase 4 left them. What remains is Phase 5b
(the 2,716-line PublishAtSchedule editor, frontend-only over a ready
backend), the unadopted create-on-YouTube new feature (owner decision, not
parity debt), 17 Phase 5a triage minors (§C), and the inherited Phase 4
CARRY (§D) ahead of Phase 6 OS integration and the Phase 7β/8 gates.
