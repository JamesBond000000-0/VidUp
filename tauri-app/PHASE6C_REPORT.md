# Tauri Phase 6c Report — Post-Upload Actions Completed

Date: 2026-12-12
Branch: `feat/tauri-phase0-spike` (continued; PR #4 updated by push at phase end)
Base before Task 1: `499fbde` (Phase 6c design+plan docs commit)
Last Phase 6c code commit before this report: `6362bf2` (Task 3);
Task 4 report commit `552e2a3`. **Final-fix-wave update (this commit,
on top of `552e2a3`):** spawn-after-teardown sequencing fix, the
facet-8 mid-wait re-read test, two comment corrections, and the
report corrections in §Residuals A (Task 4 ledger line now included).
Scope of the original report: documentation only. No Rust, frontend,
or C# code was changed for the original report (Task 4 manual
verification + this accounting); the fix wave's code changes are
scoped in “Final fix wave” below.

This report accounts for the Phase 6c post-upload-action subsystem (OS
executor seam, session state + commands + frontend wiring, execution task:
gates, postpone loop, per-action dispatch, teardown interplay), records a
fresh verification re-run, rolls up the Task 4 manual check, and
consolidates residuals. Phase 1–6b coverage accounting is **not**
re-derived here: the 130-case reconciliation in `PHASE4_REPORT.md`, the
Phase 5a accounting in `PHASE5A_REPORT.md`, the Phase 5b accounting in
`PHASE5B_REPORT.md`, the Phase 6a accounting in `PHASE6A_REPORT.md`, and
the Phase 6b accounting in `PHASE6B_REPORT.md` (including their CARRY
inheritances) are unchanged by Phase 6c, which touched no dialog,
validation, persistence-format, or session-OS surface beyond the new
post-upload state. Phase 6c closes the post-upload-actions half of the
scope listed in `PHASE6B_REPORT.md` §Residuals B (and the FlashTaskbar
tail left open by `PHASE6A_REPORT.md` §Residuals B); folder watching
remains the next plan (§Residuals B below), as in the design §3.2.

## Executive summary

- Phase 6c Tasks 1–3 are code-complete and review-clean per the SDD ledger
  (`progress.md`). Task 4 is this report plus the bounded live wiring /
  gate-suppression / exit-cleanliness verification, which **passed** with
  the honesty limits recorded in “Manual-check record”: the FlashTaskbar
  flash itself was **not** exercised live (no data-sent session is
  obtainable with fake auth, and the taskbar is not CDP-visible), and no
  Sleep/Hibernate/Shutdown/Close action was selected or fired live, by
  design. Task 4 changed no code.
- Fresh full Rust suite for this report (GNU+MinGW procedure in
  `tauri-app/TOOLCHAIN.md`): **654 passed, 0 failed** (627 lib + 0 bin +
  18 domain_scenarios + 9 task5_events + 0 doc-tests), exit code 0.
  Schedule draft golden assertions: **166 checks passed**
  (`node --experimental-strip-types scripts/schedule-draft-assertions.mjs`,
  maintained unchanged since Phase 5b). `npm run build` green, exit 0
  (2245 modules transformed; only the pre-existing
  `INEFFECTIVE_DYNAMIC_IMPORT` warning for plugin-dialog). See “Fresh
  verification run”. Delta vs the original Task 4 run (651 = 624 lib):
  **+3 lib tests from the final fix wave** (spawn-ordering pin,
  registration-gap suppression pin, facet-8 mid-wait re-read pin);
  654 total. The progression from the Phase 6b fresh run (631) is
  attributed per task in “Phase 6c task inventory”.
- Action outcomes: None, FlashTaskbar, Close, SleepMode, Hibernate,
  Shutdown, the postpone loop, the gates, the executor seam, and teardown
  interplay are each **complete** or **complete-with-documented-deviation**
  per the table in “Per-action completion”; none is partial as
  implementation. Documented deviations (explicit, §Documented
  deviations): dispatch re-validation stronger than C# (token +
  claim-free re-check immediately before the executor call);
  FlashTaskbar is the faithful C# `Paused@100` mapping, **not** a Win32
  attention/flash API; Close is flush-then-exit; the common-tail taskbar
  reset is generation-checked; `process_exists` snapshot failure keeps
  waiting (design §4.4 ruling); the windows feature set was corrected
  against crate sources in Task 1.
- Live evidence (Task 4, bounded GNU dev launch over CDP against an
  isolated `VIDUP_FOLDER_SUFFIX` dir): the real StatusBar select drove
  `FlashTaskbar` and back to `None` with IPC readbacks of the applied
  values; the postpone checkbox drove ON with an IPC `true` readback and
  a persisted `explorer.exe` process name (read back via
  `get_initial_state`); a seeded fake-auth session finished `Failed` on
  disk with the app responsive and no post-upload execution (gate
  suppression); window close with postpone ON exited in ~171 ms with no
  leftover processes and ports free. Not exercised live: the flash
  itself, every power/Close dispatch, and an actual pending postpone
  task at exit (no data-sent session exists to create one) — all
  unit-evidenced with recording fakes instead; stated as such in the
  rollup, never upgraded.
