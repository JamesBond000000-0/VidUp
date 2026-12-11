# Tauri Phase 5b Report — PublishAtSchedule Editor Completed

Date: 2026-12-11
Branch: `feat/tauri-phase0-spike` (continued; PR #4 updated by push at phase end)
Base before Task 1: `1d706f7` (Phase 5b design+plan docs commit)
Last Phase 5b code commit before this report: `a80f63a`
Scope of this report: documentation only. No Rust, frontend, or C# code was changed for this report.

This report accounts for the PublishAtSchedule schedule editor (the last
dialog placeholder carried since Phase 4), records a fresh verification
re-run, rolls up the Tasks 1–4 manual checks, and consolidates residuals.
Phase 1–5a coverage accounting is **not** re-derived here: the 130-case
reconciliation in `PHASE4_REPORT.md` (92 ported / 12 superseded / 24 deferred /
2 pin-pending) and the Phase 5a dialog accounting in `PHASE5A_REPORT.md` are
unchanged by Phase 5b, which added one dialog surface and one validation
path inside an existing command. Phase 4/5a residuals are inherited by
pointer (§Residuals D), with the single delta Phase 5b closes stated
explicitly.

## Executive summary

- Phase 5b Tasks 1–4 are code-complete and review-clean per the SDD ledger
  (`progress.md`), including one fix round in Task 1 (`34236f9`, monthly
  missing-entry validation made mode-conditional per controller ruling).
  Task 5 is this report.
- Fresh full Rust suite for this report (GNU+MinGW procedure in
  `tauri-app/TOOLCHAIN.md`): **580 passed, 0 failed** (553 lib + 0 bin + 18
  domain_scenarios + 9 task5_events + 0 doc-tests), exit code 0. Schedule
  draft golden assertions: **166 checks passed**
  (`node --experimental-strip-types tauri-app/scripts/schedule-draft-assertions.mjs`).
  `npm run build` green (2245 modules transformed; only the pre-existing
  `INEFFECTIVE_DYNAMIC_IMPORT` warning for plugin-dialog). See “Fresh
  verification run”. The 580 total matches the Task 2 completion state;
  Tasks 3–4 changed no Rust. No delta against the expected floors (580 /
  166) — nothing to reconcile.
- Editor outcomes: the detailed PublishAtSchedule editor is **complete** or
  **complete-with-documented-deviation** for every frequency section per the
  table in “Per-frequency completion”; none is partial as implementation.
  The live checks in Task 4 exercised per-frequency edits, server rejection
  (direct and through the dialog), shadow rollback, Reset with
  `uploadedUntil`/`ignoreUploadsBefore` preservation, and focus return.
  Documented deviations (explicit, §Per-frequency completion): 
  validate-before-mutate + ACCEPT-disabled (vs C# accept-anyway);
  draft-derived enablement; Reset SpecificDate re-initialization (C# bug
  deliberately not reproduced); server structural validation with the
  mode-conditional monthly rule and the SpecificDate exemption; one new
  rule-5 message string (quoted below); off-quarter values preserved until
  touched; inline-failure shadow retention asymmetry (pre-existing, bounded).
- Residuals: 9 Phase 5b ledger deferred-minor **lines** (Tasks 1–4 incl. fix
  round grouping preserved as the ledger groups them) are consolidated in
  §Residuals A for final-review triage — one of them (Task 3’s Accept
  in-flight guard) is **closed by Task 4** and marked as such, the other 8
  are open at HEAD `a80f63a`. Create-playlist-on-YouTube remains an
  unimplemented **new feature** with no C# precedent (owner decision
  pending — not parity debt, unchanged). Phase 4 CARRY items are inherited
  by pointer in §Residuals D; Phase 5b closes exactly one of them (the
  schedule-editor placeholder) and nothing else — verified against the
  phase diff (9 files; Rust changes confined to `validate_structure` wiring
  plus tests). Gates unchanged: **MSVC release build still never linked**,
  **screen-reader walk still not reviewed**, **.NET JSON harness still
  never executed**, real-Google E2E (owner Phase 7β), `powercfg` (Phase 6).

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`. One
environment note, recorded plainly: as in Phase 5a Tasks 3–5 and the Phase
5b task sessions, the canonical winlibs path
(`C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin`) lacks
`ld.exe`, so the re-expanded restore tree
(`…\winlibs-restore\mingw64\bin`) was prepended instead. Both variables
are shell-only; nothing was committed.

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs-restore\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 553 tests
test result: ok. 553 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 553 + 0 + 18 + 9 + 0 = **580 passed**, by suite: lib 553, bin 0,
`tests/domain_scenarios.rs` 18, `tests/task5_events.rs` 9, doc-tests 0.
Reconciliation: 544 lib at the Phase 5a report → 553 lib now = +9 (8 new
`validate_structure`/`update_template` tests in Task 2, grep-verified below,
+1 — see note). Tasks 3–4 added no Rust. The total matches the Task 2
completion result (580) recorded in `task-2-report.md` and the ledger
(⚠️-adjudicated).

> **Note on the +9 vs +8 arithmetic (stated, not hidden):** the Task 2
> report records “553 passed (545 pre-existing + 8 new)”. The Phase 5a
> report’s lib count was 544. 544 + 8 = 552 ≠ 553; the Task 2 report’s own
> baseline (545) differs from the Phase 5a report’s 544 by one test whose
> origin is **not identifiable from the records available to this report**
> (no intervening Rust commit between `c716062` and Phase 5b Task 2 other
> than the docs commit `1d706f7` and the Phase-5a-final fix wave `70580b5`
> “propagate schedule overview errors and final-review report fixes” — the
> likely source, but not verified name-by-name here). This is a one-test
> baseline discrepancy between two prior reports, disclosed rather than
> silently absorbed; it does not affect the fresh 580 total, which was
> measured directly. The 8 new Phase 5b test names are grep-verified in
> “Per-frequency completion”.

Frontend (from repo root): the draft assertions script
(`node --experimental-strip-types tauri-app/scripts/schedule-draft-assertions.mjs`)
→ **166 checks passed** (158 from Task 1 + 8 from the Task 1 fix round,
assertions I20–I23; count mechanism verified by reading the script header:
`eq`/`deq`/`ok` counters fed by byte-exact transcriptions of the Rust
setter-test table in `domain/schedule.rs` and `ScheduleTestData` builders).
`npm run build` (`tsc && vite build`, from `tauri-app/`) → **exit 0**,
2245 modules transformed. Only warning: the pre-existing
`INEFFECTIVE_DYNAMIC_IMPORT` notice for `@tauri-apps/plugin-dialog`
(dynamic import in `App.tsx`, static in `PathField.tsx`). There is still
no frontend test framework (documented tradeoff inherited from Phase 4):
frontend verification is `tsc`/build, node-executed `logic.ts` assertions
(Tasks 1, 3, 4), Rust command/domain tests where the backend changed
(Task 2), and the recorded manual/CDP checks rolled up below.

## Phase 5b task inventory (all numbers trace to task reports / ledger)

Commit SHAs below were verified against `git log` for this report
(`1d706f7..a80f63a`); they match the controller’s list.

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `23a7dd7`, fix `34236f9` | TS draft conversion/validation layer in `logic.ts` (clone/default/reset/apply/enablement/validate, quarter lists) + `types.ts` slot-record tightening + golden assertions script | no Rust change (571); 166 assertions; npm build green (2243 modules) |
| 2 | `29813e4` | `Schedule::validate_structure` in `domain/schedule.rs` + pre-mutation wiring in `update_template_impl`; 6 domain + 2 command tests | 553 lib + 18 + 9 = 580; no frontend change |
| 3 | `1be36fb` | `ScheduleEditorDialog.tsx` + `ScheduleEditorControls.tsx` + styles + `monthlyRelativeSlotsOf` read helper in `logic.ts` (unmounted until Task 4) | no Rust change (580); 166 assertions re-run; npm build green (2243 modules) |
| 4 | `a80f63a` | Wiring into `TemplateScreen.tsx`: placeholder removed, shadow-sourced draft, awaitable `commitSchedule`, dialog-only error path + shadow rollback, pending guard in dialog | no Rust change (580); 166 assertions; npm build green (2245 modules) |
| 5 | this report | `PHASE5B_REPORT.md` (frequency coverage, manual rollup, residuals) | fresh run above: 580 passed, 166 assertions |

## Scope delivered

### Command registry delta (41 commands — unchanged)

Phase 5a shipped 41 commands (`PHASE5A_REPORT.md` §Scope). Phase 5b adds
**no new command**: server validation lives inside the existing
`update_template` (pre-mutation `validate_structure` check in
`update_template_impl`, `commands.rs:2093`; wrapper/registration
unchanged). Verified by reading the handler list for this report
(`lib.rs:194-236`): 41 entries, `get_schedule_overview` still the 41st,
`update_template` still registered at `lib.rs:213`. Total: **41** (41 + 0).

### Frontend

New components: `ScheduleEditorDialog.tsx` + `ScheduleEditorControls.tsx`
(Task 3). Modified surfaces: `logic.ts` (Task 1 draft layer ~906 lines +
Task 3’s 18-line `monthlyRelativeSlotsOf` read helper),
`scripts/schedule-draft-assertions.mjs` (new, Task 1 + fix round),
`TemplateScreen.tsx` (Task 4 wiring; the former “Edit schedule…”
placeholder ConfirmDialog and its state are gone — grep-verified: no
placeholder dialog remains at the button site, `TemplateScreen.tsx:915`),
`types.ts` (slot records tightened to `ScheduleSlots`), `styles.css`
(editor sections + `.schedule-save-error`). The dialog is opened from the
existing “Edit schedule…” button inside the unchanged `schedule != null`
block, sourced from the intended-value shadow (design §4.6).

## Per-frequency completion

Method, as in `PHASE4_REPORT.md`/`PHASE5A_REPORT.md`: a section counts
complete only where the named assertions/tests and/or the recorded manual
check exercise the operation and outcome cited. “Code-inspected only”
claims are stated as such, never upgraded. C# authority throughout:
`PublishAtScheduleViewModel.cs` (`VidUp.UI/ViewModels/`, the 2,716-line
editor view model cited in `PHASE5A_REPORT.md` §A) over domain
`Schedule.cs` (`VidUp.Business/`); Rust golden source: the setter tests in
`domain/schedule.rs` (message strings byte-exact, locked by the Task 1
assertions).

| Section | C# source | Tauri implementation (files) | Evidence | Parity status |
|---|---|---|---|---|
| **SpecificDate** | `Schedule.cs` specific setter (24h rule, `schedule.rs:817` message); `PublishAtScheduleViewModel` specific view | TS: `validateScheduleDraft` touch-only rule (`touchedSpecific`); dialog: date input (`min` = tomorrow, from `now` snapshot) + 96-value time select, both mark touched (`ScheduleEditorDialog.tsx`, Task 3). Server: exempt (§4.3) | Assertions I-series: untouched-past passes / touched fails / exact-boundary passes / 1s-early fails (Task 1 report). Manual (Task 4a): tomorrow 07:15 correctly left Accept disabled (24h rule fired live); day+2 07:15 saved, readback `specificDateDateTime: "2026-12-13T07:15:00"` | **Complete-with-documented-deviation** — touch-only 24h enforcement (below) |
| **Daily** | `Schedule.cs` daily setters (pair rule messages `schedule.rs:1049-1056`; slot messages `:1292-1348`); editor daily section | TS: `applySlotChange`/`applyDayActiveChange` daily targets, `applyAdvancedScheduleChange` (plain toggle, no check-fill — Rust `daily_set_has_advanced_schedule_is_plain_toggle` asymmetry reproduced), pair-rule validation. Dialog: attempt textbox + default time, Advanced toggle, Day 2/Day 3 toggles, three slot columns (96-list time 1, 97-list times 2/3) | Assertions: Daily C1–C19 (ordering/unset messages byte-exact, entry creation, `"HH:mm"`→`"HH:mm:00"` normalization, index guards), G1–G9 (fill-on-activate even advanced OFF, G4), H1 (advanced plain toggle), I-series pair keys, K-series enablement. Manual (Task 4a): every-2-days + `09:30` default + Advanced on + Day 1 slots `08:00`/`12:30` → readback `dailyDayFrequency: 2`, `dailyDayTimes["0"]: ["08:00:00","12:30:00",null]`; restart persistence confirmed | **Complete-with-documented-deviation** — validate-before-mutate/snap-back + ACCEPT-disabled vs C# accept-anyway (below); pair-rule dual-error display choice in §Residuals A (T1 line 3 / T3 line) |
| **Weekly** | `Schedule.cs` weekly setters (fill also on deactivate; last-active message `schedule.rs:1087`); editor weekly section | TS: weekly `SlotTarget`/`DayActiveTarget` (advanced-only fill, incl. on deactivate — G15), `weekly.active` zero-active key. Dialog: attempt + default time, seven weekday toggles (visible letter, SR full name), seven slot columns | Assertions: Weekly D1–D10, G10–G21 (no-fill advanced OFF G10; fill-on-deactivate G15), weekly zero-active + slot keys (I-series), K-series. Manual (Task 4a): every-3-weeks + Wednesday activated → `weeklyWeekFrequency: 3`, `weeklyDays: [true,false,true,false,false,false,false]`; persisted across restart | **Complete-with-documented-deviation** — same validate-before-mutate deviation as Daily |
| **Monthly (date-based + relative)** | `Schedule.cs` monthly setters (mode-conditional fill `schedule.rs:841-862`; relative last-combo message `:1191`; count guard `:1202`); editor monthly section (candidate model) | TS: monthlyDate + monthlyRelative targets, `applyMonthlyDateBasedChange` (mode-switch fill only while advanced), mode-conditional missing-entry validation (Task 1 fix round). Server: mode-conditional rule 4/5 (Task 2 ruling). Dialog: mode select; date-based day select 1–31 + Active toggle + slots; relative Position/Weekday pickers + Active toggle + index-based existing-combinations select + slots; collapsed `monthly.time1/2/3` errors; empty-combo state (hint + `monthly.active` + disabled Accept, no crash) | Assertions: MonthlyDate E1–E11 (incl. lowercase-`monthly` message quirks), MonthlyRelative F1–F9 (incl. Rust-Debug missing-entry string, null-list materialization), G17–G29 (monthly fill only activate+advanced; dormant revival; duplicate-combo rejection G29), H3–H5 (mode-switch fill), I20–I23 cross/selected-mode missing-entry (fix round), B1–B4/M1–M3 (dormant preservation, ScheduleTestData-shaped builders). Server: `validate_structure_rejects_missing_advanced_entries_mode_conditionally`. Manual (Task 4a): every-2-months + mode switched to Relative + First-Monday activated → `monthlyMonthFrequency: 2`, `monthlyMonthDateBased: false`, combos `[{First, Monday}]` | **Complete-with-documented-deviation** — collapsed monthly slot errors (section-level, Task 1 key scheme); mode-conditional missing-entry rule (ruling, below) |
| **Reset** | C# `Schedule.Reset()` (known bug: SpecificDate view not re-initialized — design §4.4) | TS: `resetSchedule(s, now)` = `defaultSchedule(now)` except `uploadedUntil`/`ignoreUploadsBefore` preserved, `startDate=now`, frequency Daily. Dialog: Reset button in header; resets `touchedSpecific` to false (reset value is future by construction). No Rust `reset()` added (conversion is TS-internal; ACCEPT patches whole-object) | Assertions J1–J3 (equals-default except preserved fields). Rust: defaults pass `validate_structure` (`validate_structure_accepts_default_fully_populated_and_past_specific`, incl. `Schedule::new`). Manual (Task 4c): sentinels `uploadedUntil=2030-01-02T03:04:05`, `ignoreUploadsBefore=2031-02-03T04:05:06` loaded; Reset+ACCEPT → `scheduleFrequency: "Daily"`, `startDate` ≈ launch wall clock, **both sentinels preserved** | **Complete-with-documented-deviation** — SpecificDate re-initialization fix vs C# bug (below) |
| **Server validation** | Design §4.3 enumeration over `Schedule.cs` setter rules (structural, not setter replay — auto-fill would mask missing entries) | Rust: `Schedule::validate_structure` (`schedule.rs:1281`) + `validate_slot_triple` (`:1580`) + `missing_day_times_entry_error` (`:1594`); wiring in `update_template_impl` before clone/mutation/`last_modified` (`commands.rs:2093`), inside the restoring transaction; absent/null patches skip. Frontend consumption (Task 4): awaitable commit, in-dialog role=alert surfacing, shadow rollback to last server value | Rust (8 new, grep-verified for this report): `validate_structure_accepts_default_fully_populated_and_past_specific`, `validate_structure_rejects_nonpositive_active_frequency`, `validate_structure_rejects_slot_violations_with_setter_messages`, `validate_structure_rejects_daily_pair_and_zero_active_rules`, `validate_structure_rejects_out_of_range_keys_and_duplicates`, `validate_structure_rejects_missing_advanced_entries_mode_conditionally` (`domain/schedule.rs:3468-3737`); `update_template_schedule_round_trip_and_past_specific_pass`, `update_template_rejects_invalid_schedule_and_leaves_graph_unchanged` (`commands.rs:6404,6468`) — the latter asserts stored `Template` incl. `last_modified` byte-identical after rejections (b)–(f). Pre-existing `template_schedule_interlocks` (`commands.rs:6271`) stays green. Manual (Task 4b1–b3): direct-CDP slot-order rejection with graph intact; dialog rejection stays open with in-dialog alert; reopened draft shows last server value (rollback live) | **Complete-with-documented-deviation** — single-error (first-violation) API vs TS per-field map; active-frequency-only `>0` scope (below) |

### Documented deviations (explicit)

Every deviation below is intentional per design §4 (binding) or a ledger
ruling; none is a silent divergence.

- **Validate-before-mutate + ACCEPT-disabled (vs C# accept-anyway).**
  C# writes failed fields into the live domain silently (old value
  retained, mirror/domain inconsistency possible) and ACCEPT stays
  enabled. Tauri instead: every edit is validated against the draft
  first; a failing edit is not applied (controlled selects/checkboxes
  snap back to the draft value, the setter’s message shows on that
  field); ACCEPT is disabled while the draft is invalid, an attempt
  textbox is unparseable, or the loaded schedule itself violates a rule.
  Two-layer attempt model (design §4.1): free-text frequency boxes hold
  attempt text separately and only write through on a successful parse
  (`parseFrequencyAttempt`; draft keeps last valid value); discrete
  selects snap back with the exact setter message. This is a correction,
  not a regression: the user always sees why ACCEPT is unavailable
  (field errors + an “Other sections block Accept” summary, Task 3).
- **Draft-derived enablement.** C# reads enablement from the
  post-writeback domain, so it can disagree with the visible toggle
  during invalid edits. Tauri derives all enablement from the draft
  (`computeEnablement`, assertions K1–K16: default-time = !advanced;
  slot1/2 = advanced && active; slot3 additionally requires slot2 set).
  Intentional per design §4.1.
- **Reset SpecificDate re-initialization.** C# `Schedule.Reset()` does
  not re-initialize the SpecificDate view (known bug). Tauri re-inits
  the whole draft including SpecificDate (tomorrow rounded up to the
  quarter, exact Rust rounding — the pre-existing `resetPublishAtValue`
  helper truncates seconds and differs at exact-quarter-with-seconds;
  `defaultSchedule` implements the exact Rust computation instead,
  pinned by assertion A2b; ledger-adjudicated correct). Recorded as a
  fix, per design §4.4.
- **Server structural validation scope.** `validate_structure`
  enumerates design §4.3 rules structurally (active frequency `>0` with
  the existing C# string `"Only numbers > 0 allowed."`; every present
  day-times entry incl. dormant slot-validated via the existing helpers
  — messages byte-identical to the setters; daily `0..=2` /
  monthly-date `0..=30` key ranges; duplicate relative combos/day-times
  keys → `"Unexpected MonthRelativeCombination count."`; daily pair
  rule; weekly zero-active unconditional, monthly zero-active
  **mode-conditional**; advanced+active missing entry, monthly
  **mode-conditional** per the Task 1 controller ruling — only the
  selected mode’s missing entries are flagged, entries present in
  either mode still get slot validation). Two scope choices vs the TS
  layer, both per ruling/design: (i) frequency `>0` is checked for the
  **active frequency only** server-side (TS checks all three attempt
  boxes, C# editor parity) — inline-edit compatibility; (ii) the
  SpecificDate +24h rule is **exempt server-side** and enforced TS-side
  only on specific-controls edit (`touchedSpecific`), so a legacy past
  SpecificDate never locks out unrelated edits. Anti-lockout is pinned
  by the round-trip test (fully populated schedule with dormant entries
  resends unchanged and passes) and the past-SpecificDate assertions.
- **Single new rule-5 message string.** The only new literal introduced
  by Phase 5b’s server validation, defined once in
  `missing_day_times_entry_error()` (`schedule.rs:1596`, grep-verified):
  > `"Missing day-times entry for an active advanced-schedule day."`
  No C# precedent exists (C# auto-fills these entries, so the state is
  unreachable there). It is intentionally generic across
  daily/weekly/monthly; field-specific hints remain the TS layer’s job.
  All other server messages are verbatim existing setter/engine strings.
- **Off-quarter preserve-until-touched.** Stored slot/default/specific
  values outside the 96-value quarter list (or carrying seconds) render
  as a disabled “Custom time” placeholder with the original string kept
  verbatim in the draft; nothing mutates on render; picking a quarter
  value normalizes on touch (design §4.5). Known edge (Task 3 concern
  4, also §Residuals A T3 line): for slot 2/3 the placeholder shares the
  empty option’s value, so clearing such a value to `null` requires
  first picking a quarter value. C# parity note: C#’s getter returns
  `null`/empty display for off-list values; Tauri preserves the data
  instead of dropping it — deliberate data-preservation deviation.
- **Inline-failure shadow retention asymmetry (pre-existing, bounded).**
  On dialog-ACCEPT rejection the shadow rolls back to the last
  server-acknowledged schedule (design §4.6, Task 4). On **inline**
  commit failure the pre-existing behavior is retained unchanged: toast
  shows, but the shadow keeps the rejected intended value, so the next
  inline commit builds on un-acked state. Deliberately not changed in
  Phase 5b (Task 4 concern 1); bounded consequence: a poisoned shadow
  can only originate from an inline edit the server rejected, and the
  dialog path (the structural surface) is rollback-clean. Listed as an
  open triage item in §Residuals A (T4 line 1).
- **Minor recorded deviations (Task 3, for completeness):** C# help
  tooltip icons → visible one-line hints (a `title`-only tooltip is not
  keyboard accessible); empty slot option labeled `"None"` instead of
  C#’s blank entry; monthly slot errors collapsed section-level
  (`monthly.time{s}`, first violation wins — Task 1 key scheme), linked
  to the slot selects via `aria-describedby` but not rendered per
  violating entry. The relative-picker Monday-first order is in
  §Residuals A (T3 line), not here, because the ledger carries it as a
  deferred minor.

## Manual-check records rollup (Tasks 1–4)

Tasks 1–2 had no manual launch by design (pure logic / Rust-only; all
evidence is the 166 assertions and the 8 new Rust tests). Task 3’s
component was unmounted, so its verification is build + assertion re-run
only — stated plainly, not upgraded. All Task 4 live checks ran bounded
GNU `tauri dev` launches (`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`,
winlibs-restore on PATH, shell-only `RUSTFLAGS`) over CDP against an
isolated `VIDUP_FOLDER_SUFFIX=-Phase5bT4Manual1211` dir (created by the
launches, deleted afterwards; the real `VidUp` dir was never touched —
mtime/data isolation per the Task 4 report). Quoted probe values are the
surviving evidence (ledger-adjudicated, same pattern as Phases 4/5a).

| Task | Environment | Exercised live (evidence) | Not exercised live (honest gaps) |
|---|---|---|---|
| 1 (draft logic) | — (node assertions only) | 166 golden assertions (158 + 8 fix-round) byte-exact vs Rust setter table + `ScheduleTestData` builders; build green | No UI existed yet. By design, not a gap |
| 2 (server validation) | — (Rust tests only) | 8 new tests (6 domain + 2 command) incl. graph-unchanged and round-trip anti-lockout pins | No frontend consumed rejections yet (Task 4 wires that). By design, not a gap |
| 3 (dialog UI) | — (component unmounted) | Build green (2243 modules); 166 assertions re-run after the `monthlyRelativeSlotsOf` addition; code-inspected self-review (attempt/snap-back per control type, enablement wiring, monthly empty-state/dormant paths) | **No browser/manual check was possible** (unmounted until Task 4) — every Task 3 behavioral claim rests on code inspection + Task 4’s later live pass, not on Task 3 evidence |
| 4a (per-frequency edits) | Bounded `tauri dev` + CDP, isolated suffix; template seeded via IPC + default schedule patched in | Per-frequency dialog edits with IPC readback after each: Daily (freq 2, `09:30`, Advanced, slots `08:00`/`12:30`), Weekly (freq 3, Wednesday), Monthly relative (freq 2, mode switch, First-Monday), SpecificDate (day+2 `07:15`; tomorrow-`07:15` attempt correctly blocked by the 24h rule). Restart launch 2 readback: all persisted. Focus enters dialog on open and returns to the “Edit schedule…” button after Accept-close | Dark scheme, 320px/200% zoom: not recorded in the Task 4 report — **not exercised** (unknown whether inspected). The Monthly **date-based** slot path was not separately driven live in 4a (mode switch + relative activation were; date-based slot editing rests on assertions + Task 3 inspection) |
| 4b (server rejection) | Same; b3 additionally via a temp-dir `templatelist.json` edit between launches (app stopped, suffix dir only) | **b1** direct-CDP `update_template` slot-order violation → `invalid schedule: Monday Time 1…`, graph intact on readback. **b2** inline edit afterwards succeeds (scope note in Task 4 report: proves server graph uncorrupted; the direct call bypasses the frontend shadow). **b3** dialog Accept against a TS-valid/server-invalid dormant entry (`dayIndex 31`): dialog stays open, in-dialog role=alert shows the server message verbatim, pending clears, reopened draft shows last server value `5` not rejected `7` (**rollback exercised live**); after cleaning the injected key, inline edit succeeds | SR announcement of the alert: structure-verified via DOM only. The exact `Saving…` paint: **code-inspected only** (local IPC resolves faster than a frame poll; disabled/`aria-busy` wiring code-verified) |
| 4c (Reset) | Same; sentinels injected via temp-dir store edit between launches | Reset button → draft returns to Daily defaults; ACCEPT persists; readback confirms `uploadedUntil`/`ignoreUploadsBefore` sentinels preserved through Reset + whole-object patch | — |

Cross-cutting gaps, stated for the record:

- **Real-keyboard Escape: still unexercised.** Task 3 routes Escape
  through the native `<dialog>` `cancel` event (`preventDefault` →
  `onCancel`); Task 4 exercised focus return after an Accept-close, not
  a physical Escape keypress. Same status as Phases 4/5a.
- **Reduced-motion:** Task 3 added no motion (report states “no motion
  added”; tokens only, global `:focus-visible` reused) — there is no
  reduced-motion branch to exercise in this dialog. Code-inspected
  trivially; not a live check.
- **Loading paint:** the dialog needs no fetch (props snapshot), so
  there is no loading state; the error paint (b3 alert) **was**
  exercised live. The `Saving…` pending paint is the only
  inspection-only paint (above).
- **Edits during the in-flight save window:** not exercised live as a
  user scenario; the behavior (edits silently discarded on
  success-close) is recorded from code analysis in the Task 4 report
  (concern 4) and carried in §Residuals A (T4 line 2). All editor
  handlers clone, so the captured draft cannot be corrupted — that
  property is code-verified, the discard itself is disclosed, not
  live-probed.
- **Screen-reader announcements:** no SR available in any Phase 5b task;
  roles/names/`aria-describedby`/`aria-invalid`/`role="alert"` are
  structurally verified only. Gate unchanged (§Residuals E).

## Controller rulings and ⚠️ adjudications applied (Phase 5b)

Rulings (ledger): continue on `feat/tauri-phase0-spike` / PR #4, push
only at Phase 5b completion; seaglass treated as unavailable this phase,
implementers rotate Ember/subq, reviewers Ember; **server validation is
a structural validator** enumerating design §4.3 rules (not setter
replay); SpecificDate future-check exempt server-side, TS-side on
specific-controls edit only; **monthly missing-entry validation is
mode-conditional on both layers** (Task 1 ruling, `progress.md` line 35:
evidence — Rust/C# advanced and mode setters fill only the selected
mode, the engine consults only the selected mode, TS zero-active checks
were already mode-conditional; cost if wrong: a legacy schedule with
missing entries in the non-selected mode passes validation,
engine-harmless since that mode is not consulted). The Task 1 fix loop
was driven by this ruling (Important: date-branch missing-entry check
was unguarded while the relative branch was mode-guarded).

⚠️ adjudications (ledger, summarized): Task 1 — 158-assertion/build
claims accepted from implementer evidence (inspection-consistent);
`defaultSchedule` exact-rounding deviation adjudicated correct; Task 2
cross-mode semantics resolved by the mode-conditional ruling. Task 2 —
suite totals (580) accepted from implementer evidence; test code
inspected in diff. Task 4 — manual (a)(b)(c) + build/166 claims accepted
as inspection-consistent; code paths verified by reviewer. (Task 3
carries no ⚠️ line; its “unmounted, build+assertions only” limitation is
recorded in the rollup above, not adjudicated away.)

## Residuals rollup

### A. Final-review triage list — all Phase 5b ledger deferred minors (Tasks 1–4 + fix round)

Source: `progress.md` deferred-minor lines, cross-checked line-by-line
for this report. **9 ledger lines**, grouped exactly as the ledger
groups them (no regrouping, no drops). All are **open at HEAD `a80f63a`**
unless marked closed; none was fixed in this documentation task. The
Task 1 fix round (`34236f9`) introduced no new deferred-minor line (its
change is the mode-conditional ruling above, already counted as closed
by the fix).

| # | Ledger line (task) | Status at HEAD |
|---|---|---|
| 1 | T1: auto-fill truth-table cells unpinned — monthly deactivate-no-fill, relative activate-new fill, date-direction mode-switch fill, advanced-OFF no-fill (implementations inspected correct; assertions cover adjacent cells — G/H series — but these four cells have no golden pin) | Open — add pins or accept inspection |
| 2 | T1: `validateScheduleDraft` ignores out-of-range map keys + duplicate relative day-times keys (adjudicated acceptable: not producible via apply fns, legacy-only; Task 2 server owns the check; Task 4 surfaces unmapped server errors at dialog level — both now true, the TS-side gap itself remains by design) | Open (by-design split; server owns + dialog surfaces, exercised live in Task 4b3) |
| 3 | T1: daily pair rule emits both day2/day3 errors in the sole violating state (day2 message directionally odd on its toggle; display choice deferred to Task 3 — Task 3 displays only the actionable day-3 message on the Day 3 toggle; the day-2-direction message is computed but not shown) | Open (display choice made; emit-both behavior retained) |
| 4 | T2: single-error precedence divergences vs TS — Day-3 pair message only (server) vs both keys (TS); rule-5 generic message across modes; duplicate checks before zero-active. Predicate identical, first-message differs (mandated by the single-`Result` API) | Open (inherent to API shape; pinned by tests) |
| 5 | T2: rejection tests don’t pin save-queue-not-scheduled; `Schedule::new` pass pinned at domain level only (compositional coverage accepted by reviewer) | Open (test-hardening only) |
| 6 | T3: Accept had no in-flight re-entry guard and swallowed `onAccept` rejection with an empty catch (`ScheduleEditorDialog.tsx:315-323` at Task 3 HEAD) — Task 4 must surface save errors in-dialog + cheap pending-flag defense | **Closed by Task 4 (`a80f63a`)** — pending flag (state + sync ref guard) disables Accept/Cancel/Reset and ignores Escape mid-save; rejection renders in a stable `role="alert"` region (“Could not save schedule. … Fix the schedule and try again.”); exercised live in Task 4b3 |
| 7 | T3 bundle: monthly toggle apply-errors keyed by static ids, not per selected day/combo (stale error follows a selection switch); daily `day2Active` message displayed nowhere visible (see #3); off-quarter slot2/3 placeholders suppress the `None` option until re-picked (deviation recorded above); relative weekday picker Monday-first vs C# Sunday-first (display order only); collapsed `monthly.time` errors linked to the currently selected entry with no `aria-invalid`; hint paragraphs unassociated via `aria-describedby` | Open (all six facets; cosmetic/display-level, no data risk identified) |
| 8 | T4: inline-failure shadow retention asymmetry — inline path retains the rejected intended value (pre-existing); dialog path rolls back per §4.6. Acceptable bounded (deviation recorded above) | Open (pre-existing; parity would need a separate inline-catch change) |
| 9 | T4: edits during the in-flight dialog save window silently discarded on success-close (no corruption risk — handlers clone; one local IPC round-trip; optional freeze-controls fix); `Saving…` paint / SR announcement inspection-only (disclosed) | Open (optional hardening; paint/SR folded into gate §E) |

For completeness, Phase 5b items that are **not** deferred minors: the
Task 1 mode-conditional fix (§above, closed by `34236f9`); the
`defaultSchedule` exact-rounding choice (ledger-adjudicated correct);
the deterministic TS/server message sharing (byte-exact by assertion);
and the Task 4 (b3) boundary behavior — a legacy-invalid *server*
schedule makes every whole-object patch reject until the dormant entry
is removed by other means (design §7 risk, inherent to
rollback-to-server-value; the dialog at least surfaces the server
message instead of losing the edit silently).

### B. Phase 6 — OS integration (not started)

Per the Phase 5b plan follow-up list and `PHASE4_REPORT.md` §H (inherited
unchanged): PostUploadAction execution, Automation hooks,
FileSystemWatcher auto-import, taskbar progress reflection, the
12-hour auto-playlist timer, and the `powercfg` elevation verification.
Phase 5b touched none of these (phase diff is 9 editor/validation
files only — verified for this report). Earliest formalization: the
Phase 6 plan.

### C. Create-playlist-on-YouTube — unimplemented new feature (not parity debt, unchanged)

Creating a playlist **on YouTube** has no C# precedent: the C# “NewPlaylist”
is an *import* dialog (fetch + select + register locally), completed in
Phase 5a. A create-on-YouTube capability would need, from scratch:
service POST, DTO, command, and error-code design, then owner decision
(parent design §3.2, plan follow-up item 2). Phase 5b did not adopt,
design, or partially implement it. Recorded here so final review does
not book it as missing parity. Owner decision pending; no phase
currently owns it.

### D. Phase 4/5a CARRY inheritance (pointer + deltas)

Canonical residuals stay in `PHASE4_REPORT.md` §D (triage #1–#51), §E
(Task 9 LOW list), §F (unverified-rendered), §H (Phase 6), §I (Phase
7β/8 distribution gates), successor §C/§D of `PHASE5A_REPORT.md` (17
triage items split from 9 ledger lines), and §J there (inherited Phase
1/2+3 pointers). Deltas since the Phase 5a report — stated here so the
pointer does not mislead:

- **Closed by Phase 5b (exactly one):** the PublishAtSchedule editor
  placeholder (Phase 4 §G; restated still-open in `PHASE5A_REPORT.md`
  §A/§D). The “Edit schedule…” button now opens the real editor
  (`ScheduleEditorDialog`, Tasks 3–4); the placeholder ConfirmDialog is
  removed (grep-verified, §Scope). This was the only Phase 4/5a CARRY
  dialog placeholder Phase 5b was scoped to close, and the phase diff
  confirms nothing else in §D/§E of either prior report was touched
  (9 files: `logic.ts`, assertions script, `types.ts`, `styles.css`,
  two new dialog components, `TemplateScreen.tsx`, `commands.rs` +
  `domain/schedule.rs` validation/wiring/tests only).
- **Explicitly NOT closed (expectation check):** the Phase 5a §C item
  “T2: no 00:00-slot boundary test” for Schedule Overview. The Phase 5b
  ledger’s carried-context line suggested Task 1/2 tests “should pin
  00:00 boundaries while there”; grep-verification for this report
  confirms no such test was added (Task 2’s 8 new tests are all
  `validate_structure_*` / `update_template_*`; no overview-boundary
  test exists). The item remains open in `PHASE5A_REPORT.md` §C #5,
  inherited unchanged. (Counting note: the 5b ledger’s carried-context
  line says “§C 14 open minors”; `PHASE5A_REPORT.md` §C itself lists 17
  numbered items split from 9 ledger lines. This report follows the
  5a report’s own §C enumeration — 17 — as canonical.)
- **Still open from Phase 4 §G:** the About dialog’s bundled
  `license.rtf`/`privacy.rtf` links (omitted in Phase 4 — no
  bundled-resource opener; untouched by Phase 5b).
- Everything else is inherited **unchanged** by reference: the 22
  pin-pending image/`FirstStart` test gaps, the backend gaps (Phase 4
  §C there, incl. reset-to-template enum and `thumbnail_exists` DTO),
  the Phase 5a §C triage list (17 items, incl. the import
  exclusion/search runtime pass still owed once a signed-in account
  exists, and the template-change card-selector path still never driven
  live), Phase 6 OS integration (§B above), and the Phase 7β/8 gates.
  The Phase 4 §A gates are restated as unchanged in §E below because
  Phase 5b re-verified none of them.

### E. Recorded gates — unchanged

- **MSVC release re-verify: still open.** All Phase 5b verification used
  GNU dev builds/tests (winlibs-restore tree; the canonical winlibs path
  lacks `ld.exe`/`gcc.exe`). No MSVC build has ever linked on this
  machine (`link.exe not found`); the MSVC release build (`tauri build`),
  size/memory re-measurement, and the Phase 4 runtime smokes under MSVC
  remain unverified. Owner: pre-distribution gate (Phase 7/8), as in
  `PHASE4_REPORT.md` §A / `PHASE5A_REPORT.md` §E.
- **Screen-reader walk: still not reviewed.** No SR was available in any
  Phase 5b task; dialog announcements/focus behavior are verified only
  structurally (roles, names, DOM/CDP probes). Real-keyboard Escape
  injection likewise remains unprobed (Task 3 routes the native `cancel`
  event; Task 4 exercised focus return after Accept-close, not a
  physical Escape). Owner: hardening.
- **.NET harness: still not run.** `VidUp.JsonHarness` remains
  code-complete, **never compiled or executed** (no .NET SDK in this
  environment; none installed). Bidirectional .NET↔Rust file
  compatibility is still unverified. Owner: CI gate setup / Phase 7β.
- Inherited with §D by reference: real-Google E2E execution (owner beta,
  Phase 7β), `powercfg` elevation check (Phase 6), culture-list
  provenance caveat, and the GNU linker `.rsrc` warning note.

## Conclusion

Phase 5b completes the last Phase 4 dialog placeholder: a real
PublishAtSchedule editor (TS draft layer with byte-exact C#/Rust-setter
validation messages, 166 golden assertions) over a new server-side
structural validator inside the existing `update_template` (41 commands,
unchanged count), wired through the existing queued-save shadow with
await-and-rollback semantics. Pinned by 580 green Rust tests (553 lib,
+8 new in this phase by test name, +1 baseline delta disclosed above),
166 green draft assertions, a green frontend build (2245 modules), and
bounded live CDP launches covering per-frequency edits, restart
persistence, both rejection paths, rollback, and Reset preservation.
The stated risks are unchanged in kind: the `Saving…` paint, SR
announcements, real-keyboard Escape, and edits-during-save window
remain inspection-only or undisclosed-by-live-probe; the MSVC,
screen-reader, and .NET-harness gates are exactly as open as Phase 5a
left them; and one ledger expectation (the 00:00 boundary pin) was not
met by this phase and stays open in the inherited 5a list. What remains
is Phase 6 OS integration, the unadopted create-on-YouTube new feature
(owner decision, not parity debt), 8 open Phase 5b triage lines (§A,
one closed by Task 4), and the inherited Phase 4/5a CARRY (§D) ahead of
the Phase 7β/8 gates.
