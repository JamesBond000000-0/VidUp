# Tauri Phase 6d Report — Folder Watching Completed

Date: 2026-12-12
Branch: `feat/tauri-phase0-spike` (continued; PR #4 updated by push at phase end)
Base before Task 1: `67df693` (Phase 6d design+plan docs commit)
Last Phase 6d code commit before this report: `f43149f` (Task 2 fix round;
Task 3 adds this report, committed together as
`docs(tauri): record Phase 6d folder watching coverage and residuals` — see
`git log`)
Scope of this report: Phase 6d coverage accounting, the Task 3 manual live
verification record, a fresh verification re-run, and consolidated
residuals. No Rust, frontend, or C# code was changed for this report.

This report accounts for the folder-watching subsystem Phase 6d closes
(watcher manager with derived entries, resync, intake event mapping, the
sequential retry/dedupe consumer, fallback-account intake, the auto-start
seam, the `upload:added` event, and teardown). Phase 1–6c coverage
accounting is **not** re-derived here: the 130-case reconciliation in
`PHASE4_REPORT.md`, the Phase 5a accounting in `PHASE5A_REPORT.md`, the
Phase 5b accounting in `PHASE5B_REPORT.md`, the Phase 6a accounting in
`PHASE6A_REPORT.md`, the Phase 6b accounting in `PHASE6B_REPORT.md`, and
the Phase 6c accounting in `PHASE6C_REPORT.md` (including their CARRY
inheritances) are unchanged by Phase 6d, which touched no dialog,
validation, persistence-format, session-OS, automation-hook,
post-upload-action, engine, or domain-matching surface. Phase 6d closes
the folder-watching scope listed in `PHASE6C_REPORT.md` §Residuals B
(and renumbered there from `PHASE6B_REPORT.md` §Residuals C); the
dependency and resync-policy decisions that report left pending were
ruled in the Phase 6d design (§2 approach B, §4) before implementation.

## Executive summary

- Phase 6d Tasks 1–2 are code-complete and review-clean per the SDD ledger
  (`progress.md`), including one fix round each (Task 1: Windows
  `Create(Any)` intake, `f6abeb5`; Task 2: ready-first duplicate collapse,
  `f43149f`). Task 3 is this report plus the bounded live verification,
  which **passed all seven manual steps** (direct intake, filter
  exclusion, subfolder recursion, rename-into-folder intake, locked-file
  retry at the production interval, resync to a new root without restart
  with old-root exclusion, and clean exit) — see “Manual-check record”.
  Task 3 changed no code.
- Fresh full Rust suite for this report (GNU+MinGW procedure in
  `tauri-app/TOOLCHAIN.md`; re-run after the final fix wave):
  **693 passed, 0 failed** (666 lib + 0 bin +
  18 domain_scenarios + 9 task5_events + 0 doc-tests), exit code 0.
  Schedule draft golden assertions: **166 checks passed**
  (`node --experimental-strip-types scripts/schedule-draft-assertions.mjs`,
  maintained unchanged since Phase 5b). `npm run build` green, exit 0
  (2245 modules transformed; only the pre-existing
  `INEFFECTIVE_DYNAMIC_IMPORT` warning for plugin-dialog). See “Fresh
  verification run”. The 693 total is the Task 2 fix-round completion
  state (691) plus **2 final-fix-wave tests** (delete-account watcher
  resync, manager-lock poison recovery); the progression from the
  Phase 6c fresh run (654) is fully attributed by test name in
  “Phase 6d task inventory”.
- Subsystem outcomes: watcher manager/derived entries, resync, intake
  mapping, consumer retry/dedupe, fallback account, auto-start seam,
  `upload:added` event, and teardown are each **complete** or
  **complete-with-documented-deviation** per the table in
  “Per-subsystem completion”; none is partial as implementation.
  Documented deviations (explicit, §Documented deviations):
  resync-on-template-change (vs C# startup-only snapshot); Rename-To
  intake (vs C# Created-only); single-watcher dedupe (vs C# per-watcher
  enqueue); fallback = first graph account (vs C# filter-selected
  account); read-open write-ready probe (vs C# `File.OpenWrite`);
  pre-retry (not post-ready) subscriber matching; absolutize-only path
  normalization.
- Live evidence highlights (Task 3, bounded GNU dev launch over CDP,
  isolated `VIDUP_FOLDER_SUFFIX=-p6d-task3-manual`): all five `.mp4`
  intakes appeared exactly once with matching `upload:added` GUIDs
  (direct, subfolder, rename-into-root, locked-then-released, and
  post-resync new-root); `.txt` and old-root and folder-creation cases
  produced no intake; the locked file (exclusive `FileShare.None` hold,
  released after ~8 s) was intaken at **+30.19 s** — exactly one
  production retry interval — live-proving the read-open probe against
  an exclusive holder; flipping `start_uploading_after_add` on produced
  a live `upload:session-started`/`session-finished (NoDataSent)` pair
  (fake auth: no bytes sent, all uploads `Failed`); window close exited
  cleanly with no leftover processes, ports free, temp dirs deleted,
  and the real `Documents\VidUp` byte-identical. Honesty limits are in
  the rollup, never upgraded: the recursive-change failure branch,
  backend-error rescan recovery, retry exhaustion, and the
  already-running/no-account/setup-failure branches remain
  unit-/inspection-evidenced only.
- Residuals: all **Phase 6d ledger deferred minors** (Tasks 1–2, grouped
  exactly as the ledger groups them; 2 lines, 6 facets, of which Task
  3's live pass **partially closes 1 facet** — the read-open probe live
  semantics, exclusive-holder half only, read-sharing-writer half
  carried-open — and the final fix wave closes facet 3) are consolidated
  in §Residuals A for final-review triage (5 facets open/carried:
  1, 2, 4 (partial), 5, 6). Phase 7β/Phase 8
  gates are §Residuals B. Phase 4/5a/5b/6a/6b/6c CARRY is inherited by
  pointer with 6d deltas in §Residuals C. Gates unchanged: **MSVC
  release build still never linked**, **screen-reader walk still not
  reviewed**, **.NET JSON harness still never executed**, real-Google
  E2E (owner Phase 7β), elevated `powercfg /requests` (procedure in
  `PHASE6A_REPORT.md` §Residuals D, still not performed).

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`.
Environment notes, recorded plainly (both runs this session, all
shell-only; nothing committed):

- The canonical winlibs tree (`…\winlibs\mingw64\bin`) is now a stripped
  tree (only the triplet `x86_64-w64-mingw32-gcc.exe` plus two DLLs — no
  `ld.exe`/`dlltool.exe`/`gcc.exe`/`windres.exe`), and `winlibs-restore`
  is absent. The rustup GNU self-contained dir has `ld.exe` +
  `dlltool.exe` but **no `windres.exe`**, so the first Task 3 dev launch
  failed in the Tauri build script (`NotAttempted("windres")`). The
  pre-existing `winlibs.zip` under `%TEMP%\opencode` was therefore
  selectively extracted (`mingw64/bin`, `lib`, `libexec`,
  `x86_64-w64-mingw32`) into `%TEMP%\opencode\winlibs-full` and its `bin`
  prepended to PATH — the same tree for the successful launch and for
  this cargo run. (A second failed launch in between recorded
  `gcc: fatal error: cannot execute 'cc1'` — the `libexec` prefix was
  missing from the first extraction; adding it fixed the launch. Both
  failures are environment-only; no code defect.)
- Port 1420 is held on this machine by an unrelated process (Telegram
  Drive `app.exe`, PID 16364), so the Task 3 launch used a **temp config
  override** (`--config` with a temp JSON: vite port 1430 + matching
  `devUrl`/CSP) — no repository change, per the task allowance.

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs-full\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 666 tests
test result: ok. 666 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 666 + 0 + 18 + 9 + 0 = **693 passed**, by suite: lib 666, bin 0,
`tests/domain_scenarios.rs` 18, `tests/task5_events.rs` 9, doc-tests 0.
Reconciliation: 693 = 666 lib + 18 + 9, 166 assertions. Against the
Phase 6c fresh run (654 = 627 lib + 18 + 9), the +39 is fully
attributed in the inventory below (28 watcher tests + 8 consumer
tests + 1 ready-first regression test + 2 final-fix-wave tests:
`phase6d_delete_account_resyncs_watcher_unwatch`,
`manager_lock_poison_recovers`); the Task 1 fix round
renamed/extended one test (no count change). Task 3 changed no code
and no test count; the +2 delta over the Task 3 run (691) is the final
fix wave only.

Frontend (from `tauri-app/`): the draft assertions script
(`node --experimental-strip-types scripts/schedule-draft-assertions.mjs`)
→ **166 checks passed** (unchanged since Phase 5b; Phase 6d touched no
schedule-draft logic). `npm run build` (`tsc && vite build`) → **exit 0**,
2245 modules transformed. Only warning: the pre-existing
`INEFFECTIVE_DYNAMIC_IMPORT` notice for `@tauri-apps/plugin-dialog`.
There is still no frontend test framework (documented tradeoff inherited
from Phase 4): frontend verification is `tsc`/build, the node-executed
draft assertions for the untouched draft layer, Rust command/domain
tests where the backend changed (Tasks 1–2), and the recorded
manual/CDP checks rolled up below.

## Phase 6d task inventory (all numbers trace to task reports / ledger)

Commit SHAs below were verified against `git log` for this report
(`67df693..f43149f` plus Task 3); they match the controller’s list.

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `c162932`, fix `f6abeb5` | Watcher manager + pure matching: `desired_watch_entries`/`entry_matches`/`file_filter_matches`/`intake_paths`, `WatchBackend` seam + `NotifyBackend` (notify 8.2.2), `WatcherManager` resync diff (new `watcher.rs`, `notify = "8"`). Fix round: accept `Create(File\|Any)` (Windows backend maps `FILE_ACTION_ADDED` → `Create(Any)`) | 655 lib + 18 + 9 = **682** (+28 watcher tests; fix round renamed/extended, no delta) |
| 2 | `43ef32a`, fix `f43149f` | Consumer + wiring: `WatchConsumerAccess` (managed-state via `AppHandle`), `process_watched_intake` (is_file → match → 10×30 s write-ready retry → first-account intake → `upload:added` → auto-start), sequential loop with drain-before-remove dedupe, `begin_upload_session` extraction, 4 template-mutation resync hooks, setup/teardown. Fix round: ready-first duplicate collapse (`drain_intake`) | 690 after `43ef32a` (+8 `phase6d_` tests = 663 lib); **691** after fix round (+1 regression = 664 lib) |
| 3 | this report | Live manual verification (7 steps, below) + `PHASE6D_REPORT.md` | fresh run above: **693 passed** (691 at Task 3 + 2 final-fix-wave tests), 166 assertions; Task 3 itself changed no code |

Lib progression check: 627 (Phase 6c) + 28 (Task 1) + 8 (Task 2) + 1
(Task 2 fix) + 2 (final fix wave) = **666** ✓.

## Scope delivered

### Command registry delta (43 commands — unchanged)

Phase 6d adds **no new command** and removes none: intake, resync, and
auto-start are all internal (setup spawn, template-mutation hooks,
consumer task). Verified by reading/counting the handler list for this
report (`lib.rs` `generate_handler!`): **43 entries** (unchanged since
Phase 6c). The only new contract surface is the `upload:added` **event**
(payload: `UploadAddedView { guids }`, GUIDs only — no secrets, no paths)
plus its frontend subscription. One new dependency: `notify = "8"`
(resolved 8.2.2, default features; parent-design pre-decided);
`unsafe` unchanged (none added); the upload engine
(`youtube/queue.rs`) and domain matching (`domain/lists.rs`) untouched.

### Files touched by the phase (Tasks 1–2)

`67df693..f43149f` (9 files, +2365/−3): Rust — `watcher.rs` (new;
manager, backend seam, pure matching, 28 tests), `Cargo.toml`/`Cargo.lock`
(notify), `commands.rs` (consumer section, session-start extraction,
resync hooks, event const, 9 tests), `dto.rs` (`UploadAddedView`),
`lib.rs` (`pub mod watcher`, `AppState` watcher fields, setup
construction + consumer spawn + initial resync, CloseRequested stop).
Frontend — `api.ts` (`UPLOAD_ADDED_EVENT` + `onUploadAdded`), `types.ts`
(`UploadAddedView`), `App.tsx` (subscription → existing `refresh()`).
C#: untouched.

## Per-subsystem completion

Method, as in `PHASE6C_REPORT.md`: a subsystem counts complete only
where the named tests and/or the recorded manual check exercise the
operation and outcome cited. “Code-inspected / unit-evidenced only”
claims are stated as such, never upgraded. Every test name below was
grep-verified against the current source for this report.

| Subsystem | C# source | Tauri implementation (files) | Evidence | Parity status |
|---|---|---|---|---|
| **Watcher manager / derived entries** | `MainWindowViewModel.cs:507-561` `setFileSystemWatchersForAutomation`: per template×filter `FileSystemWatcher`; gate `EnableAutomation && AddNewFilesAutomatically`; deviating folder (exists) non-recursive else FolderBased root (exists) recursive; `Filter` per comma-segment | `watcher.rs`: `desired_watch_entries` (`:68`) reproduces the gate/selection (absolutize-only keys, same-folder merge with recursive = OR, subscribers in template order; `exists` predicate injected, production `Path::exists`); one `notify::RecommendedWatcher` behind `WatchBackend`/`NotifyBackend` (`:242`) with multiple registered paths instead of C#’s watcher-per-template×filter; `entry_matches` (`:133`) recursive = proper descendant / non-recursive = direct child, component-wise case-sensitive (`lists.rs` parity). Built in setup (`lib.rs:227-243`); creation failure → traced, `watcher: None`, app still starts | Tests (11 `desired_*`): `desired_gates_automation_off`, `desired_gates_settings_missing_or_intake_off`, `desired_gates_filename_based_without_deviating`, `desired_gates_nonexistent_folders`, `desired_blank_deviating_falls_through_to_root`, `desired_blank_root_yields_no_entry`, `desired_deviating_folder_non_recursive_wins_over_root`, `desired_folder_based_root_recursive`, `desired_same_folder_merges_subscribers_recursive_wins`, `desired_same_deviating_folder_merges_non_recursive`, `desired_distinct_folders_keep_template_order`; containment `entry_matches_recursive_boundaries` / `entry_matches_non_recursive_boundaries` (folder-itself and `Root2` prefix-sibling excluded), `matching_subscribers_absolutizes_relative_candidates`, `production_new_creates_backend_and_resyncs_empty` smoke. Manual (Task 3): FolderBased+`*.mp4` template watched the temp root live — direct/subfolder intakes below | **Complete-with-documented-deviation** — single-watcher subscription model vs C# per-watcher objects (below); filter is a pure predicate per subscriber vs C# `Watcher.Filter` segments (empty-segment facet, §Residuals A) |
| **Resync** | *(none)* — C# builds watchers once at startup (`:440` call in ViewModel init); edits apply only after restart | `WatcherManager::resync`/`resync_with_exists` (`watcher.rs:332`/`:361`): removals → in-both changes → additions; subscriber-only changes make **zero** backend calls; recursive-flag change = unwatch+watch; table never claims an unconfirmed watch (failed watch ⇒ absent/retry, failed removal ⇒ retained empty-subscriber retry marker); post-`stop` resync is a no-op `Ok`. Triggers: initial load (`lib.rs:320`), after each template create/update/copy/delete (`commands.rs:2097`, `:2238`, `:2328`, `:2381` via `resync_watcher_from_graph` `:5579`), and backend error/rescan signals through the consumer’s resync channel. Failures trace-only, never fail the template command | Tests: `resync_adds_watches_and_matches`, `resync_idempotent_without_changes`, `resync_subscriber_only_change_skips_backend`, `resync_removes_missing_folders`, `resync_recursive_flag_change_rewatches`, `resync_watch_failure_not_in_table_and_retried`, `resync_unwatch_failure_retains_entry_for_retry`, `stop_is_idempotent_and_resync_afterwards_is_noop`; `phase6d_template_mutations_resync_watcher_failure_trace_only` (update records `watch:<abs>:<recursive>`; failing backend still returns `Ok` on delete). Manual (Task 3 step 6): root edited `watched1`→`watched2` via `update_template` with **no restart** — new-root file intaken (+223 ms), old-root file produced no intake | **Complete-with-documented-deviation** — resync-on-template-change is the owner-approved deviation from C# startup-only (§Documented deviations). Live-proven for root-change add/remove; the recursive-flag-change *failure* branch is unit-/inspection-evidenced only (§Residuals A) |
| **Intake event mapping** | `MainWindowViewModel.cs:547` `watcher.Created += onFileCreated` only; `:652-663` enqueues `e.FullPath` (no dedupe, no kind check beyond the watcher’s own file filter) | `watcher.rs:213` `intake_paths`: `Create(File\|Any)` → paths; `Modify(Name(To))`/`Modify(Name(Any))` → paths; everything else empty. **Fix-wave correction (`f6abeb5`):** notify 8.2.2’s Windows backend maps `FILE_ACTION_ADDED` → `Create(CreateKind::Any)` (`windows.rs:461` in the crate source) and never emits `CreateKind::File` — the original File-only mapping would have intaken **nothing** created directly on the target platform. Folder creations therefore also enqueue and are dropped consumer-side by the `is_file` gate (first step of `process_watched_intake`) | Tests: `intake_create_file_and_any` (incl. the flipped pin + explicit folder-path-passes case documenting the consumer drop), `intake_rename_destinations_only`, `intake_ignores_all_other_kinds` (exhaustive over constructible kinds). Manual (Task 3): direct create (step 1), folder create in watched root (`sub1`, `justafolder` — created, no upload), and rename-into-root (step 4) all behaved as mapped on the real Windows backend | **Complete-with-documented-deviation** — Rename-To intake (vs C# Created-only, owner-approved, below) and `Create(Any)` acceptance (forced by the backend’s kind mapping; folder drops are consumer-side) |
| **Consumer retry / dedupe** | `MainWindowViewModel.cs:563-649` sequential `observeFileCreationCollection`: `BlockingCollection.Take`; bounded retry — `File.Exists` check, `File.OpenWrite` probe, `Task.Delay(30000)` between attempts, max 10 (BUG-08), vanished/exhausted ⇒ skip+trace; `AddFiles(path, true)` on the UI dispatcher; consumer exceptions trace-and-continue (H-5) | `commands.rs`: `process_watched_intake` (`:5606`) pipeline `is_file` → subscriber match (empty ⇒ drop) → write-ready retry (`WriteReady` enum, `WATCH_WRITE_READY_ATTEMPTS = 10`, production `WATCH_WRITE_READY_INTERVAL` 30 s, injectable; `Vanished` skips at once, exhausted traces+skips) → intake → emit → auto-start; production probe `production_write_ready` (`:5468`) = read-open (`NotFound` ⇒ Vanished, other errors ⇒ Locked). `run_watch_consumer_loop` (`:5736`) is the single sequential task: unbounded queue, `in_flight` set covers queued+processing paths, retry waits `select!` on fixed deadline/cancel/intake/resync so the loop never bare-sleeps. **Fix-wave correction (`f43149f`):** `drain_intake` (`:5719`) runs synchronously before `in_flight.remove` and before each `pending` pop — duplicates enqueued before or during processing (incl. during the synchronous `add_files`, which has no await) are captured while the path is still in-flight and dropped; the false “graph-level dedupe” claim was deleted (verified: `lists.rs` mints a fresh `Uuid` per file unconditionally) | Tests: `phase6d_watch_retry_locked_then_ready_intakes` (Locked×2→Ready, 3 probes, 1 upload, 1 emission), `phase6d_watch_retry_exhausted_skips` (exactly 10 probes), `phase6d_watch_vanished_skips` (1 probe), `phase6d_watch_consumer_dedupes_repeated_path_events` (Locked-first, 3 sends ⇒ 1 intake), `phase6d_watch_consumer_dedupes_ready_first_duplicates` (fix-wave regression: always-Ready opener, duplicates queued pre-poll + enqueued mid-probe ⇒ exactly 1 probe/upload/emission; RED-proven 3 probes pre-fix). Manual (Task 3 step 5): exclusive-held file intaken at +30.19 s (one interval); steps 1/3/4/6 each produced exactly **one** upload + one `upload:added` despite co-emitted Create/Rename-To duplicates | **Complete-with-documented-deviation** — read-open probe vs C# `OpenWrite` (below); single-watcher dedupe vs C# per-watcher enqueue (below); exhaustion/vanished branches unit-evidenced only (production-interval exhaustion would take 5 min live) |
| **Fallback account** | Downstream of the consumer: `AddFiles(path, true)` (`MainWindowViewModel.cs:634`) → `UploadRibbonViewModel.AddFiles:704-709` passes `youtubeAccountForCreatingUploads` (the UI filter-selected account, `:483`/`:493`) as `fallbackYoutubeAccount` to `UploadList.AddFiles` (`UploadList.cs:189`); used only when no template (and no default template) matches | `ManagedWatchConsumerAccess::first_account` (`commands.rs:5524-5528`): the graph’s **first** account via managed-state lookup on every call; no account ⇒ trace + skip (no intake). Passed to the unchanged `add_files_impl(..., consider_automation_dir = Some(true))`; template matching itself (`get_template_for_file_path`) is untouched Phase ≤5b domain code | Test: `phase6d_watch_no_account_skips` (skip after 1 probe, no intake/emit/begin). Manual (Task 3): the seeded data dir already contained a default account (first account) plus the fake template account; all five live intakes matched the template, so the fallback was **not** the deciding account live — its exercised path was the unit test | **Complete-with-documented-deviation** — first-account vs C# filter-selected account (below). Note the intake in practice is template-matched (subscriber match gates the consumer first), so the fallback decides only for deviating-folder/default-template edge matches |
| **Auto-start seam** | `UploadRibbonViewModel.cs:719-723`: `if (addFilesResult.StartAutoUpload) startUploadingAsync()` (session-start internal path under the uploading lock, `:728+`) | `commands.rs:5696-5706`: non-empty intake + `result.start_auto_upload` ⇒ `begin_session()` via the access trait → extracted `begin_upload_session` (doc block `commands.rs:5869`, fn `:5876` — `:5865`/`:5872` at `8299362`, shifted +4 by the final-fix-wave delete-account hook; the former `start_uploads` body verbatim; the command is now a thin delegate, claim/`already-running`/zero-events contract preserved) with `resume_uploads` read from the managed atomic at call time. Already-running `Err` ⇒ traced and dropped, **no retry queue** (the running session re-snapshots each loop iteration and normally picks the upload up) | Tests: `phase6d_watch_auto_start_invoked_once` (`start_uploading_after_add` template ⇒ one begin), `phase6d_watch_auto_start_already_running_traced_and_dropped` (intake+emission still happen, exactly one begin, outcome Consumed); 6a claim-contract tests green through the extraction. Manual (Task 3 step 6): with `start_uploading_after_add` flipped on, the resync-intake produced live `upload:added` → `upload:session-started` → `upload:session-finished {result:"NoDataSent"}` and all queued uploads `Failed` (fake auth — session attempted, no bytes sent) | **Complete-with-documented-deviation** — trace-and-drop on already-running (no queue) per design §4.2; the session *attempt* is live-proven, a data-sent session remains the real-Google gate (Phase 7β) |
| **`upload:added` event** | *(none)* — C# `AddFiles` mutates the UI-bound `UploadList` on the dispatcher, so the list refreshes implicitly | `commands.rs:4232` `UPLOAD_ADDED_EVENT = "upload:added"`; emitted by the consumer only (never by manual dialog/drop adds, which already refresh locally) when `added` is non-empty, payload `UploadAddedView { guids }` (`dto.rs:287`, GUIDs only). Frontend: `api.ts` `onUploadAdded` + `App.tsx:678` handler → existing `refresh()` (same pattern as `session-finished`; no new copy, elements, or live regions) | Tests: emission asserted in the retry/dedupe/auto-start consumer tests (exactly one view with the new GUID); DTO shape in the consumer tests. Manual (Task 3): recorder subscribed via the app’s own `api.ts` module over CDP observed all five `upload:added` payloads with GUIDs matching `get_initial_state`, each followed by the upload appearing in both IPC state and the DOM list (titles present, `.txt`/old-root absent) | **Complete** — addition over C# (explicitly scoped in design §3.2: without it watcher intakes would be invisible until manual refresh); watcher-path-only emission mirrors the existing local-refresh split |
| **Teardown** | `MainWindowViewModel.cs:1108-1135` `Close()`: flush pending serializations, **then** stop watchers (`EnableRaisingEvents=false` + `Dispose`), `CompleteAdding()`, cancel consumer, wait ≤10 s. (Note C# flushes *before* stopping watchers — design §4.3 ruled the Tauri order timer → watcher → flush instead, beside the 6a/6c wiring.) | `lib.rs:325-341` `CloseRequested`: `auto_set_cancel.cancel()` → watcher `manager.stop()` (drops backend, clears table; idempotent) + `watcher_cancel.cancel()` → existing `flush_pending_saves`; deliberately no `prevent_default()`. Consumer exits on cancel or intake-channel close (backend dropped by `stop`) | Unit: `stop_is_idempotent_and_resync_afterwards_is_noop`; consumer loop-exit on cancel/closed channel is asserted in the loop tests’ teardown. Manual (Task 3 step 7): OS window close (`CloseMainWindow`) → process exited, launcher exit code 0, no leftover `tauri-app`/vite processes, no listeners on 1430/9223, temp dirs deleted, real `Documents\VidUp\settings.json` byte-identical (mtime + SHA-256 spot-check) | **Complete-with-documented-deviation** — watcher-stop inserted between the 6a timer cancel and the flush (design §4.3 order); C# awaits the consumer ≤10 s, Tauri cancels without awaiting (channel close + process exit reclaim it; same accepted shape as the 6c detached-task exit) |

### Documented deviations (explicit)

- **Resync on template change (owner-approved, design §2 approach B).**
  C# snapshots watchers at startup only; editing a template’s root,
  deviating folder, filter, or automation flags requires a restart
  there. Tauri re-derives the desired set after every template
  create/update/copy/delete and on backend error/rescan signals. This
  also bounds the “folder created after startup” limitation: a folder
  that did not exist at derivation time is picked up at the next resync
  (template edit, error signal, or restart), as documented in the
  design §4.1.
- **Rename-To intake (owner-approved).** C# subscribes `Created` only,
  so a file downloaded/renamed into a watched folder (the primary
  real-world path) is missed there. Tauri also intakes
  `Modify(Name(To|Any))` destinations (`watcher.rs:213`). Live-proven
  in Task 3 step 4. Consequence of this approved deviation (noted at
  final review): a rename *within* the watched folder also re-intakes
  under the new path, leaving the earlier old-path upload in the graph
  as a stale entry — there is no move/dedupe reconciliation.
- **`Create(Any)` acceptance (fix wave `f6abeb5`, controller ruling).**
  The design’s literal “Create(File)” cannot fire on Windows: notify
  8.2.2’s Windows backend maps `FILE_ACTION_ADDED` to
  `CreateKind::Any` and never produces `CreateKind::File`. Accepting
  `Create(File|Any)` also surfaces folder creations, which the consumer
  drops via its first-step `is_file` check (live-proven: folder creates
  in the watched root produced no upload).
- **Single-watcher dedupe vs C# per-watcher enqueue.** C# creates one
  watcher per template×filter-segment and enqueues per watcher event —
  the same file can be enqueued (and, the graph having no path dedupe,
  intaken) multiple times there. Tauri uses one `RecommendedWatcher`
  with a subscriber table, dedupes by absolutized path in-flight
  (fix-wave invariant: a path leaves `in_flight` only in the synchronous
  block after a drain that observed the channel empty). A duplicate
  enqueued strictly after that block is a separate later event and
  legitimately re-intakes — C# parity for genuine re-drops.
- **Fallback = first graph account vs C# filter account.** C# falls
  back to the UI’s currently selected filter account
  (`youtubeAccountForCreatingUploads`); the Tauri server has no such
  UI-filter state on the consumer path, so design §4.2 substitutes the
  graph’s first account (skip-with-trace when none exists). In the
  common case the subscriber-matched template supplies the account and
  the fallback is never consulted (true live in Task 3).
- **Read-open write-ready probe vs C# `File.OpenWrite`.** C# probes by
  opening for write (`:597`); Tauri probes by opening for read
  (`commands.rs:5468`). Task 3 live-proved the exclusive-holder case:
  a `FileShare.None` holder denied the read probe (`Locked`), release
  at +8.1 s made the +30 s probe succeed. A writer that shares reads
  while still writing would pass the Tauri probe earlier than C#’s —
  the accepted consequence of the design’s “file can be opened”
  wording, recorded here rather than silently equated.
- **Pre-retry subscriber matching.** Matching is evaluated once before
  the retry loop (binding pipeline order): a template edit removing the
  subscriber during a long locked wait does not re-gate the path; the
  authoritative assignment still happens inside `add_files` against
  the then-current graph (§Residuals A).
- **Absolutize-only normalization.** Entry keys and event-path matching
  absolutize without canonicalizing (no `\\?\` prefixes, case preserved)
  to keep `lists.rs`’s case-sensitive string matching intact. Cost:
  junction/alias spellings of the same folder can miss (§Residuals A
  via Task 1 report concern 4; notify reports paths in the watched-root
  spelling, so in practice event paths derive from our absolutized
  roots).
- **Explicit non-issues (recorded so they are not booked as gaps):**
  the **6b automation-hook snapshot-miss record skip**
  (`phase6b_snapshot_miss_records_nothing_traces_and_still_forwards`)
  belongs to Phase 6b’s finish-capture semantics, which 6d did not
  touch — do not conflate it with 6d intake (the watcher path calls
  `add_files` on a fresh graph snapshot; there is no finish-time
  capture involved). Likewise 6b’s capture/records semantics stand
  exactly as the 6b finals left them; 6d changed only how uploads
  *enter* the graph (and, via auto-start, that a session may already be
  running when they finish — the 6b claim-held ordering already covers
  that). No idempotency key is added to `add_files` (C# has none;
  dedupe lives in the consumer). The consumer’s unbounded queue matches
  C#’s `BlockingCollection` backpressure shape (sequential processing
  is the rate limiter; deliberate non-parallelization, design §7).

## Manual-check record (Task 3)

Environment: bounded GNU `tauri dev` launch driven over CDP against
isolated temp dirs under `%TEMP%\opencode\p6d-task3-manual` (`watched1`,
`watched2`, `staging/` outside both roots) and an isolated data dir
`suffix=-p6d-task3-manual` (`Documents\VidUp-p6d-task3-manual`, deleted
afterwards). Toolchain: `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`,
`winlibs-full\mingw64\bin` (restored from the pre-existing local
`winlibs.zip`; see “Fresh verification run” for the two failed-launch
records) prepended to PATH, shell-only
`RUSTFLAGS=-C link-args=-Wl,--exclude-all-symbols`.
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`;
CDP on 9223. **Port deviation:** 1420 is held by an unrelated Telegram
Drive process, so a temp `--config` override moved vite/`devUrl` to
**1430** (no repository change). Seeding was via the real IPC surface
over CDP (`__TAURI_INTERNALS__.invoke`, the same transport `api.ts`
uses): `create_account` (`p6d-fake`, `0155dcf4…`), `create_template`
(`FolderBased`, root = `watched1`), then `update_template` enabling
automation (`add_new_files_automatically=true`, `file_filter="*.mp4"`,
`deviating_folder_path=null`, `add_with_status="ReadyForUpload"`,
`start_uploading_after_add=false`). An event recorder was subscribed
through the app’s own `api.ts` (`onUploadAdded` /
`onUploadSessionStarted` / `onUploadSessionFinished`) before seeding.
All file drops below are **real filesystem operations from the shell**,
not CDP calls. Real `Documents\VidUp\settings.json` baseline
pre-launch: mtime `2026-12-11 07:02:34`, SHA-256
`53C8996A…9204B6D28` (522 bytes). Quoted values are the surviving
evidence (same pattern as prior phases; the temp driver/logs were
deleted after the check).

**Exercised live:**

- **(1) Direct intake.** `direct1.mp4` (4096 B) written into `watched1`
  at 16:15:42 JST → one upload (`fc63ba26…`, `ReadyForUpload`, template
  matched, template’s account) and one `upload:added` with that GUID at
  07:15:42.575Z. (An earlier attempt at 16:15:13 failed shell-side —
  a byte-conversion error meant the file was never written and the
  subsequent 20 s poll correctly found nothing; superseded by the
  successful write above, recorded for honesty.)
- **(2) Filter exclusion.** `notes1.txt` written into `watched1` at
  16:15:53 → poll at +9 s: still exactly 1 upload, no new event (the
  `*.mp4` subscriber filter dropped it consumer-side).
- **(3) Subfolder recursion.** `sub1/` created inside `watched1` after
  the watch was live (the folder creation itself produced no upload),
  then `sub1/nested1.mp4` written at 16:16:11.166 → one upload
  (`75a187dc…`) + `upload:added` at 07:16:11.408Z. FolderBased roots
  watch recursively, including subfolders created after startup.
- **(4) Rename-To intake.** `outside1.mp4` created in `staging/`
  (pre-move poll: 2 uploads — outside file correctly not intaked),
  moved into `watched1` as `moved1.mp4` at 16:16:30.026 → one upload
  (`a7800211…`) + `upload:added` at 07:16:30.475Z.
- **(5) Locked-file retry.** A helper pwsh process opened
  `watched1/locked1.mp4` with `FileShare.None` (exclusive): holding at
  16:17:11.771 JST (helper startup delay noted — process start was
  16:16:57.479), released at 16:17:19.848 (+8.1 s). Intake
  (`f4ba2eb5…` + `upload:added`) landed at 07:17:41.962Z — **+30.19 s
  after creation**, i.e. probe 1 denied (`Locked`), exactly one
  production 30 s interval elapsed, probe 2 succeeded after release.
  The full 30 s×10 exhaustion was deliberately not waited out. This
  live-proves the read-open probe against an exclusive holder; ordinary
  writer share-modes remain unproven (see deviations).
- **(6) Auto-start flip + resync (no restart).** `update_template` set
  `start_uploading_after_add=true` (returned template verified), then
  the template root was edited `watched1`→`watched2` (returned root
  verified). `watched2/resynced1.mp4` written at 16:18:08.725 → intake
  (`5e16ab59…`, `upload:added` 07:18:08.948Z, +223 ms) **and** a live
  session attempt: `upload:session-started` 07:18:09.042Z →
  `upload:session-finished {result:"NoDataSent", data_sent:false}`
  07:18:09.062Z; all five queued uploads ended `Failed` (fake auth —
  the seam fired, no bytes were sent). Then `watched1/oldroot1.mp4`
  written at 16:18:16.231 → poll at +6 s: still 5 uploads, no new
  event (old root unwatched). A DOM check confirmed all five intaked
  titles rendered and `notes1`/`oldroot1` absent; creating
  `watched2/justafolder/` produced no upload (folder-create drop).
- **(7) Clean exit.** OS window close (`CloseMainWindow`, 16:18:49.809)
  → `tauri-app` process exited (launcher exit code 0), no leftover
  `tauri-app`/vite processes, no listeners on 1430/9223, temp watched
  dirs and the `-p6d-task3-manual` data dir deleted, and the real
  `Documents\VidUp\settings.json` byte-identical to baseline (same
  mtime and SHA-256). Nothing started by this task remains running.
  (One pre-existing unrelated `node` pair from 14:36 predates the launch
  and was left untouched, as was the Telegram Drive process holding
  1420.)

**Not exercised live (honest gaps, all unit-/inspection-evidenced
instead):**

- Recursive-change failure branch (failed unwatch during a
  deviating↔root flip on the same folder; real Windows backend
  re-watch tolerance, Task 1 report concern 2) — fake-backend tests
  only.
- Backend error/rescan recovery (watched folder deleted/recreated
  while running; the `need_rescan`/error → resync wiring) — code path
  reviewed, no live deletion driven.
- Retry exhaustion (10×30 s = 5 min at production interval), vanished
  mid-retry, and the no-account skip (an account always existed in the
  seeded dir) — unit tests only.
- Already-running auto-start trace-and-drop under a live claim, and
  the setup-failure `watcher: None` branch — unit/inspection only.
- Create/copy resync hooks individually (update/delete pinned; the
  create/copy hooks are identical one-line calls — §Residuals A).
- Tasks 1–2 had no launches by design (fake-backend/seam tests are
  their evidence).

## Controller rulings and ⚠️ adjudications applied (Phase 6d)

Rulings (ledger): continue on `feat/tauri-phase0-spike` / PR #4, push
only at Phase 6d completion; seaglass treated as unavailable this phase
(Ember for all implementers/reviewers); **watcher resyncs on template
mutations** (deviation from C# startup-only, user-approved) and
**Rename-To counts as intake** (deviation from C# Created-only,
user-approved); entry keys/event paths use **absolutize-only**
normalization; the consumer reads **managed `AppState` via `AppHandle`**
only (never scheduler shadow copies), session start reuses the
extracted internal entry with the managed `resume_uploads` value, and
already-running auto-start attempts are **trace-and-drop** (no retry
queue). Task 1 fix-round ruling: accept `Create(File|Any)` —
overrides the brief/design literal because the Windows backend cannot
distinguish file vs folder creation (the alternative silently breaks
the primary intake path on the target platform).

⚠️ adjudications (ledger, summarized): Task 1 — 682-test claims
accepted; derivation/containment/filter/resync semantics verified
faithful; fix round closed with RED→GREEN flipped pin. Task 2 —
690-test claims accepted; pipeline order/managed-state/extraction/
resync hooks verified; fix round closed the ready-first duplicate race
with the drain-before-remove invariant and a RED→GREEN regression test
(pre-fix: 3 probes for co-emitted duplicates). Task 3 — this report’s
live claims rest on the quoted CDP/IPC/event/disk values above; the
unexercised branches are disclosed rather than smoothed over.

## Residuals rollup

### A. Final-review triage list — all Phase 6d ledger deferred minors (Tasks 1–2)

Source: `progress.md` deferred-minor lines (Task 1 ×1 line, Task 2 ×1
line), cross-checked line-by-line against the ledger for this report
and consolidated here. **2 ledger lines, 6 facets**; at `f43149f` all
were open except facet 4's exclusive-holder half (**closed by the Task
3 live pass**); the final fix wave closes facet 3 (manager-lock poison
hardening) — **5 facets remain open/carried** (1, 2, 4 (partial), 5, 6),
with facet 4 reclassified **carried-open** (see row 4). Task 3 itself
changed no code; its only ledger-relevant effect is partially closing
facet 4. The two fix rounds’ findings (Task 1 Critical, Task 2
Important) were closed by `f6abeb5`/`f43149f` and were never deferred
minors — not listed here.

| # | Ledger item | Status at HEAD |
|---|---|---|
| 1 | T1: recursive-change failure branch untested (failed-unwatch drop + retry-as-addition is by inspection; real-backend `unwatch` is fire-and-forget, channel-closed-only — contained) | Open (fake-backend tests only; Task 3 did not flip deviating↔root on one folder live) |
| 2 | T1: empty filter segments dropped (`,,`/` , `) vs C# keeping an empty-segment watcher (matches-everything on that watcher) — documented saner reading | Open (documented deviation in code; `file_filter_cases` pins the Tauri reading) |
| 3 | T1: watcher-manager mutex poison propagates via `unwrap()` (a panicking resync thread would poison subsequent calls; harden with `into_inner` recovery opportunistically) | **Closed by the final fix wave** — `lock_unpoisoned` (`watcher.rs`, mirroring `commands.rs`) at all three production sites (resync/matching/stop); pinned by `manager_lock_poison_recovers` |
| 4 | T2: production read-open write-ready probe live semantics deferred to Task 3 (whether read-open fails while a writer holds the file depends on the writer’s share mode; C# probes with `OpenWrite`) | **Carried-open (partially closed)** — exclusive-holder half **closed/live-proven by Task 3**: `FileShare.None` denied the read probe; intake at exactly +30.19 s after release-at-+8.1 s (step 5). Read-sharing-writer half **carried-open/unproven**: a writer sharing reads while still writing would pass the Tauri read probe earlier than C#’s `OpenWrite` (documented deviation, above) — divergent from C# `OpenWrite`, not closed |
| 5 | T2: pre-retry matching adjudicated acceptable (graph matching is assignment, not gate; residual: a subscriber removed during a locked retry still intakes, assigned by the then-current graph — bounded by the retry window, documented; optional post-Ready recheck) | Open (accepted by design/ruling; §Documented deviations) |
| 6 | T2: resync-hook test pins update/delete only (create/copy are identical one-line calls, by inspection) | Open (test-coverage nit; live Task 3 exercised the update hook path end-to-end, create-hook is startup-equivalent) |

For completeness, Phase 6d items that are **not** deferred minors: the
Task 1 concern that junction/alias-spelled stored roots can miss
case-sensitive matching (absolutize-only ruling, documented in
deviations; notify derives event paths from the registered roots, so
the practical exposure is low); the resync-holds-mutex blocking
`matching_subscribers` briefly (deliberate serialization, Task 1
report concern 5); the environment records (stripped canonical winlibs
tree, restored `winlibs-full` extraction, port-1430 temp override —
shell-only, nothing committed); and the crate-wide pre-existing
`cargo fmt --check` drift (Task 2 touched only its own additions).

### B. Phase 7β / Phase 8 gates (not started)

Per the 6d plan follow-up list and the parent design:

- **Phase 7β:** GitHub pre-release distribution; verification against a
  copy of real data (same-OAuth token continuity, backup before first
  write-back, rollback to the old version); **real-Google-account E2E**
  — for 6d specifically, a data-sent auto-start session (Task 3 proved
  only the fake-auth attempt: `session-started` → `NoDataSent`).
- **Phase 8:** formal distribution — NSIS installer, consent page, CI
  (including running the .NET harness), NOTICE, parity audit, GitHub
  Release.
- **Create-playlist-on-YouTube** (if adopted) remains a separate
  owner-decision item: a new feature with no C# precedent (service POST,
  DTO, command, and error-code design from scratch). No phase owns it.

### C. Phase 4/5a/5b/6a/6b/6c CARRY inheritance (pointer + deltas)

Canonical residuals remain in `PHASE4_REPORT.md` §D/§E/§F,
`PHASE5A_REPORT.md` §C/§D/§J, `PHASE5B_REPORT.md` §Residuals A + §D,
`PHASE6A_REPORT.md` §Residuals A (9 facets) + §D/§E,
`PHASE6B_REPORT.md` §Residuals A (7 facets) + §D, and
`PHASE6C_REPORT.md` §Residuals A (11 facets, 5 open) + §C. Phase 6d
deltas against that inheritance:

- **Closed by Phase 6d:** folder watching (the `PHASE6C_REPORT.md`
  §Residuals B scope / `PHASE6B_REPORT.md` §Residuals C item), including
  the pending `notify` dependency decision (adopted, 8.2.2) and the
  pending resync-policy decision (ruled: resync on template change +
  backend error/rescan). This completes the Phase 6 series (6a
  session OS, 6b automation hooks, 6c post-upload actions, 6d folder
  watching).
- **Explicitly NOT closed:** elevated `powercfg /requests` verification
  (exact human procedure in `PHASE6A_REPORT.md` §Residuals D — still
  not performed; 6d makes no sleep-inhibition claim beyond the 6a
  wiring its auto-start reuses), the About-dialog bundled-resource
  links, the 22 pin-pending image/`FirstStart` gaps, all open
  6a/6b/6c triage facets, and everything else in the 5b/6a/6b/6c lists
  — the phase diff (9 files) confirms nothing there was touched. In
  particular the **6b snapshot-miss record skip and all 6b
  capture/records semantics stand exactly as the 6b finals left them**;
  6d neither reuses nor alters that path (see the explicit non-issue
  in §Documented deviations).
- **Create-playlist-on-YouTube** remains an unimplemented **new
  feature** with no C# precedent (owner decision pending — not parity
  debt, unchanged from `PHASE6C_REPORT.md` §Residuals C).
- **MSVC release re-verify: still open.** All Phase 6d verification
  used GNU dev builds/tests (restored winlibs tree; shell-only
  `RUSTFLAGS`). No MSVC build has ever linked on this machine
  (`link.exe not found`); the MSVC release build (`tauri build`),
  size/memory re-measurement, and prior-phase runtime smokes under
  MSVC remain unverified. Owner: pre-distribution gate (Phase 7/8).
- **Screen-reader walk: still not reviewed.** No SR was available in
  any Phase 6d task; the `upload:added` refresh re-renders existing
  list content exactly like the pre-existing handlers (no new live
  region, focus, or naming surface). Owner: hardening.
- **.NET harness: still not run.** `VidUp.JsonHarness` remains
  code-complete, **never compiled or executed** (no .NET SDK in this
  environment). Bidirectional .NET↔Rust file compatibility is still
  unverified. Owner: CI gate setup / Phase 7β.
- Inherited with §C above by reference: real-Google E2E execution
  (owner beta, Phase 7β), culture-list provenance caveat, and the GNU
  linker `.rsrc` warning note (visible again in the Task 3 dev launch;
  pre-existing).

## Conclusion

Phase 6d completes folder watching: a subscriber-table watcher manager
over a single `notify` backend (C#’s gate/selection faithfully derived,
absolutize-only keys), resync on every template mutation and backend
error signal (the owner-approved deviation from C#’s startup-only
snapshot), intake mapping that accepts `Create(File|Any)` and
rename-into-folder destinations (the former forced by the Windows
backend’s kind mapping, the latter owner-approved), and a sequential
consumer (is_file → subscriber match → bounded 10×30 s write-ready
retry with a read-open probe → first-account `add_files` with
`consider_automation_dir=true` → `upload:added` emission → trace-and-drop
auto-start through the extracted session entry), stopped before the
save flush at window close. Pinned by 693 green Rust tests (666 lib;
+39 over the 6c-report baseline, each named above — including the two
fix-wave corrections: Windows `Create(Any)` intake and ready-first
duplicate collapse, plus the 2 final-fix-wave pins), 166 green draft assertions (untouched layer), a
green frontend build (2245 modules), and a bounded live Task 3 launch
that exercised every manual step end-to-end over the real filesystem
and CDP — direct/subfolder/rename/locked/resynced intakes each exactly
once with matching `upload:added` GUIDs, filter and old-root exclusion,
a live auto-start session attempt (`NoDataSent` under fake auth), and
clean exit with ports freed and real data untouched. The stated limits
are explicit: the recursive-change failure branch, backend-error
rescan recovery, retry exhaustion, and the no-account/already-running/
setup-failure branches are unit-evidenced only; the read-open probe is
live-proven for exclusive holders but not for read-sharing writers;
and the MSVC, screen-reader, .NET-harness, real-Google, and
elevated-`powercfg` gates are exactly as open as Phase 6c left them.
What remains is Phase 7β (pre-release, real-data copy verification,
real-Google E2E), Phase 8 (formal distribution), 5 open/carried Phase 6d
triage facets (§Residuals A; facet 3 closed by the final fix wave,
facet 4 carried-open — exclusive-holder half live-proven only), and the
inherited Phase 4/5a/5b/6a/6b/6c CARRY — closing the Phase 6 series.