- Residuals: all **Phase 6c ledger deferred minors** (Tasks 1–4; 5 ledger
  lines, 11 facets counting Task 4's three sub-items, of which 6 facets
  are now **closed** — Task 2's dead `session_generation` by Task 3;
  facet 1 comment alignment, facet 7 spawn-after-teardown, facet 8
  mid-wait re-read pin, and Task 4 sub-items (a) chronology and
  (c) citations by the final fix wave) are consolidated in
  §Residuals A (5 facets open). Next-plan scope (folder watcher)
  is §Residuals B. Phase 4/5a/5b/6a/6b CARRY is inherited by pointer
  with 6c deltas in §Residuals C. Gates unchanged: **MSVC release build
  still never linked**, **screen-reader walk still not reviewed**,
  **.NET JSON harness still never executed**, real-Google E2E (owner
  Phase 7β), elevated `powercfg /requests` (procedure in
  `PHASE6A_REPORT.md` §Residuals D, still not performed).

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`. One
environment note, recorded plainly: this session's canonical winlibs tree
(`C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin`, whose
`gcc.exe` driver resolves `ld.exe` from its own
`x86_64-w64-mingw32\bin` subdir) has **no `dlltool.exe`** (stripped tree;
`winlibs-restore` absent), so the Task 1 translator shim at
`%TEMP%\opencode\dlltool-shim` was prepended to PATH as well — the same
shell-only deviation Tasks 1–3 recorded. All variables are shell-only;
nothing was committed.

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\dlltool-shim;C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 627 tests
test result: ok. 627 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 627 + 0 + 18 + 9 + 0 = **654 passed**, by suite: lib 627, bin 0,
`tests/domain_scenarios.rs` 18, `tests/task5_events.rs` 9, doc-tests 0.
(The original Task 4 run recorded 651 = 624 lib + 18 + 9; the **+3 lib
delta is the final fix wave** — `phase6c_final_spawn_observable_only_after_guard_drops`,
`phase6c_final_new_session_in_registration_gap_suppresses_dispatch`,
`phase6c_final_mid_wait_action_reread_executes_new_action`.)
Against the Phase 6b fresh run (631 = 604 lib + 18 + 9), the +23 is fully
attributed per task in the inventory below (4 + 4 + 12 + 3 new lib
tests). Task 4 itself changed no code and no test count. Fix-wave run
note (honest flake disclosure): the first full-suite attempt failed one
unrelated timing-sensitive test
(`youtube::upload::tests::send_cancel_during_throttle_wait_stopped_no_further_requests`,
“cancelled throttle wait must return promptly: Elapsed(())”); it passed
isolation and the full re-run above passed 654/654. The fix wave touches
no `youtube/upload` code.

Frontend (from `tauri-app/`): the draft assertions script
(`node --experimental-strip-types scripts/schedule-draft-assertions.mjs`)
→ **166 checks passed** (unchanged since Phase 5b; Phase 6c touched no
schedule-draft logic). `npm run build` (`tsc && vite build`) → **exit 0**,
2245 modules transformed. Only warning: the pre-existing
`INEFFECTIVE_DYNAMIC_IMPORT` notice for `@tauri-apps/plugin-dialog`
(dynamic import in `App.tsx`, static in `PathField.tsx`). There is still
no frontend test framework (documented tradeoff inherited from Phase 4):
frontend verification is `tsc`/build, the node-executed draft assertions
for the untouched draft layer, Rust command/domain tests where the
backend changed (Tasks 1–3), and the recorded manual/CDP checks rolled
up below.

## Phase 6c task inventory (all numbers trace to task reports / ledger)

Commit SHAs below were verified against `git log` for this report
(`499fbde..6362bf2` plus Task 4); they match the controller’s list.

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `5d857d0` | OS executor seam: `PostUploadOsExecutor` trait + production `OsPostUploadExecutor` (Powrprof suspend, privilege+`ExitWindowsEx` shutdown with RAII token, ToolHelp `process_exists`), pure name helpers, windows features in `Cargo.toml` (all `os_windows.rs`) | 608 lib + 18 + 9 = 635 (+4 new `os_windows` tests) |
| 2 | `513fb47` | Session state + commands + frontend wiring: `PostUploadAction` DTO, 4 `AppState` fields, `set_post_upload_action` / `set_postpone_post_upload_action` (toggle-off cancels pending), StatusBar handlers with server-truth revert | 612 lib + 18 + 9 = 639 (+4 new `phase6c_task2_` tests) |
| 3 | `6362bf2` | Execution task: claim-held registration gate + detached spawn, postpone loop (5-min poll, cancellable), dispatch re-validation, per-action dispatch (Close flush→exit, FlashTaskbar `Paused@100` + tail), generation-checked cleanup — all in `commands.rs` | 624 lib + 18 + 9 = **651** (+12 new `phase6c_task3_` tests) |
| 4 | this report | Live wiring/gate/exit verification and `PHASE6C_REPORT.md` | Task 4 fresh run: 651 passed, 166 assertions; no code change in Task 4 |
| Final fix wave | this commit (on `552e2a3`) | Spawn-after-teardown sequencing (stash hand-off, spawn after sleep/taskbar guard drops), facet-8 mid-wait re-read pin, `lib.rs`/`os_windows.rs` comment corrections, report corrections (Task 4 ledger line, chronology, citations) | fresh run above: **654 passed** (627 lib), 166 assertions; +3 lib tests vs Task 4 |

Lib progression check: 604 (Phase 6b) + 4 (Task 1) + 4 (Task 2) + 12
(Task 3) = 624; + 3 (final fix wave) = **627** ✓.

## Scope delivered

### Command registry delta (41 → 43 commands)

Phase 6c adds **two commands** and removes none: `set_post_upload_action`
and `set_postpone_post_upload_action` (`lib.rs` `generate_handler!`),
both returning the applied server value. Verified by reading/counting
the handler list for this report: **43 entries**. No new dependencies
(windows-crate *features* only — `Win32_Security`,
`Win32_System_Threading`, `Win32_System_Shutdown`,
`Win32_System_Diagnostics_ToolHelp`; see deviation below); `unsafe`
remains confined to `os_windows.rs`; the runner engine
(`youtube/queue.rs`) is untouched. Session state is **not** persisted
(C# parity): only the pre-existing process-name setting persists, via
the existing settings path.

### Files touched by the phase (Tasks 1–3)

`499fbde..6362bf2` (8 files): Rust — `os_windows.rs` (trait, production
executor + non-Windows stub, `TokenHandle` RAII, 2 pure helpers, 4
tests), `Cargo.toml` (windows features line), `dto.rs`
(`PostUploadAction` enum), `lib.rs` (4 `AppState` fields, both
construction sites, 2 command registrations), `commands.rs` (2 commands
+ impls, execution section: state-access trait + managed impl,
registration/launch, detached task, postpone loop, dispatch, new-start
cancellation; 16 new tests). Frontend — `api.ts` (2 invoke wrappers),
`App.tsx` (2 handlers, server-truth refs, request counters), `types.ts`
(doc comment only). `StatusBar.tsx` and C#: untouched.

## Final fix wave (post-final-review, on `552e2a3`)

Scoped to item 1 (Important) + item 2 (report corrections) + the three
opportunistic items of the final review; every other deferred item is
unchanged CARRY.

- **Spawn-after-teardown sequencing (`commands.rs`).** Registration
  stays claim-held inside the session-end hook (slot insert + token
  generation unchanged), but the pending action is now handed to the
  `start_uploads` spawn frame through a shared stash
  (`PendingPostUploadStash` at `commands.rs:5254`, captured by both the
  hook — registration call at `commands.rs:5520` — and the frame).
  After `run_upload_session_with(...).await` returns (its claim guard
  has dropped), the frame calls
  `spawn_pending_post_upload_after_teardown` (`commands.rs:5311-5324`,
  invoked at `commands.rs:5552-5565`), which explicitly
  `drop(sleep_inhibition)` then `drop(taskbar_guard)` and only then
  takes the pending action out of the stash and spawns the detached
  task. Gap safety: a new session starting between claim release and
  spawn acquires the claim (claim-holder-only cancel), bumps the
  generation, and cancels the slot token, so the spawned task
  dispatch-suppresses on token/claim and tail-reset-suppresses on
  generation; a panic-unwinding frame drops the stash unspawned
  (fail-safe, no action). Pinned by
  `phase6c_final_spawn_observable_only_after_guard_drops` (RED-proven
  against the pre-fix order) and
  `phase6c_final_new_session_in_registration_gap_suppresses_dispatch`.
- **Facet-8 pin:** `phase6c_final_mid_wait_action_reread_executes_new_action`
  flips the selection (SleepMode → Hibernate) after the first
  exists-check during the postpone wait and asserts the re-read action
  (`suspend:true`) executes.
- **Comment corrections (behavior unchanged):** `lib.rs:91-93`
  `session_generation` doc (now bumped/compared by the command layer)
  and `os_windows.rs:271-276` `strip_one_extension` doc (leading-dot
  deviation from .NET stated explicitly).
- **Report corrections:** manual-check chronology (§Manual-check (a)/(b)),
  gates-row launch citation (`commands.rs:5520` post-fix; pre-fix line
  was `:5457`), facet-4 dual `lib.rs` production-site citation
  (`:234-235` and `:263-264`), Task 4 ledger line added to
  §Residuals A, and the +3-test totals delta named above.

## Per-action completion

Method, as in `PHASE6B_REPORT.md`: an action counts complete only where
the named tests and/or the recorded manual check exercise the operation
and outcome cited. “Code-inspected / unit-evidenced only” claims are
stated as such, never upgraded. Every test name below was grep-verified
against the current source for this report. **No real suspend, shutdown,
or app-exit was invoked by any automated test or by the Task 4 manual
check** — the recording fake executor is the only executor any test
drives, and the live check selected only `FlashTaskbar`/`None`.

| Action / piece | C# source | Tauri implementation (files) | Evidence | Parity status |
|---|---|---|---|---|
| **None** | `MainWindowViewModel.cs:816` gate term `postUploadActionInternal != None`; `:855` post-wait re-check | `commands.rs:5068-5070` registration returns `None` before any slot/token work; dispatch re-read also excludes `None` (`:5161`). Default everywhere: DTO/UI/`AppState` all start `None` | Tests: `phase6c_task3_gate_suppresses_none_action_no_data_and_stopped`; Task 2 defaults/round-trip test (all six actions). Manual (Task 4): initial select `None`; UI back to `None` read back as `None` both in the DOM and via IPC setter return | **Complete** — `None` never registers, spawns, or dispatches |
| **FlashTaskbar** | `MainWindowViewModel.cs:882-885` → `notifyTaskbarItemInfo` (taskbar `Paused` state; reset by the common 10 s tail `:940-945`) | `commands.rs:5194-5200`: capture generation, then `Paused@100` via the 6a `set_taskbar_progress` helper; common tail (`:5204-5210`, production 10 s) resets to `None` only if the generation still matches the flash-capture | Tests (recording taskbar seam): `phase6c_task3_flash_taskbar_sets_paused_and_resets_after_tail` (`[Paused@Some(100), None@None]`), `phase6c_task3_flash_taskbar_skips_tail_reset_when_generation_changed`. Manual (Task 4): **not exercised live** — the gate-blocked session (below) never reached dispatch, and the taskbar bar is not CDP-visible in any case | **Complete-with-documented-deviation** — faithful `Paused@100` mapping, not an attention API; generation-checked reset; live flash unobserved (rollup) |
| **Close** | `MainWindowViewModel.cs:886-889` dispatcher-invoked `Application.Current.Shutdown()` | `commands.rs:5189-5193`: `(flush_pending_saves)(); (exit_app)();` — production flush resolves the managed state and calls the existing `crate::flush_pending_saves`, exit is `AppHandle::exit(0)` (`:5226-5232`); dispatched `Close` skips the common tail | Test: `phase6c_task3_close_flushes_before_exit_in_order` (recorded order exactly `["flush", "exit"]`, no tail taskbar calls). Manual: **never selected or fired live** (by design — the driver only ever selected `FlashTaskbar`/`None`) | **Complete-with-documented-deviation** — flush-then-exit ordering (below); C#'s window-close flush (`Close()` `:1108-1111`) is the same existing helper, so no new save path was introduced |
| **SleepMode** | `MainWindowViewModel.cs:861-869` → `SuspendStateHelper.SetSuspendState(false, false, false)`, false → tracer with `GetLastWin32Error` | Seam dispatch `commands.rs:5168-5174` → `os_windows.rs:325-344` production `SetSuspendState(hibernate=false, false, false)`; false captures `GetLastError` immediately into the `Err`, traced by the caller only | Tests (fake only): `phase6c_task3_postpone_waits_for_process_then_executes` (scripted exists→exists→gone, then `suspend:false` recorded), `phase6c_task3_executor_error_is_traced_and_execution_continues`. Manual: never fired (fake-auth session cannot dispatch; power actions never selected) | **Complete** — flags and failure semantics are C# parity; real call reachable only from production dispatch behind the gate + re-validation |
| **Hibernate** | `MainWindowViewModel.cs:870-877` → `SetSuspendState(true, false, false)` | Same seam, `hibernate=true` (`commands.rs:5175-5181`, `os_windows.rs:325-344`) | Test: `phase6c_task3_hibernate_and_shutdown_dispatch_to_executor` (pins `suspend:true`). Manual: never fired, same as SleepMode | **Complete** — as SleepMode |
| **Shutdown** | `MainWindowViewModel.cs:878-881` → `ShutDownHelper.ExitWin(ShutDown, MajorOther\|MinorOther)` (BUG-31 hardened, `ShutDownHelper.cs`) | Same seam, `commands.rs:5182-5188` → `os_windows.rs:346-422`: `OpenProcessToken` → `LookupPrivilegeValueW(SeShutdownPrivilege)` → `AdjustTokenPrivileges` **plus immediate `GetLastError()==0` partial-assignment gate** → `ExitWindowsEx(EWX_SHUTDOWN, 0)`, no `EWX_FORCE`; token held by RAII `TokenHandle` closed on every path | Test: `phase6c_task3_hibernate_and_shutdown_dispatch_to_executor` (fake records `shutdown`). Manual: never fired, same as SleepMode | **Complete** — privilege sequence, flags, and reason transcribed exactly; failure is `Err`→trace-only, never mistaken for success |
| **Postpone loop** | `MainWindowViewModel.cs:820-849`: toggle + non-blank setting gate, `GetFileNameWithoutExtension` (`:824`), `GetProcessesByName` poll with `Task.Delay(300000, token)` (`:835`), cancellation returns with **no tail** (`:837-841`); action re-read after the wait (`:852`) | `commands.rs:5102-5129` `wait_out_postponed_process`: toggle + setting read **once** at loop start (neither re-read inside — C# parity), blank (`None`/whitespace) skips entirely, `strip_process_name` once, then `process_exists` → cancellable `sleep(poll)`; production poll 300 s (`:4907`), tests inject ms. Cancellation ⇒ silent exit: no dispatch, no tail, slot cleanup only | Tests: `…_postpone_waits_for_process_then_executes` (asserts stripped `PlayerOne` polled 3×), `…_postpone_skipped_when_process_setting_blank`, `…_cancel_during_postpone_wait_aborts_without_execution` (no dispatch, no taskbar calls). Manual (Task 4): toggle+name seeded live (below) but **no pending task ever existed** (gate), so the loop itself was not live-exercised. Action re-read during wait: implemented (`:5160`) and pinned by the final fix wave (`phase6c_final_mid_wait_action_reread_executes_new_action`: flip after first exists-check, `suspend:true` executes) | **Complete-with-documented-deviation** — snapshot-failure keeps waiting (below) |
| **Gates** | Entry gate `MainWindowViewModel.cs:816` (`!= None && DataSent && !UploadStopped && Idle`); single-task lock+CTS guard `:788-803`; post-loop `Idle` re-check `:855`; new-session cancel `:764` | Registration gate `commands.rs:5061-5081` (`DataSent && !stopped && action != None` **and** pending slot free), invoked from the session-end callback **after** final automation hooks and **before** the claim guard drops (current launch call site `commands.rs:5520`; pre-fix line `:5457`). The pending action is stashed (`PendingPostUploadStash`, `commands.rs:5254`) and spawned by the frame only after explicit sleep/taskbar guard drops (`commands.rs:5319-5323`, call at `:5552-5565`). New start cancels pending only **after** acquiring its own claim (`:5333-5341`, first statement of the start closure). Dispatch re-validation (`:5160-5163`): live action re-read + `!token.is_cancelled()` + claim-free | Tests: `…_gate_suppresses_none_action_no_data_and_stopped`, `…_claim_held_at_dispatch_suppresses_execution`, `…_double_launch_suppressed_while_slot_occupied`, `…_new_session_start_bumps_generation_and_cancels_pending`, `phase6c_final_spawn_observable_only_after_guard_drops`, `phase6c_final_new_session_in_registration_gap_suppresses_dispatch`; Task 2 toggle-off tests. Manual (Task 4): gate suppression exercised live (below) | **Complete-with-documented-deviation** — dispatch re-validation is stronger than C# (below); spawn-after-teardown sequencing (below) |
| **Executor seam** | Direct P/Invoke helpers (`SuspendStateHelper.cs`, `ShutDownHelper.cs`) + `Process.GetProcessesByName` | `os_windows.rs:248-262` `PostUploadOsExecutor` trait (`suspend`/`shutdown`/`process_exists`, object-safe); production `OsPostUploadExecutor` (`:324-474`) + documented non-Windows stub (`:477-494`); pure helpers `strip_process_name` (`:289`) / `process_name_matches` (`:300`, exe-side strip only, ASCII-case-insensitive). Production state reads always re-resolve the managed `AppState` via `AppHandle` (`commands.rs:4998-5044`) — never a shadow copy | Tests: `strip_process_name_takes_basename_and_strips_one_extension`, `process_name_matches_strips_exe_extension_and_ignores_case`, `executor_trait_is_object_safe_and_methods_exist_without_calling_them` (compile-time only, never calls suspend/shutdown), `process_exists_finds_current_test_exe_and_not_a_nonsense_name` (read-only live ToolHelp smoke). Manual: none by design (no real call may be made) | **Complete-with-documented-deviation** — ToolHelp vs `GetProcessesByName` with the §4.4 snapshot-failure ruling; leading-dot naming divergence stated in the corrected comment (`os_windows.rs:271-276`, behavior unchanged) |
| **Teardown interplay** | New-session cancel `MainWindowViewModel.cs:764`; postpone-OFF cancel `:373-384` setter; window `Close()` flush `:1108-1111` | New-start cancel + generation bump (`commands.rs:5333-5341`); postpone-OFF takes+cancel token after lock release (`set_postpone_post_upload_action_impl`, Task 2), ON resumes nothing; `CloseRequested` (`lib.rs:277-286`) cancels the 6a timer then flushes saves and does **not** await the detached PUA task — it dies with the process (design §7). The detached spawn itself now happens only after the session frame's sleep-inhibition and taskbar guards drop (`commands.rs:5319-5323`) | Tests: `…_new_session_start_bumps_generation_and_cancels_pending`, `phase6c_final_spawn_observable_only_after_guard_drops`, `phase6c_final_new_session_in_registration_gap_suppresses_dispatch`, Task 2 `phase6c_task2_postpone_off_cancels_pending_token_and_clears_slot` / `…_postpone_on_leaves_pending_token_untouched`. Manual (Task 4): exit with postpone ON + long-lived name measured live (below); an actual pending task at exit is code-inspected only | **Complete** — cancel points are C# parity; exit-time non-await is documented in the design |

### Documented deviations (explicit)

- **Dispatch re-validation stronger than C#.** C# re-checks action +
  `Idle` after the postpone loop (`:852-855`). Tauri additionally
  requires the registration token to be uncancelled **and** the session
  claim to be free immediately before the executor call (`:5161-5163`).
  Generation is deliberately *not* a dispatch gate (a new start always
  cancels the token; claim-free is the belt-and-suspenders `Idle`
  equivalent). The residual check-to-act window (a session starting
  between the check and the call) is the same window C# has and is
  accepted by design §4.1.
- **Deferred detached spawn (final fix wave).** Registration remains
  claim-held, but the detached task is spawned by the session frame
  only after the claim guard, sleep-inhibition handle, and taskbar
  guard have all dropped (`commands.rs:5319-5323`). The registration→
  spawn gap is safe by the existing new-start machinery (claim-holder
  cancel + generation bump + token/claim re-validation). Session-frame
  panic before the spawn loses the action (fail-safe).
- **FlashTaskbar is `Paused@100`, not an attention API.** The dispatch
  sets the taskbar progress state to `Paused` at 100 via the 6a
  `set_progress_bar` shape — the exact mapping of C#'s
  `notifyTaskbarItemInfo` under the Phase 6a ruling. No Win32
  flash/attention API (`FlashWindowEx` etc.) is used anywhere.
- **Close is flush-then-exit.** Before exiting, pending debounced saves
  are flushed through the existing `flush_pending_saves` helper, then
  `exit(0)` runs; the 10 s tail is skipped for a dispatched `Close`
  (C# `:940` comment parity: the app is exiting). Order is unit-pinned
  (`["flush", "exit"]`).
- **Generation-checked tail reset.** After the common 10 s tail, the
  taskbar reset to `None` runs only if the session generation still
  equals the generation captured at flash-set time (FlashTaskbar) or at
  registration (other actions) — a stale task can never hide a new
  session's progress. C# resets unconditionally; the guard is a Tauri
  addition, unit-pinned both ways.
- **Common 10 s tail scope.** The plain uncancellable tail runs after
  every non-cancelled, non-`Close` dispatch path (including
  dispatch-suppressed outcomes), mirroring C# `:940-945`; cancellation
  *during* the postpone wait exits with no tail (C# `:837-841` parity).
  Gate failure at registration spawns nothing at all — no slot hold, no
  tail — where C# would still run its unconditional tail reset; the
  observable difference is nil (the 6a guard has already reset the
  bar) and the registration-side gate is the design §4.1 ruling.
- **`process_exists` snapshot failure keeps waiting.** ToolHelp
  snapshot failure returns `true` (process treated as present) with the
  bool ambiguity documented in code — design §4.4 ruling: never
  premature-execute on an enumeration failure. Cost accepted: persistent
  API failure postpones indefinitely (user can toggle off or start a
  session to cancel).
- **Windows feature correction (Task 1).** The design/brief listed
  `Win32_UI_WindowsAndMessaging` for `ExitWindowsEx`; verified against
  windows 0.62.2 crate sources, `ExitWindowsEx` is gated by
  `Win32_System_Shutdown` and ToolHelp by
  `Win32_System_Diagnostics_ToolHelp`. The four actually-required
  features were added instead (same crate, no new dependency);
  `Win32_UI_WindowsAndMessaging` omitted as unused.
- **Explicit non-issue (recorded so it is not booked as a gap or
  confused with Phase 6c):** the pre-stamp `Err` re-arm at
  attempt-end + 12 h is the **Phase 6a auto-playlist timer's** behavior
  (`PHASE6A_REPORT.md` deviations), not anything in post-upload actions.
  Phase 6c has no re-arm concept: a suppressed, cancelled, or finished
  pending task simply ends and clears its slot.
- **Explicit non-issues:** executor failures are tracer-only and
  execution continues to tail+cleanup (C# parity, unit-pinned);
  postpone ON never resumes a cancelled task (C# parity — Task 2
  test-pinned); the postpone toggle/process-name are read once at loop
  start and not re-read inside (C# parity); session state is never
  persisted (C# parity).

## Manual-check record (Task 4)

Environment: bounded GNU `tauri dev` launch driven over CDP against an
isolated `VIDUP_FOLDER_SUFFIX=-p6c-task4-manual` data dir under Documents
(`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`, canonical winlibs bin +
`%TEMP%\opencode\dlltool-shim` prepended — canonical tree lacks
`dlltool.exe` this session, same deviation as Tasks 1–3 — shell-only
`RUSTFLAGS`, `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`).
**No port deviation this time:** port 1420 was free, so the stock
`devUrl` was used (no temp config override, no repository change). The CDP
driver (temp-only script, deleted afterwards) drove the real StatusBar
controls and the real IPC surface (`__TAURI_INTERNALS__.invoke`, the same
transport `api.ts` uses). Real `Documents\VidUp\settings.json` (OneDrive
Documents) baseline recorded pre-launch: mtime
`2026-12-11T07:02:34.345+09:00`, SHA-256
`53C8996A…9204B6D28`. **Safety discipline:** the driver only ever
selected `FlashTaskbar` and `None` in the action select; `Close`/
`SleepMode`/`Hibernate`/`Shutdown` were never selected, and no session
was attempted with any of them selected. Quoted values below are the
surviving evidence (same pattern as prior phases).

**Exercised live:**

- **(a) Wiring round-trip.** Initial DOM state: select `None`, postpone
  unchecked, all six options present. UI-drive (native setter + events)
  of `#post-upload-action` to `FlashTaskbar` → DOM value stayed
  `FlashTaskbar`; IPC `set_post_upload_action {action:"FlashTaskbar"}`
  returned `"FlashTaskbar"` (the setter returns the applied value —
  there is no getter command; the DOM select thereafter reflects
  server-applied state). Real checkbox click on “Postpone PUA on
  process” → checked `true`; IPC `set_postpone_post_upload_action
  {enabled:true}` returned `true`. Process-name field set via UI to
  `explorer.exe` → after the 500 ms debounce persist, `get_initial_state`
  read back `postpone_post_upload_action_process_name: "explorer.exe"`.
  At the end of (a) the select was UI-driven back to `None`
  (DOM `None`, IPC return `"None"`), with postpone left ON.
  **Chronology correction (final fix wave):** (b)'s session is
  recorded as running with `FlashTaskbar` selected, so
  `FlashTaskbar` must have been **re-selected between (a)'s
  return-to-`None` and (b)'s `start_uploads`**; that re-selection
  step itself was not quoted in the surviving record (the temp
  driver script was deleted after the check), so the ordering is
  stated as inferred from (b)'s recorded selected value, not as
  directly quoted evidence. The earlier wording (“returned to
  `None` before any further session attempt”, then (b) “with
  `FlashTaskbar` selected” and no re-selection step) was
  contradictory and is withdrawn.
- **(b) Gate suppression honesty.** With `FlashTaskbar` selected
  (re-selected per the chronology correction above), postpone ON,
  and name `explorer.exe`: seeded via IPC `create_account`
  + `create_template` (`FolderBased`, root = temp videos dir) +
  `add_files` (dummy 49-byte `.mp4`), then `start_uploads` →
  `{accepted: true}`. Auth fails (no signed-in account), so no data is
  sent: the upload's on-disk status in the temp data dir is `Failed`,
  the app settled to idle, stayed responsive (`1+1 → 2` evaluate), and
  recorded zero CDP console/exception errors. **No post-upload execution
  occurred** — consistent with the code path (registration requires
  `DataSent`; a `NothingDone`/`NoDataSent` finish registers nothing and
  spawns nothing). The FlashTaskbar flash itself was **not observed**:
  it never dispatched (gate), and the taskbar bar is not visible via CDP
  in any case. Recorded as NOT exercised live; dispatch evidence is the
  fake-seam unit tests. No attempt was made to fake a data-sent session
  by tampering with runner internals.
- **(c) Exit cleanliness.** With postpone ON, name `explorer.exe`, and
  action already returned to `None`, the window was closed via the OS
  close path (`CloseMainWindow`): the `tauri-app` process exited in
  **171 ms**. Afterwards: no leftover `tauri-app`/vite processes, no
  listeners on 1420/1422/9223, the launcher process exited on its own,
  the temp suffix dir (`VidUp-p6c-task4-manual`) was deleted, the temp
  driver dir was deleted, and the real `Documents\VidUp\settings.json`
  is byte-identical to baseline (same mtime and SHA-256). **Honest
  limit:** no *pending* post-upload task existed at close (creating one
  needs a data-sent session, unavailable here), so “a pending postpone
  does not block exit” is live-evidenced only for toggle+name state; the
  pending-task case is code-inspected (the detached task is never
  awaited by `CloseRequested`, `lib.rs:277-286` — process exit reclaims
  it, design §7).

**Not exercised live (honest gaps, all unit-evidenced instead):**

- FlashTaskbar `Paused@100` display and its 10 s tail reset — gate never
  passed and the bar is not CDP-visible; pinned by the two
  `phase6c_task3_flash_taskbar_*` tests. (The former TaskbarResetGuard
  drop race, §Residuals A facet 7, was closed by the final fix wave's
  spawn-after-teardown sequencing — unit-pinned, still not live-observed.)
- Sleep/Hibernate/Shutdown dispatch and Close flush→exit — never
  selected or fired live by design; pinned by recording-fake tests.
- Postpone loop timing (5-min poll, mid-wait cancel, action re-read
  during wait) — no pending task could be created live; pinned by the
  three postpone tests and, since the final fix wave, the mid-wait
  action re-read (`phase6c_final_mid_wait_action_reread_executes_new_action`).
- Claim-held dispatch suppression and double-launch suppression —
  unit-pinned only (no live interleaving driven).
- Tasks 1–3 had no launches by design (fake-executor tests are their
  evidence; no real OS call may be made).

## Controller rulings and ⚠️ adjudications applied (Phase 6c)

Rulings (ledger): continue on `feat/tauri-phase0-spike` / PR #4, push
only at Phase 6c completion; seaglass treated as unavailable this phase
(Ember for seam/execution/report implementers, subq for state/wiring,
reviewers Ember); **pending-slot registration inside
`run_upload_session_with` before claim-guard drop, new-start cancels
only after acquiring its own claim, dispatch re-validates immediately
before the executor call**; **`process_exists` snapshot failure returns
true** (keep waiting, never premature-execute).

⚠️ adjudications (ledger, summarized): Task 1 — 635-test/fake-seam claims
accepted; shutdown privilege sequence, token RAII, and feature minimality
review-verified; the feature-list correction and shell-only dlltool shim
accepted as recorded. Task 2 — 639-test claims accepted; serde parity vs
the frontend union machine-pinned; toggle-off cancel semantics exact; no
executor reachable from the new commands. Task 3 — 651-test claims
accepted; claim-held registration, dispatch re-validation, Close
flush-order, and generation-checked tail all fake-pinned; the common
10 s tail interpretation adjudicated C#-faithful. Task 4 — this report's
live claims rest on the quoted CDP/IPC/disk values above; the
unobserved flash and the inspected-only pending-at-exit case are
disclosed rather than smoothed over. Final fix wave (post-final-review,
“Ready to merge: With fixes”, no Critical): facet 7 sequencing closed
with the stash hand-off + spawn-after-teardown order, facet 8 pinned,
facet 1 + `lib.rs` comments corrected, Task 4 report items (a)/(c)
corrected — all other deferreds CARRY unchanged.

## Residuals rollup

### A. Final-review triage list — all Phase 6c ledger deferred minors (Tasks 1–4)

Source: `progress.md` deferred-minor lines (Task 1 ×1 line, Task 2 ×1
line, Task 3 ×2 lines, Task 4 ×1 line), cross-checked line-by-line
against the ledger for this report and consolidated by the final fix
wave. **5 ledger lines, 11 facets** (Task 4's line counts as its three
sub-items (a)/(b)/(c)); closed: facet 5 by Task 3, facets 1, 7, 8 and
Task 4 sub-items (a) and (c) by the final fix wave — **6 closed,
5 facets remain open** (facets 2, 3, 4, 6, and Task 4 sub-item (b)).

| # | Ledger item | Status at HEAD |
|---|---|---|
| 1 | T1: `strip_one_extension` leading-dot-only names diverge from .NET `GetFileNameWithoutExtension` (`.exe` → `""` in .NET vs kept here); the doc comment claims exact parity inaccurately | **Closed by final fix wave (comment alignment)** — `os_windows.rs:271-276` now states the deliberate leading-dot deviation; behavior unchanged |
| 2 | T1: `Process32First`/`Next` non-termination errors conflated with end-of-list → `false` (near-unreachable; snapshot-creation failure already maps to keep-waiting `true`) | Open (theoretical; bounded by ToolHelp behavior) |
| 3 | T2: defaults duplicated frontend/server with no shared source (`App.tsx` `"None"`/`false` vs `lib.rs` initializers) — a future frontend-default change must be mirrored by hand | Open |
| 4 | T2: defaults test pins the `test_state` helper, not the production `lib.rs` initializers (all currently `None`/`false`; production sites at `lib.rs:234-235` and `lib.rs:263-264`, both read-verified) | Open (test-honesty gap; values currently agree; citation corrected by final fix wave) |
| 5 | T2: `session_generation` dead until Task 3 (plan-mandated at the time) | **Closed by Task 3** — captured at registration (`commands.rs:5076-5078`), bumped at new-session start (`:5334-5336`), compared in tail reset and slot cleanup; stale `lib.rs` doc corrected by final fix wave (`lib.rs:91-93`) |
| 6 | T2: frontend revert stale-reply edge (rapid double-change where the latest request fails reverts to the older server-ref; toast shown; resyncs on next change) | Open (cosmetic/self-healing) |
| 7 | T3: detached spawn precedes session-frame teardown — the 6a `TaskbarResetGuard` drop can clobber a just-set FlashTaskbar `Paused` (or, safe-side, dispatch before claim drop suppresses the action entirely); tiny windows, bounded to lost flash / suppressed action. Suggested fix recorded in the ledger: hand the pending task back via a shared slot captured by the spawn frame and spawn detached *after* explicit guard drop (new-start safety preserved by token cancel + generation + claim recheck) | **Closed by final fix wave** — stash hand-off (`commands.rs:5254`), claim-held registration (`:5520`), spawn after explicit sleep/taskbar drops (`:5319-5323`, call `:5552-5565`); pinned by `phase6c_final_spawn_observable_only_after_guard_drops` (RED-proven) + `phase6c_final_new_session_in_registration_gap_suppresses_dispatch` |
| 8 | T3: action re-read during the postpone wait is implemented (`commands.rs:5160`, C# `:852` parity) but unpinned by test (constant-action tests only) | **Closed by final fix wave** — `phase6c_final_mid_wait_action_reread_executes_new_action` flips the selection after the first exists-check and asserts the re-read action executes |
| 9 | T4-(a): manual-check chronology ambiguous in report ((a) return-to-`None` then (b) “With FlashTaskbar selected” without re-selection step stated) | **Closed by final fix wave (report correction)** — §Manual-check (a)/(b) now states the inferred FlashTaskbar re-selection between (a) and (b)'s session and downgrades its provenance (step not quoted in the surviving record; temp driver deleted); contradictory wording withdrawn |
| 10 | T4-(b): real-settings baseline SHA-256 truncated + temp driver evidence deleted (inherent provenance limit, disclosed) | Open (inherent; Phase 7β evidence procedure should retain full hashes + driver log) |
| 11 | T4-(c): citation nits (launch call site `:4756`-era → current `:5457` pre-fix; facet 4 should cite both production `AppState` constructions `lib.rs:234-235` + `:263-264`) | **Closed by final fix wave (report correction)** — gates row now cites the current post-fix launch call site `commands.rs:5520` (pre-fix `:5457` verified before the fix shifted lines); facet 4 cites both `lib.rs:234-235` and `lib.rs:263-264` |

For completeness, Phase 6c items that are **not** deferred minors: the
residual check-to-act race at dispatch and the cancelled-after-check
tail behavior (Task 3 report concerns 3–4, accepted by design §4.1 /
C# `:940-945` mirroring); the Task 1 windows-feature correction and
shell-only dlltool shim (environment/deviation record, above); the
pre-existing repo-wide `cargo fmt --check` drift (Task 2/3 touched only
their own additions).

### B. Next plan — folder watching (not started)

Per the 6c plan follow-up list and `PHASE6B_REPORT.md` §Residuals C
(renumbered from 6c there): introduce the `notify` crate (would be the
first dependency added since the Phase 0 scaffold — explicit decision),
a sequential consumer with retry, the pending resync-policy ruling (what
happens when template settings change while watching — debounced re-scan
vs per-template watcher rebuild, must be ruled before implementation),
and the internal `add_files` path that calls
`consider_automation_dir=true`. Teardown order will need the matching
C# `Close()` shape (stop watchers before cancelling the consumer,
`MainWindowViewModel.cs:1113-1119`) added beside the existing
cancel+flush in `CloseRequested`. 6c added no watcher code and no
dependency.

### C. Phase 4/5a/5b/6a/6b CARRY inheritance (pointer + deltas)

Canonical residuals remain in `PHASE4_REPORT.md` §D/§E/§F,
`PHASE5A_REPORT.md` §C/§D/§J, `PHASE5B_REPORT.md` §Residuals A + §D,
`PHASE6A_REPORT.md` §Residuals A (9 facets) + §D/§E, and
`PHASE6B_REPORT.md` §Residuals A (7 facets) + §D. Phase 6c deltas
against that inheritance:

- **Closed by Phase 6c:** post-upload-action execution (the
  `PHASE6B_REPORT.md` §Residuals B scope / `PHASE6A_REPORT.md`
  §Residuals B+§E PUA item), including the FlashTaskbar `Paused` tail
  the 6a report deferred. Session state that 6b/6c planning assumed
  (“data-side receivers already exist”) is now also wired server-side
  (commands + `AppState`), not just persisted settings.
- **Explicitly NOT closed:** elevated `powercfg /requests` verification
  (exact human procedure in `PHASE6A_REPORT.md` §Residuals D — still
  not performed; 6c makes no sleep-inhibition claim, and its own
  suspend/shutdown calls were never fired live), the visual-taskbar
  human gate (6a §Residuals A facet 1 — the FlashTaskbar bar likewise
  remains visually unobserved), the About-dialog bundled-resource
  links, the 22 pin-pending image/`FirstStart` gaps, all open 6a/6b
  triage facets, and everything else in the 5b/6a/6b lists — the phase
  diff (8 files) confirms nothing there was touched.
- **Create-playlist-on-YouTube** remains an unimplemented **new
  feature** with no C# precedent (owner decision pending — not parity
  debt, unchanged from `PHASE6B_REPORT.md` §Residuals D). No phase owns
  it.
- **MSVC release re-verify: still open.** All Phase 6c verification used
  GNU dev builds/tests (canonical winlibs tree; dlltool shim
  shell-only). No MSVC build has ever linked on this machine
  (`link.exe not found`); the MSVC release build (`tauri build`),
  size/memory re-measurement, and prior-phase runtime smokes under MSVC
  remain unverified. Owner: pre-distribution gate (Phase 7/8).
- **Screen-reader walk: still not reviewed.** No SR was available in
  any Phase 6c task (Task 4 drove IPC/DOM over CDP; the StatusBar
  select/checkbox markup is Phase 4's, unchanged). Owner: hardening.
- **.NET harness: still not run.** `VidUp.JsonHarness` remains
  code-complete, **never compiled or executed** (no .NET SDK in this
  environment). Bidirectional .NET↔Rust file compatibility is still
  unverified. Owner: CI gate setup / Phase 7β.
- Inherited with §C above by reference: real-Google E2E execution
  (owner beta, Phase 7β), culture-list provenance caveat, and the GNU
  linker `.rsrc` warning note (visible again in the Task 4 dev launch;
  pre-existing).

## Conclusion

Phase 6c completes post-upload actions: a fake-seamable OS executor
(Powrprof suspend, privilege-gated `ExitWindowsEx` shutdown, ToolHelp
process poll — real calls reachable only in production, never in tests),
session-only server state with two applied-value commands wired through
the real StatusBar controls, and a claim-held execution task (registration
gate, cancellable 5-minute postpone poll, dispatch re-validation, Close
flush-then-exit, FlashTaskbar `Paused@100` with generation-checked tail
reset, generation-owned slot cleanup). Pinned by 654 green Rust tests
(627 lib; +23 over the 6b-report baseline, each named above — the last
+3 from the final fix wave's spawn-ordering, gap-suppression, and
mid-wait re-read pins), 166 green
draft assertions (untouched layer), a green frontend build (2245
modules), and a bounded live Task 4 launch covering the UI→IPC wiring
round-trip (FlashTaskbar/postpone/process-name), gate suppression on a
real fake-auth session, and 171 ms clean exit with ports freed and the
real data dir untouched. The stated limits are explicit: the flash
itself was never observed live (no data-sent session exists in this
environment; evidence is the recording-fake tests), no power/Close
action was ever selected or fired, an actual pending task at exit is
code-inspected only, and the MSVC, screen-reader, .NET-harness,
real-Google, and elevated-`powercfg` gates are exactly as open as
Phase 6b left them. (The former TaskbarResetGuard drop race, facet 7,
is closed by the final fix wave's unit-pinned spawn-after-teardown
sequencing; the flash itself remains live-unobserved.) What remains
is the folder-watcher plan (dependency + resync decisions pending),
5 open Phase 6c triage facets (§Residuals A; facets 1, 5, 7, 8 and
Task 4 sub-items (a)/(c) closed), and the inherited
Phase 4/5a/5b/6a/6b CARRY ahead of the Phase 7β/8 gates.
