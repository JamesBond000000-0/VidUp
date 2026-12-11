# Tauri Phase 4 Report — Frontend Foundation, Main Screens, and Coverage Update

Date: 2026-12-11
Branch: `feat/tauri-phase0-spike` (continued; PR #4 updated by push at phase end)
Base before Task 1: `f7a5316`; last Phase 4 code commit before this report: `8ddace7`
Scope of this report: documentation only. No Rust, frontend, or C# code was changed for this report.

This report supersedes the Phase 4 portion of the coverage counts in
`PHASE1_REPORT.md` and `PHASE23_REPORT.md` (both left unaltered as historical
snapshots: the 130-case recount and the Phase 0–3 splits are carried forward
unchanged below, and their still-open residuals are pointer-rolled-up in
“Residuals”). It accounts for the 38 C# cases those reports deferred to
Phase 4.

## Executive summary

- Phase 4 Tasks 1–9 are code-complete and review-clean per the SDD ledger
  (`progress.md`), including review fix rounds for Task 1 (opener capability
  scoping, `7a8d03e`), Task 3 (bulk-reset template-less abort, registered
  reset-status command, missing bulk/recalculate tests, `e035a26`), Task 5
  (sync-command `tokio::spawn` panic replaced with
  `tauri::async_runtime::spawn` plus a real generated-command IPC regression
  test, `6d040a6`), Task 7 (upload-event overlays and debounced-draft
  reconciliation, `c09dd4d`), and Task 9 (keyboard-reachable auto-set
  indicator; inert drawer overlay background with strict Tab trap,
  `8ddace7`).
- Fresh full Rust suite for this report (GNU+MinGW procedure in
  `tauri-app/TOOLCHAIN.md`): **555 passed, 0 failed** (528 lib + 0 bin + 18
  domain_scenarios + 9 task5_events + 0 doc-tests), exit code 0.
  `npm run build` green (2240 modules transformed; only the pre-existing
  `INEFFECTIVE_DYNAMIC_IMPORT` warning for plugin-dialog). See “Fresh
  verification run”. The 555 total matches the Task 8 completion state;
  Tasks 9–10 changed no Rust.
- Coverage of the 38 Phase-4-deferred C# cases: **8 ported-as-command-tests**
  (Tracer 3, TemplateImage 3, Thumbnail 2), **6 superseded by design**
  (EventAggregator 5 → Tauri events; BasicTests `ReferencesAreEqual` 1 →
  GUID identity), **24 still-deferred** (TemplateImage 5, Thumbnail 18,
  BasicTests `FirstStart` 1). Arithmetic: 8 + 6 + 24 = 38, and per file
  5 + 8 + 20 + 3 + 2 = 38. Of the 24 still-deferred, most are
  pin-pending (implementation landed; the discriminating operation+outcome
  is not asserted by a concrete Rust test) — with one exception recorded as
  a code gap found by this accounting: upload deletion (single and bulk)
  never runs fallback-thumbnail cleanup, so a stored fallback file is
  orphaned when deleting its last referencing upload (§Residuals B,
  Thumbnail Orders 17/19).
- Reconciliation to the 130-case total: **92 ported** (Phases 0–3: 84 +
  Phase 4: 8), **12 superseded** (Phase 3 `ThrottledBufferedStream` 6 +
  Phase 4: 6), **24 still-deferred** (all from the old Phase 4 bucket),
  **2 pin-pending/hardening** (`ConstantsTests`, unchanged from Phase 2+3).
  92 + 12 + 24 + 2 = 130.
- Runtime launch is now exercised live — through **GNU-toolchain dev builds**
  in Tasks 6–9 (window title readback, real IPC counts, CDP-driven
  add/edit/restart persistence, synthetic event-bus checks, before/after
  interface probes). The **MSVC release build remains unverified** (no
  `link.exe` on this machine), and **no live Google acceptance** has been
  proven: the Phase 2+3 owner E2E checklist is now unblocked wiring-wise
  (production browser opener, commands, and settings screen all landed in
  Phase 4) but has still never been executed. The .NET JSON harness likewise
  still awaits its first execution.
- Correction recorded here: the Task 9 report’s accessibility row says
  “8 findings” but lists 10 finding IDs. This report uses **10** (see
  “Correction: Task 9 accessibility count”).

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`. One
environment note, recorded plainly: at run start
`C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin\gcc.exe` was
absent (the canonical TOOLCHAIN path; Task 6 recorded the same absence), so
—as in Tasks 6–9—the re-expanded restore tree was prepended instead. Both
variables are shell-only; nothing was committed.

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs-restore\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 528 tests
test result: ok. 528 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 528 + 0 + 18 + 9 + 0 = **555 passed**, by suite: lib 528, bin 0,
`tests/domain_scenarios.rs` 18, `tests/task5_events.rs` 9, doc-tests 0.
This matches the Task 8 completion result (528 + 18 + 9 = 555) recorded in
`task-8-report.md` and the ledger; Tasks 9–10 touched no Rust.

Frontend (from `tauri-app/`): `npm run build` (`tsc && vite build`) →
**exit 0**, 2240 modules transformed, `dist/assets/index-*.js` ≈ 355 kB.
Only warning: the pre-existing `INEFFECTIVE_DYNAMIC_IMPORT` notice for
`@tauri-apps/plugin-dialog` (dynamic import in `App.tsx`, static in
`PathField.tsx`). There is no frontend test framework in this phase
(documented tradeoff, Task 6): frontend verification is `tsc`/build,
node-executed `logic.ts` assertions (Tasks 6–7), and the recorded manual/CDP
checks rolled up below.

## Phase 4 task inventory (all numbers trace to task reports / ledger)

Commit SHAs below were verified against `git log` for this report; they match
the controller’s list.

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `1461aa4`, fix `7a8d03e` | App wiring foundation: single-store setup retaining `LoadOutcome`, plugins (dialog open-only; opener scoped to http/https in fix round), production+dev CSP, `tracer.rs` (5 tests) | 444 lib + 18 = 462 |
| 2 | `0350c8d` | Secret-free DTOs (`dto.rs`), embedded culture list (`cultures.rs`, 605 entries) + commands `get_initial_state`, `get_settings`, `update_settings`, `get_categories`, `get_cultures`; single `Arc<TokenService>` in `AppState` | 476 lib + 18 = 494 |
| 3 | `296c86b`, fix `e035a26` | Upload/template/playlist command layer (23 commands incl. bulk drawer, `add_files`, `set_template_image`); fix round registers `reset_upload_status` and adds bulk/recalculate tests | 490 + 18 = 508; 498 + 18 = 516 after fix |
| 4 | `b228787` | `get_render_image` command + `image_render.rs` core (always-PNG 1240px, GUID chain thumbnail→banner→default, path guards, 64-entry cache; 20 tests) | 519 lib + 18 = 537 |
| 5 | `ca003eb`, fix `6d040a6` | Auth + runner commands with events (single-instance `AuthService`/`UploadRunner`, `TauriBrowserOpener` host validation, session claim + exactly-once session events); fix replaces sync-command spawn with `tauri::async_runtime::spawn` + real IPC regression test | 549 (522+18+9); 550 (523+18+9) after fix |
| 6 | `117dfa3` | Frontend shell: `App.tsx`, `api.ts`/`types.ts`/`logic.ts`/`styles.css`, StatusBar/Ribbon/AdvancedDrawer/ConfirmDialog/Toast/PathField/Selectors/CharCounter; `greet` removed; first live dev-launch of the shell | 550 (523+18+9); npm build green |
| 7 | `9727a09`, fix `c09dd4d` | Upload screen + cards, per-upload event overlays (hoisted to App in fix), debounced-draft reconciliation; live add/edit/restart persistence + banner-blob runtime check | no Rust change (550); npm build green |
| 8 | `898e5ce` | Template/Playlist/Settings screens (+ import dialog, New Template/Account simple dialogs); Rust `run_auto_set_playlists` (manual trigger), `delete_account` cascade, `update_account_name`, `create_account` (extra, justified) | 528 lib + 18 + 9 = 555; npm build green |
| 9 | `bb410f6`, fix `8ddace7` | Interface polish pass: 15 findings (F-01…F-15) fixed in round 0 (ledger completion: 5 HIGH + 9 MEDIUM + 1 MED/HIGH) incl. fix-round residuals; CDP before/after probes | frontend only (555 unchanged); npm build green |
| 10 | this report | `PHASE4_REPORT.md` (38-case mapping, manual rollup, residuals) | fresh run above: 555 passed |

Counts beyond C# cases: most tasks added Rust-only tests with no 1:1 C#
counterpart (e.g. Task 1 has 5 tracer tests for 3 C# cases; Task 4 has 20
image tests; Task 8’s auto-set/cascade wiremock tests cover new commands).
Those extra tests are **not** counted as ported C# cases below; only the
38 named cases are.

## Phase 4 scope delivered

### Command registry (40 commands, `generate_handler!` in `lib.rs:165-205`)

| Task | Commands |
|---|---|
| 2 | `get_initial_state`, `get_settings`, `update_settings`, `get_categories`, `get_cultures` (5) |
| 3 | `update_upload`, `apply_template_to_upload`, `reset_upload_to_template`, `set_upload_status`, `reset_upload_status`, `delete_upload`, `reorder_uploads`, `add_files`, `bulk_delete_uploads`, `bulk_reset_status`, `bulk_reset_attributes`, `recalculate_publish_at`, `create_template`, `update_template`, `copy_template`, `delete_template`, `set_template_account`, `set_template_image`, `get_template_finished_uploads`, `update_playlist_title`, `delete_playlist`, `fetch_youtube_playlists`, `add_playlists` (23) |
| 4 | `get_render_image` (1) |
| 5 | `sign_in`, `cancel_sign_in`, `sign_out`, `start_uploads`, `stop_uploads`, `set_max_upload_kbps`, `set_resume_uploads` (7) |
| 8 | `create_account`, `update_account_name`, `delete_account`, `run_auto_set_playlists` (4) |
| **Total** | **40** (5 + 23 + 1 + 7 + 4; cross-checks Task 6’s “api.ts wraps every command (36)” + Task 8’s 4 = 40) |

Task 1 added no commands (setup wiring, tracer, plugins, CSP); its retained
template `greet` command was removed in Task 6.

### Events (7 emitted + 1 reserved)

Emitted by Rust: `upload:starting`, `upload:finished`, `upload:bytes-sent`,
`upload:stats-updated`, `upload:resumable-session-uri-set` (per-upload runner
events via `TauriUploadEventSink` → `safe_emit`, payloads pinned in
`tests/task5_events.rs`), plus command-layer-synthesized
`upload:session-started` (`{}`) and `upload:session-finished`
(`{result, data_sent, upload_stopped}`, exactly once per claim-acquired
session; zero session events on claim rejection). No event payload carries a
session URI, token, or client secret (sentinel-scanned in tests).
`auto-setting-playlists-changed` exists only as a Phase 6 type-level
reservation in the frontend (no Phase 4 emitter).

### Frontend screens

Task 6 shell (status bar, 5-tab ribbon, advanced drawer with the four bulk
operations, confirm dialog, toasts, path field, selectors, char counter),
Task 7 Upload screen/cards (drag-and-drop + keyboard reorder, kebab actions,
debounced edits, event overlays hoisted to App), Task 8 Template screen
(schedule basic fields; full editor is Phase 5), Playlist screen + import
dialog (simple Phase 4 form), Settings screen (per-account sign-in/out,
custom credentials write-only secret, language filter, tracing/network/
automation-delay settings). Task 9 polished all surfaces (findings below).

## Coverage update: the 38 Phase-4-deferred cases, accounted

Starting point (`PHASE1_REPORT.md` recount, arithmetic unchanged): 130 C#
executed cases = 15 ported Phase 0 + 47 ported Phase 1 + 18 deferred
Phase 2 + 12 deferred Phase 3 + **38 deferred Phase 4**. Phases 2+3
accounted for their 30 and left these 38 untouched (`PHASE23_REPORT.md`).

Method for this report (stated so the counts can be audited): a case counts
as **ported-as-command-tests** only if a concrete Rust test exercises the
same command operation and asserts the same outcome (file existence/field
value). The C# image/thumbnail suites are ordered, shared-fixture scenarios
executed against WPF view models in sequence; the Rust port reorganizes them
into independent command tests, so setup adaptation (seeding vs step-by-step
adds) is allowed where operation+outcome match, and the adaptation is named
per case. Where only an adjacent branch is pinned (same shared helper,
different entry point or storage kind), or the logic is pinned in the pure
domain layer but not through the command, the case is
**still-deferred (pin-pending)** — implementation present, discriminating
test missing. Related coverage that does not pin the C# outcome (rendering
fallback in `image_render.rs`, candidate-scan in `domain/template.rs`) is
cited as related, never counted.

### EventAggregatorTests.cs (5) — all 5 superseded by Tauri events

The Rust port has no in-process typed pub/sub registry. The mechanism is
Tauri IPC events: Rust `TauriUploadEventSink`/`TauriSessionEventSink` →
`safe_emit` (emitter `Err` ignored, panics caught via `catch_unwind`,
`commands.rs:3394-3404`) → webview `listen` helpers in `api.ts`, owned by
always-mounted App effects (Task 7 fix hoisted per-upload subscriptions out
of the unmounting screen). Per case (`VidUp.Test/EventAggregatorTests.cs`):

| # | C# case | Disposition | Rust replacement / evidence |
|---|---|---|---|
| E1 | `Publish_DeliversToSubscribers` | **Superseded (Tauri events)** | Delivery is platform `emit`/`listen`, not a registry. Emission shapes pinned by `tests/task5_events.rs::runner_event_names_payloads_and_no_secrets` (5 runner events) and `session_events_payload_shapes_and_exactly_once_ordering` (recording sink). Runtime delivery exercised live: Task 6 shell listened to session events; Task 7-fix emitted synthetic `starting`/`resumable-session-uri-set`/`finished` on the real Tauri bus and the cards rendered them |
| E2 | `DisposedSubscription_NoLongerReceives` | **Superseded (Tauri events)** | Frontend effect cleanups call Tauri `UnlistenFn` on unmount (Task 6 shell). Deliberate semantic change: per-upload subscriptions were hoisted to always-mounted App (Task 7 fix, finding 2) so a *screen* unmount (tab switch) no longer disposes them mid-session. Platform-provided; no Rust test (no frontend test infra) |
| E3 | `DoubleDispose_IsSafe` | **Superseded (Tauri events)** | No subscription handles are exposed to callers: React effect lifecycle owns cleanup exactly once per mount, and the Rust side holds no registry. The double-dispose scenario cannot arise in the new architecture. (Closest RAII analogue, `SignInRegistration::drop`, is an unrelated registry with its own ledger minor) |
| E4 | `ThrowingHandler_DoesNotStopDeliveryToOthers` | **Superseded (Tauri events)** | Emitter side: `safe_emit` suppresses emitter errors/panics so one failed emission can never abort an upload session (code-inspected at `commands.rs:3394-3404`; Task 5 report). Receiver side (assumed, unprobed): a throwing JS handler is expected to be isolated inside the webview dispatch and not block the Rust emitter or other listeners (platform boundary — assumed from the Tauri/webview dispatch design, not probed live; emitter side verified only). No Rust test can pin a JS handler throw; none is claimed |
| E5 | `ConcurrentSubscribePublishUnsubscribe_DoesNotThrow` | **Superseded (Tauri events)** | No mutable subscriber list exists to corrupt; emissions are fire-and-forget IPC. Session-level concurrency is gated by the CAS `SessionClaimGuard`, pinned single-threaded in `task5_events.rs::session_claim_guard_releases_on_drop_and_panic` and `claim_held_rejection_emits_nothing_and_requires_already_running_prefix`. No concurrent-emit stress test exists; none is claimed |

### TemplateImageFileHandlingTests.cs (8) — 3 ported, 5 still-deferred

C# cases drive `Template.ImageFilePathForEditing` through
`TemplateRibbonViewModel`/`TemplateViewModel` in shared ordered state
(`VidUp.Test/TemplateImageFileHandlingTests.cs`, Orders 1–8). Rust entry
point: `set_template_image_impl(.., TemplateImageKind::Banner)` +
`copy_image_to_storage_folder` + `delete_image_if_possible`
(`commands.rs:1697-1865`), and `delete_template_impl` (`commands.rs:2147-2188`).

| # | C# case (Order) | Disposition | Evidence / gap |
|---|---|---|---|
| TI-1 | `TestAddT1TemplateImage` (1): set banner from external source → stored at `TemplateImages/image1.png`, field = stored path, file exists | **Still-deferred (pin-pending)** | Plain-target copy branch (`commands.rs:1730-1737`) is implemented but unasserted: the only Banner-add test pre-creates the target and asserts the rename branch (TI-2). No Rust test performs a first-time Banner add into an empty storage folder |
| TI-2 | `TestAddT2TemplateImageAgain` (2): second add of same-named source → `image12.png` exists | **Ported (adapted)** | `commands::task3_tests::set_template_image_collision_rename_image1_to_image12` (`commands.rs:5477`): pre-existing `image1.png` + set source `image1.png` → field = `image12.png`, exists, no `image13.png`. Setup adaptation: seeded file instead of a second template |
| TI-3 | `TestAddT2TemplateImageFromTemplateImageStorageFolder` (3): source already in storage → field unchanged, no `image13.png` copy | **Still-deferred (pin-pending)** | In-storage reuse branch implemented (`commands.rs:1712-1714`) but no test sets a banner from an in-storage path |
| TI-4 | `TestRemoveT1TemplateImage` (4): clear t1 banner while t2 shares the file → file still exists | **Ported** | `set_template_image_refcount_delete_banner` (`commands.rs:5506`), first half: clear t1 → shared file exists |
| TI-5 | `TestRemoveT2TemplateImage` (5): clear last referencing template → file deleted | **Ported** | Same test, second half: clear t2 → file gone |
| TI-6 | `TestAddT1T2TemplateImage` (6): re-add t1 from source, then t2 from stored path (shared) | **Still-deferred (pin-pending)** | Composes TI-1 (plain add) + TI-3 (storage reuse); neither branch pinned in this sequence |
| TI-7 | `TestRemoveT1` (7): delete template t1 via VM while t2 shares banner → file exists | **Still-deferred (pin-pending)** | `delete_template_impl` runs Banner cleanup after removal (`commands.rs:2181`) through the refcount predicate pinned by TI-4/TI-5, but the delete entry point is unpinned: `template_crud_copy_account_delete_and_finished_uploads` (`commands.rs:5679`) deletes a template whose `image_file_path` is `None` and asserts no file outcome |
| TI-8 | `TestRemoveT2` (8): delete last referencing template → file deleted | **Still-deferred (pin-pending)** | Twin of TI-7 (last-reference branch on the delete path rather than the clear path) |

### ThumbnailFileHandlingTests.cs (20) — 2 ported, 18 still-deferred

C# cases interleave three mechanisms: fallback-image storage copy/refcount
(`Template.ThumbnailFallbackFilePath`), upload thumbnail assignment
(individual path or stored fallback), and auto-set on `AddFiles`
(`VidUp.Test/ThumbnailFileHandlingTests.cs`, Orders 1–20). Rust entry points:
`set_template_image_impl(.., FallbackThumbnail)`,
`update_upload_impl` thumbnail patch (`commands.rs:741-762`),
`delete_image_if_possible`, `delete_template_impl`, and
`auto_set_thumbnail` via `add_files_impl`/`apply_template_to_upload_impl`.

| # | C# case (Order) | Disposition | Evidence / gap |
|---|---|---|---|
| TH-01 | `TestAddT1FallBackThumbnail` (1) | **Still-deferred (pin-pending)** | Fallback add-copy unpinned: no test calls `set_template_image` with `FallbackThumbnail` + `Some(path)` (the refcount test pre-seeds file+field in the graph). Banner-kind copy is pinned (TI-2); the fallback storage-dir branch is not |
| TH-02 | `TestAddT2FallBackThumbnailAgain` (2) | **Still-deferred (pin-pending)** | Fallback-collision (`image12.png` in `FallbackThumbnailImages`) unpinned; collision logic pinned only for Banner (TI-2) |
| TH-03 | `TestAddU1FromT1RootFolderAutoSetFallBackThumbnail` (3): `AddFiles` → upload thumbnail = template fallback (stored) path | **Still-deferred (pin-pending at command level)** | Adjacent pins exist but neither is this outcome through the command: domain `find_thumbnail_uses_thumb_folder_then_sibling_then_fallback` (`domain/template.rs:802`) pins the fallback *candidate return*; `add_files_matches_folder_reads_thumbnail_and_txt_slots_publish_at_and_sorts` (`commands.rs:5316`) pins *sibling* auto-set through `add_files_impl`. Fallback assignment through `add_files_impl` (real FS) is implemented (`auto_set_thumbnail`, `commands.rs:1307`) but unasserted |
| TH-04 | `TestRemoveU1FallbackThumbnail` (4): clear upload thumbnail, template still references → file exists | **Still-deferred (pin-pending)** | Upload-clear entry point (`update_upload_impl`, `commands.rs:755-762`) is exercised only in the delete direction (TH-09). The survives-via-template-reference direction is pinned inversely (TH-08: template clear survives via upload reference) |
| TH-05 | `TestAddU1InidividualThumbnail` (5): set individual (non-storage) thumbnail → field = source path, nothing copied into fallback folder | **Still-deferred (pin-pending)** | Plain assignment (`commands.rs:741-743`) has no assertion; no test sets a non-storage thumbnail via `update_upload_impl` |
| TH-06 | `TestRemoveU1InidividualThumbnail` (6): clear individual thumbnail → source file outside storage still exists | **Still-deferred (pin-pending)** | The outside-storage guard (`commands.rs:1813-1815`) is untested; TH-09 pins only the in-storage deletion branch |
| TH-07 | `TestAddU1FallbackThumbnail` (7): set upload thumbnail = stored fallback path → no `image13.png` | **Still-deferred (pin-pending)** | In-storage assignment outcome unasserted (graph-seeded only, in the TH-08/09 test) |
| TH-08 | `TestRemoveT1FallbackThumbnail` (8): clear template fallback, upload still references → file exists | **Ported** | `set_template_image_refcount_delete_fallback_checks_templates_and_uploads` (`commands.rs:5535`), first half |
| TH-09 | `TestRemoveU1FallbackThumbnail2` (9): clear upload thumbnail (last ref) → fallback file deleted | **Ported (adapted)** | Same test, second half (`commands.rs:5560-5572`): `update_upload_impl` clears the thumbnail → file gone. Sequence matches C# Orders 8→9; adds are graph-seeded instead of step-by-step |
| TH-10 | `TestAddT1FallBackThumbnail2` (10) | **Still-deferred (pin-pending)** | Fallback add-copy again (as TH-01) |
| TH-11 | `TestAddU1FallbackThumbnail2` (11) | **Still-deferred (pin-pending)** | In-storage upload assignment again (as TH-07) |
| TH-12 | `TestRemoveU1FallbackThumbnail3` (12): clear upload thumbnail, template re-references → file exists | **Still-deferred (pin-pending)** | Same unpinned direction as TH-04 |
| TH-13 | `TestRemoveT1FallbackThumbnail2` (13): clear template fallback as last reference → file deleted | **Still-deferred (pin-pending, Fallback kind)** | Last-ref template-clear deletion is pinned for Banner (TI-5) but not Fallback: the fallback refcount test clears the template while the upload still references (keeps file), never as last reference |
| TH-14 | `TestAddT1FallBackThumbnail3` (14) | **Still-deferred (pin-pending)** | As TH-01 |
| TH-15 | `TestAddU1FallbackThumbnail3` (15) | **Still-deferred (pin-pending)** | As TH-07 |
| TH-16 | `TestRemoveT1` (16): delete template → fallback file exists (upload refs) | **Still-deferred (pin-pending)** | `delete_template_impl` fallback cleanup exists (`commands.rs:2182-2186`); the delete test (TI-7 note) has no fallback file to assert on |
| TH-17 | `TestRemoveU1` (17): delete upload → fallback file deleted (last ref) | **Still-deferred — CODE GAP** | `delete_upload_impl` (`commands.rs:1191-1210`) performs **no** `delete_image_if_possible` call; neither does `bulk_delete_uploads_impl` (`commands.rs:1393-1408`). C# deletes the stored fallback file when upload deletion removes the last reference; the Rust command orphans it. No test exists. Recorded as a fix candidate in Residuals B (not fixed in this documentation task) |
| TH-18 | `ReAddT1AndU1` (18) | **Still-deferred (pin-pending)** | Composes TH-01 (fallback add-copy) + TH-03 (auto-set fallback on add); both unpinned at command level |
| TH-19 | `TestRemoveU12` (19): delete upload → file still exists (template refs) | **Still-deferred — CODE GAP (same as TH-17)** | The survives outcome would currently occur only because no cleanup runs at all on upload deletion; the conditional last-reference deletion C# performs is missing |
| TH-20 | `TestRemoveT12` (20): delete template (last ref) → fallback file deleted | **Still-deferred (pin-pending)** | Twin of TH-16 on the last-reference branch of the delete path |

Related coverage, explicitly **not** counted toward the 20: Task 4’s
rendering-fallback tests (`image_render.rs`:
`upload_guid_prefers_thumbnail_over_template_banner`,
`upload_guid_falls_back_from_missing_thumbnail_to_template_banner`,
`upload_guid_without_thumbnail_or_template_falls_back_to_default`,
`template_guid_without_image_falls_back_to_default`) pin which *bytes* a
card shows (thumbnail → banner → default image), which is the rendering
analogue of the old `ImageFilePathForRendering` sub-assertions — a different
outcome from the storage copy/delete side effects these 20 cases assert.
Likewise the domain candidate-scan tests (`find_thumbnail*`,
`auto_set_thumbnail_assigns_only_when_found...`) are cited per-case above
where adjacent, not counted.

### TracerTests.cs (3) — all 3 ported

`tauri-app/src-tauri/src/tracer.rs` (Task 1), transcribed from `Tracer.cs`:

| # | C# case | Disposition | Rust test (`tracer.rs`) |
|---|---|---|---|
| TR-1 | `Write_WithoutSettings_DoesNotThrow` | **Ported** | `uninitialized_trace_does_not_panic` (uninitialized tracer is a no-op) + `disabled_tracer_writes_nothing` |
| TR-2 | `Write_WithTracingEnabled_DoesNotThrow` | **Ported** | `enabled_tracer_writes_file_and_prunes_to_five_newest` (file created, line prefix/content asserted) |
| TR-3 | `PruneOldTraceFiles_KeepsFourNewestByName` | **Ported** | `prune_old_trace_files_keeps_four_newest_by_name` (direct port: scrambled creation order, keep 4 newest by name, `other.txt` preserved); the open-time prune-to-5-with-new-file half is asserted in TR-2’s test |

Plus one Rust-only extra with no C# case counted:
`detailed_messages_are_filtered_at_normal_level`.

### BasicTests.cs skipped pair (2) — 1 superseded, 1 still-deferred

Both were skipped per the Phase 1 Task 9 brief and deferred to Phase 4
(`PHASE1_REPORT.md`).

| # | C# case | Disposition | Evidence / gap |
|---|---|---|---|
| B-1 | `FirstStart` (fresh storage: 0 uploads/templates/playlists; no `uploads.json`/`uploadlist.json`/`templatelist.json`/`playlistlist.json` created) | **Still-deferred (pin-pending)** | No dedicated Rust test pins fresh-start counts + file absence. Implicit only: the Phase 1 `domain_scenarios` `add_first_*` tests start from empty storage (counted under their own C# cases — not double-counted here), Task 6’s live fresh launch returned 0 uploads / 0 templates via `get_initial_state`, and Task 7’s manual fresh-dir check returned the same 0/0 with 1 loader-auto-created Default Account (account count is not asserted by the C# case either way). Whether a fresh Rust launch writes any of the four files to disk is **unknown** from the records (setup re-serializes only reserialize-flagged files; unpinned) |
| B-2 | `ReferencesAreEqual` (same object instance reachable across upload/template/playlist view models and selectors) | **Superseded (GUID identity)** | The DTO architecture has no shared object graph across the IPC boundary: identity is the entity GUID in a single `ContentGraph` (GUID foreign keys asserted throughout the command tests, e.g. `template_crud_copy_account_delete_and_finished_uploads`), and the frontend holds identity as `selectedTemplateGuid`/`selectedPlaylistId` shared between ribbon and screens (Task 8). Reference-identity asserts have no counterpart; GUID-linkage asserts are the predecessor evidence already counted in Phase 1 |

### Reconciliation

```text
EventAggregatorTests.cs          0 ported + 5 superseded +  0 deferred =  5
TemplateImageFileHandlingTests   3 ported + 0 superseded +  5 deferred =  8
ThumbnailFileHandlingTests       2 ported + 0 superseded + 18 deferred = 20
TracerTests.cs                   3 ported + 0 superseded +  0 deferred =  3
BasicTests.cs (skipped pair)     0 ported + 1 superseded +  1 deferred =  2
                                                       -------------------
Phase 4 bucket total             8 ported + 6 superseded + 24 deferred = 38  ✓

130-case reconciliation:
Ported:        Phase 0 15 + Phase 1 47 + Phase 2 18 + Phase 3 4 + Phase 4 8        =  92
Superseded:    Phase 3 ThrottledBufferedStream 6 + Phase 4 (E1–E5, B-2) 6          =  12
Still deferred: Phase 4 bucket                                                     =  24
Pin-pending:   Phase 3 ConstantsTests (unchanged bucket, PHASE23_REPORT.md)       =   2
                                                                                   -----
Total                                                                               = 130  ✓
```

Of the Phase 1 report’s “38 deferred to Phase 4”, Phase 4 thus ports 8,
retires 6 by design, and leaves 24 open — 22 pin-pending test gaps over
landed implementations (including `FirstStart`), and 2 (TH-17/TH-19) sharing
one missing code path (fallback cleanup on upload deletion).

## Manual-check records rollup (Tasks 6–9)

All live checks ran GNU-toolchain dev builds (`tauri dev` with
`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`, winlibs-restore on PATH,
shell-only `RUSTFLAGS`) against isolated `VIDUP_FOLDER_SUFFIX` data dirs;
the real `Documents\VidUp` was verified untouched in Tasks 7–9 (mtime
checks). Screenshots/CDP artifacts were deleted after each review per the
reports; quoted probe values are the surviving evidence (ledger-adjudicated
acceptable for Tasks 6–8 patterns in Task 9).

| Task | Environment | Exercised live (evidence) | Not exercised live (honest gaps) |
|---|---|---|---|
| 6 (shell) | Bounded `tauri dev` (270 s), process-tree killed after | First live launch of the real app: compiled after the tokio-`macros` fix, process running at +15 s, window title read back as `VidUp 0.1.0`; screenshots show shell rendering with real `get_initial_state` IPC counts (`0 uploads · 0 templates`) and status bar. `logic.ts`: 36 node-run assertions. Contrast by token math (all text pairs ≥4.5:1, UI pairs ≥3:1) | Runtime interaction in-browser (drawer, dialogs, drag-drop, tab keyboard flow, SR announcements) **Not verified** — captures partly obscured by a Windows Firewall prompt; keyboard/SR/resize/zoom/RTL walks explicitly not done. A pre-fix compile failure (missing tokio macros) was found and fixed by this launch |
| 7 (upload screen) | `tauri dev` + CDP (`--remote-debugging-port=9223`), isolated suffix dir, native file dialog not automatable | Fresh dir → `get_initial_state` (1 auto-created Default Account, 0/0); add two dummy `.mp4` via the real `add_files` command; cards render after reload; title edit → 500 ms debounce → `update_upload` → readback + `uploads.json` on disk; kill + relaunch → title persisted (**restart persistence verified**); banner `blob:` URLs with `naturalWidth > 0` (**getRenderImage ArrayBuffer→Blob runtime path exercised**, discharging the Task 6 carry); visibility select applied promptly (~800 ms readback) | **Template-change path (`apply_template_to_upload`) NOT exercised live** — the manual data dir had no template (Rust-tested; same onChange queue as the verified select). Kebab/reorder/publish/delete runtime, SR/keyboard/320 px walks likewise deferred to Task 9 |
| 7 fix | Same CDP pattern, fresh suffix dir; synthetic events emitted on the real Tauri bus (`plugin:event\|emit`) | Tab round-trip preserved `Uploading` + fieldset lock across UPLOAD→TEMPLATES→UPLOAD (finding 2 fix); `upload:finished` never produced a “Finished” label and the next DTO (kebab Pause) displayed/cleared correctly (finding 1 fix); pure-helper assertions for draft reconciliation green | Synthetic events only — no real upload/network. The Rust emitter’s multiple `finished` call sites (`queue.rs:536,615,717`) were source-verified, not live-failed |
| 8 (template/playlist/settings) | `tauri dev` + CDP node driver, isolated suffix dir, two phases incl. restarts | SETTINGS: trace toggle persisted (`get_settings.trace == true`); language search “english” → `en-001` first, toggle persisted `["en-001"]`; create second account live; delete-account kebab→confirm→survivor list live (cascade deterministically Rust-tested). TEMPLATES: create/rename/is_default/copy live. PLAYLISTS: import dialog opened and failed honestly with the expected unauthenticated ERR0015 text (no account signed in); seeded playlist (file written pre-launch) loaded, title edit persisted across a second restart; Set Playlists INF0016 toast + `last_auto_add_to_playlist` stamp advanced on each run | Real playlist-import success and auto-set adds (need signed-in account/network; covered by wiremock tests); template image pickers (native dialogs); sign-in browser flow (generic-toast path only, by construction); schedule basic-field edits live (Task 3-tested server patch, UI same queue). One driver bug (clicking a hidden kebab item) was corrected and re-run — recorded as driver error, not app bug |
| 9 (polish) | `tauri dev` + CDP before/after probes and screenshots per screen (UPLOAD/TEMPLATES/PLAYLISTS/SETTINGS/VIDUP, drawer-open, delete-confirm, 320 px-emulated ×4 tabs, dark UPLOAD), seeded temp data (1 upload + 1 template via IPC) | Before/after rendered evidence for the HIGH/MEDIUM fixes: dialog initial focus (danger → Cancel), 320 px overflow eliminated on all tabs, drawer focus-in, stable live regions, kebab focus return; fix-round re-probes: auto-set indicator tabbable with message revealed on focus-visible, drawer backgrounds inert ≤720 px with strict Tab trap (14-press cycle inside drawer), Escape-close focus return to toggle, cross-tab focus-return fallback, resize-breakpoint inert toggling. Contrast recomputed for all token pairs (all text ≥4.5:1 both schemes) | **Screen-reader walk: Not reviewed** (no SR available; announcements verified structurally via DOM/CDP only). **Not verified rendered:** Retry-button click-through under a live backend failure; window-bounds flush on a real window close; `BulkStatusFilter` null wire live (serde probe-tested in Task 6, Rust-tested; rendered drawer inspected with seed data only); drawer Escape focus-return in round 0 (probed in the fix round, above). Screenshots deleted after review; quoted CDP values are the record |

## Correction: Task 9 accessibility count

`task-9-report.md` §2 (Accessibility row) states “8 findings” while listing
ten IDs: **F-01, F-03, F-05, F-06, F-07, F-08, F-09, F-13, F-14, F-15**.
The ledger records this as a Task 9 deferred minor explicitly assigned to
Task 10 to correct. **Correct count for that row’s list: 10.** (The ranking
table’s 15 findings F-01…F-15 are unaffected; domain rows overlap — e.g.
F-03 also appears under Layout and F-02/F-10 under Colors — so this report
does not re-derive a partition.) This correction discharges ledger Task 9
minor #50 in the triage table below.

## Controller rulings and ⚠️ adjudications applied (Phase 4)

Rulings (ledger): startup wiring must retain the load outcome (no bare
`ContentStore::open()` discard) — discharged in Task 1 setup; culture list
falls back to an embedded snapshot with recorded provenance if no offline
generator exists — discharged in Task 2 (see Residuals A); continue on
`feat/tauri-phase0-spike`/PR #4, push only at phase completion; Task 1
opener capability scoped to `https://*`+`http://*` only (the prescribed
`allow-default-urls` pair would union mailto/tel back in — evidence in
`task-1-report.md`); Task 2 single `Arc<TokenService>` created in setup and
reused by Task 5, and `client_secret` tri-state (absent/null = keep,
`""` = clear, non-empty = set); Task 4 render core returns
`{mime, bytes}` with the Tauri wrapper emitting raw bytes (always-PNG
encoding chosen from the C# `DecodePixelWidth=1240` behaviour); Task 5
session-claim-before-spawn with zero events on rejection, and
`start_uploads` returning `StartUploadsAck` with the final result only in
`upload:session-finished`; Task 8 in-task rulings implementing
`run_auto_set_playlists`, `delete_account`, and `update_account_name`
(verified absent beforehand; plus justified extra `create_account`).

⚠️ adjudications (ledger, summarized): Task 2 — exhaustive card-field doc
flows to Task 7 consumption; Phase 1–3 helper semantics consumed as-is;
Tauri IPC null/omitted covered at serde layer (runtime = MSVC gate).
Task 3 — live YouTube fetch/add accepted at seam level (Phase 2/3 wiremock +
offline conversion tests; no live credentials here); `copy_template`
banner-copy/fallback-share asymmetry and `create_template` defaults accepted
as documented Phase 5 shape; combined-patch ordering sent to fix round 1 and
pinned by tests with no ordering change. Task 4 — bundled default asset
SHA-256 identical to the C# original; not a gap. Task 5 — suite counts
accepted from implementer evidence; the missing Tauri-IPC-level test was the
round-1 Critical (fixed); opener capability scope sits under the Task 1 /
MSVC runtime gate. Task 6 — runtime interaction beyond render/counts carried
to Task 9; `BulkStatusFilter` null wire code-inspected (serde probe);
`getRenderImage` runtime deferred to Task 7 (exercised there); contrast =
token math, rendered checks belong to Task 9. Task 7 — live template-change
path carried to Task 9 (still unexercised live at Phase 4 end; §Residuals F);
quota/auth prefix flags and live start/end times are Task 5 DTO wire
limitations, not Task 7 defects. Task 8 — live picker/opener/sign-in rests
on recorded manual check + static wiring (Task 9 walk to re-confirm; the
browser consent flow itself remains unexercised — no credentials); schedule-
on-null server default is the Task 3 path. Task 9 — CDP artifacts deleted
per report (quoted values internally consistent; same evidence pattern as
Tasks 6–8, accepted); contrast ratios are token-math with rendered checks
partially probed; SR walk honestly Not reviewed; Retry / bounds-close /
BulkStatusFilter-null honestly Not verified rendered (Retry code path
verified sound by the reviewer) — none confirmed as defects.

## Deviation records (Phase 4)

- **Window-state hand-save (no window-state plugin).** No
  `tauri-plugin-window-state` dependency exists (`Cargo.toml` verified).
  Bounds persist through the generic settings path: resize/move →
  500 ms-debounced `update_settings` patch of
  `window_width/height/left/top` (Task 6, mirroring WPF `Delay=500`
  bindings); boot applies bounds only when all four values are present
  (deliberate deviation from C# per-value binding, avoids partial-bounds
  jumps); logical units assumed (WPF values are logical). Task 9 F-14 added
  flush-on-unmount + failure-toast dedupe; a flush on *real window close*
  remains unprobed (§Residuals F). Persisted bounds from any hypothetical
  physical-pixel build would be reinterpreted as logical (none shipped).
- **Opener capability.** `opener:default` replaced by scoped
  `opener:allow-open-url` for `https://*`/`http://*` only; reveal-item and
  mailto/tel dropped (Task 1 fix `7a8d03e`, with crate-source evidence that
  the brief’s prescribed pair would not restrict). Production wiring is
  **DONE** (Task 5): `TauriBrowserOpener` validates the URL host is exactly
  `accounts.google.com` before opening (`opener_accepts_only_parseable_accounts_google_com_urls`,
  `tests/task5_events.rs`), errors never echo URL/query/host. Live Google
  consent remains E2E-pending (Phase 2+3 checklist).
- **Progress semantics.** Frontend consumes server-confirmed byte offsets
  (Phase 2+3 chunked-sender deviation, `PHASE23_REPORT.md`), not C#
  mid-transfer stream positions; Task 7’s overlay design was corrected in
  its fix round so `upload:finished` (which carries no outcome) never
  asserts a status.
- **Auto-set quota-abort rollback.** On quota failure the failing upload’s
  tentative playlist assignment is rolled back for next-run retry (C# leaves
  it set via early return). Deliberate safety deviation, documented in
  `task-8-report.md`; revisit only for strict Phase 6 timer parity.
- **`delete_account` image cleanup ordering** propagates `Err` after the
  cascade has committed and serialized (locked file → failure reported
  though the account is deleted) — ledger minor, §Residuals D #40; same
  class as Task 3’s outside-transaction filesystem minor.

## Residuals rollup

Every Phase 4 ledger deferred minor is consolidated in §D as the
final-review triage list (open unless marked closed/discharged, with the
discharging task). Items already mitigated by a later task say so. Phase 1
and Phase 2+3 residuals still open are pointer-rolled-up in §J (canonical
text stays in those reports).

### A. Environment and verification gates (still open)

- **MSVC re-verify gate.** All Phase 4 runtime verification used GNU dev
  builds (Tasks 6–9: window title, live IPC, CDP interaction, persistence
  across restarts). No MSVC build has ever linked on this machine
  (`link.exe not found`); MSVC release build (`tauri build`), size/memory
  re-measurement, the Task 1 runtime smokes under MSVC (launch,
  reserialize-on-broken-fixture, trace file, production CSP), and any
  “lighter than WPF” claim remain unverified. Owner: pre-distribution gate
  (Phase 7/8).
- **Real-Google E2E still not executed.** The `PHASE23_REPORT.md` owner
  checklist (dedicated test account; `scope=""` gate; 1 MiB chunk shape;
  both credential slots) was blocked on Phase 4 wiring; that wiring now
  exists (opener, commands, settings screen). Execution still needs real
  credentials/network and has not happened. Owner: owner beta (Phase 7β).
- **.NET harness CI execution.** `VidUp.JsonHarness` remains
  code-complete, **never compiled or executed** (no .NET SDK in this
  environment; none installed). Bidirectional .NET↔Rust file compatibility
  is therefore still unverified, including the Rust sample-generator step
  for populated dict shapes. Exact first-run procedure: `PHASE1_REPORT.md`
  “Harness status”; canonical form
  `dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build`.
  Owner: CI gate setup / Phase 7β.
- **powercfg (Phase 6).** `powercfg /requests` needs elevation, so
  `ExecutionStateGuard` sleep inhibition is still code-evidenced (identical
  flags to C# + state-transition tests) but not OS-verified. Owner: Phase 6
  exit condition (with post-upload-action execution, §H).
- **Culture-list provenance / variance.** `cultures.rs` embeds **605**
  entries generated offline (2026-12-11) from this machine’s PowerShell
  7.6.11 `[CultureInfo]::GetCultures(SpecificCultures)` (sorted `Name` +
  verbatim `EnglishName`; specific cultures only — exactly the C# source
  lists). Different Windows/.NET versions ship different culture sets, so
  the embedded list may differ from a runtime enumeration elsewhere;
  regenerate from the same offline source if exact per-machine cultures are
  ever required (procedure + limitation recorded in `cultures.rs` header and
  `task-2-report.md`). No runtime network/OS locale calls were added.
- **GNU linker `.rsrc merge failure` warning** recurs on verification
  builds; tests/launches pass regardless. Owner: none while GNU is
  verification-only. Effective memory footprint with WebView2 sharing:
  still unmeasured beyond the Phase 0 spike’s qualified numbers (pointer,
  `PHASE23_REPORT.md` §K).

### B. Phase 4 coverage gaps found by this accounting (the 24 still-deferred)

- **One code gap (fix candidate, not a test gap):** fallback-thumbnail
  cleanup on upload deletion (TH-17/TH-19). `delete_upload_impl` and
  `bulk_delete_uploads_impl` never call `delete_image_if_possible`, so
  deleting the last upload referencing a stored fallback file orphans the
  file in `FallbackThumbnailImages` (C# deletes it). Recommended fix when
  next touched: collect removed uploads’ thumbnail paths inside the graph
  transaction, run `delete_image_if_possible(.., FallbackThumbnail)` after
  commit/serialize (best-effort, cf. §D #9 ordering), and pin TH-17/TH-19.
  Owner: hardening/backend (no phase owns it; surfaced here so final review
  triages it explicitly).
- **Pin-pending tests (implementation present, discriminating test missing):**
  TemplateImage TI-1 (plain Banner add-copy), TI-3 (in-storage reuse),
  TI-6 (re-add sequence), TI-7/TI-8 (template-delete file cleanup entry
  point); Thumbnail TH-01/02/10/14 (fallback add-copy + collision),
  TH-03/18 (fallback auto-set through `add_files_impl`),
  TH-04/12 (upload-clear survives via template ref), TH-05 (individual
  assignment/no-copy), TH-06 (outside-storage clear survives),
  TH-07/11/15 (in-storage upload assignment), TH-13 (fallback template-clear
  as last ref), TH-16/20 (template-delete fallback cleanup entry point);
  BasicTests `FirstStart`. Adjacent branches are pinned (Banner collision +
  Banner refcount both directions; fallback template-clear-keeps-alive +
  upload-clear-deletes; sibling auto-set through the command; domain
  candidate scan) — the gaps are the named branches/entry points. Owner:
  hardening (add command tests when next touched; no new behaviour implied
  except the TH-17/19 code gap above).
- **Entry-point asymmetry worth triage:** image cleanup currently runs on
  `set_template_image` (clear/replace), `update_upload` thumbnail clear,
  `delete_template`, and `delete_account` — but not on `delete_upload` /
  `bulk_delete_uploads` (above), and `add_files`/`apply_template_to_upload`
  thumbnail *replacement* via `auto_set_thumbnail` overwrites the upload’s
  thumbnail path without a cleanup pass over the old path (no test pins
  either behaviour). Recorded here as unknown/parity-unverified rather than
  asserted either way; final review may fold this into the same hardening
  item as TH-17/19.

### C. Backend gaps (need Rust work; frontend cannot substitute)

- `UploadTemplateAttribute` has no `Account` variant (`commands.rs:438-449`
  verified): C#’s account reset-to-template
  (`CopyYoutubeAccountFromTemplate`) is unexpressible; Task 7 omitted the
  button. Needs backend enum + command semantics.
- No `thumbnail_exists` DTO field: `UploadView` exposes video
  `file_exists`/`file_length` only, so the C# thumbnail-missing warning
  cannot be reproduced in the frontend. Needs a DTO field (computation
  rule to transcribe from the C# view model).
- `StatusInformationView` carries no per-entry quota/auth classification, so
  the card error row cannot reproduce C#’s quota/auth prefix lines or the
  Finished-gold coloring; it shows latest entry in danger color (full text
  visible since Task 9 F-04). Wire limitation from Task 5 DTO design.
- Playlist identity is `id`-only end-to-end (DTO, commands, frontend keys):
  same playlist id under two accounts would collide/hide until reload.
  YouTube playlist IDs are globally unique in practice (Task 9 triage);
  a composite `(id, account_id)` key needs backend/DTO changes.
- External Google refresh-token revocation on account deletion is out of
  scope by design (settings UI keeps C#’s revoke-permissions link);
  `delete_account` removes local state + token-cache entry only.

### D. Final-review triage list — all Phase 4 ledger deferred minors (Tasks 1–9)

Source: `progress.md` deferred-minor lines (incl. fix-round minors),
cross-checked line-by-line for this report. “Closed” = discharged by a later
task named in the status; everything else is open at HEAD `8ddace7`.

| # | Ledger item | Status at HEAD |
|---|---|---|
| 1 | T1: tracer snapshots settings at init (C# reads live) | **Discharged except failure path**: Task 2 `update_settings` re-inits tracer from the post-patch snapshot (tested); serialize-failure path = #6 |
| 2 | T1: `greet` command retained until Task 6 | **Closed**: removed in Task 6 with the shell rewrite |
| 3 | T1: `LoadOutcomeSummary` mixed wire naming | **Closed**: Task 2 DTO `LoadView` uses uniform snake_case (internal type untouched) |
| 4 | T2: DTO computed-branch coverage gaps (`file_exists`/`file_length` type-only on nonexistent paths; `TemplateView.automation_settings` Some-mapping unexercised; `StatsView` resume=true + `format_thousands >999` untested; `SettingsPatch` Debug redaction untested) | Open |
| 5 | T2: `has_client_secret` is `is_some()` ⇒ legacy `Some("")` misreports true | Open |
| 6 | T2: tracer not re-initialized when `serialize_settings` fails after in-memory apply | Open |
| 7 | T3: `delete_template` cascade detach never asserted | Open |
| 8 | T3: `update_template` final guard recreates `Schedule::new(now)` on explicit `publish_at_schedule: null` while enabled, undoing the clear | Open |
| 9 | T3: filesystem side effects outside graph transaction (image copy orphans on failed commit; image deletion `Err` after persist) | Open (prefer best-effort post-commit delete) |
| 10 | T3: dead/awkward code (`use_custom_youtube_api_credentials` helper + shadowed bool, `let _ =` discards, always-true `.or(Some(template))`) + `commands.rs` growth/duplicated test fixtures | Open |
| 11 | T3 (fix era): single `reset_upload_status` Stopped-without-session `Err` transposes the bulk guard (C# single reset has no session check) | Open — documented+tested deviation, confined to bytes-sent>0 + blank-session |
| 12 | T3 (fix era): combined-patch test gaps (schedule creation/retention unasserted; `publish_at_schedule=None` / bulk verify-invalid-skip sub-cases lack fixtures) | Open |
| 13 | T4: shared 32 MiB cap on GUID candidates (valid >32 MiB stored banner silently falls through) untested | Open |
| 14 | T4: metadata-then-unbounded-read TOCTOU; no decoder limits/dimension pre-check | Open |
| 15 | T4: unavailable/pre-epoch mtime → cache key `(path, 0)` serves stale bytes indefinitely | Open |
| 16 | T4: cache-hit test does not prove a hit; undecodable-thumbnail→banner fallback untested | Open |
| 17 | T5: runner panic/external abort releases claim but never synthesizes `upload:session-finished` (frontend stuck “uploading” until restart) | Open (hardening: await `JoinHandle`, emit on `JoinError`) |
| 18 | T5: `SignInRegistration::drop` removes by key unconditionally | Open (harmless today) |
| 19 | T5: stored `resume_uploads` session flag write-only (no getter) | **Partially mitigated**: Task 6 frontend mirrors via `set_resume_uploads` and passes the value to `start_uploads`; Rust-side dead state remains — open |
| 20 | T5: error-mapping test asserts `PersistFailed` not `ScheduleFailed`; opener tests pin pure validator, not “opener not called” wiring; claim-guard panic test prints expected panic noise | Open |
| 21 | T6: Selectors silently disable on fetch failure; `PathField.onError` optional | **Closed**: `onError` required (Task 7), could-not-load hints (Task 7), Retry + refetch (Task 9 F-05) |
| 22 | T6: process-name field re-sync can overwrite typing | **Closed**: Task 9 LOW guard (adopt only untouched/last-persisted drafts) |
| 23 | T6: window-bounds timer cleared on unmount without flush; bounds failures stack persistent toasts | **Closed** for unmount path: Task 9 F-14 flush + toast-once. Real window-close flush unprobed (§F) |
| 24 | T6: a11y walk items (ConfirmDialog initial focus/danger-first, Ribbon dangling `aria-controls`, Toast live-region variance) | **Closed**: Task 9 F-01/F-06/F-07 |
| 25a | T6: idle total-progress shows `0.0%` vs brief-literal `n/a` | Open LOW (faithful `StatsView::idle` port kept deliberately, Task 9 triage) |
| 25b | T6: Settings account select “All” dummy | **Closed/no-action**: faithful shared C# binding (Task 9 triage; Task 8 added per-account sections) |
| 25c | T6: auto-set indicator static “disabled” text | **Closed**: Task 9 fix round (tabbable; message revealed on focus-visible/hover) |
| 25d | T6: `mailto:` behavior in WebView2 unverified | Open — capability is http/https-only by Task 1 ruling; widening is a security/capability decision; deliberately not exercised live (would launch the OS mail client) |
| 26 | T6: handover remnants (`//!` comments in api/logic/types.ts; `errorMessage` triplication; limit-constant duplication; stray re-exports) | **Partially closed**: `errorMessage` single-sourced (F-05), limits single-sourced in `logic.ts` + dead re-exports deleted (Task 9). Remainder open (cosmetic): `//!` file-header comments still present in `src/api.ts:2-6`, `src/logic.ts:2-6`, `src/types.ts:2-5` (verified for this report) |
| 27 | T6: capabilities `allow-outer-position/size` redundant (already in `core:window:default`) | Open (harmless config duplication) |
| 28 | T7: account reset-to-template omitted (no `Account` enum variant) | Open — backend gap (§C) |
| 29 | T7: thumbnail-existence warning omitted (no `thumbnail_exists` DTO field) | Open — backend gap (§C) |
| 30 | T7: kebab delete confirms, deviating from C# direct delete | Open decision: kept deliberately through Task 9 (one extra click on an irreversible action); ledger leaves the final keep/drop call to final review |
| 31 | T7: debounced edits not flushed on unmount | **Closed**: Task 9 F-13 flush-on-unmount in both hooks (spurious-toast wrinkle = #49) |
| 32 | T7: kebab focus return only on Escape | **Closed**: Task 9 F-08 (`aria-expanded` + focus return after activation) |
| 33 | T7: banner effect omits template-image deps (stale banner) | **Closed**: Task 9 LOW fix (`templateImagePath` dependency) |
| 34 | T7: screen subscription failure swallowed silently | **Closed**: resolved in Task 7 fix round (subscriptions hoisted to App; App toasts on subscribe failure; Task 9 triage) |
| 35 | T7: Reset State enable uses DTO not pending drafts | **Closed/no-action**: Task 9 triage — command operates on committed data by design |
| 36 | T7: header title reflects draft (incl. invalid text) vs C# `YtTitle` | Open LOW (cosmetic; full value editable below) |
| 37 | T7: error row latest-only + always danger color; quota/auth flags not on wire | Open LOW + backend wire gap (§C); full-text visibility fixed by Task 9 F-04 |
| 38 | T7 (fix era): `replaceUpload` clears whole overlay (starting/resumable event between DTO snapshot and application dropped; DTO-wins accepted) | Open LOW |
| 39 | T8: whole-object patches from render-time props (rapid double toggle can lose first edit); language-toggle in-flight loss | **Closed**: Task 9 F-13 (synchronous shadow refs, execution-time merge; culture checkboxes disabled while a toggle is in flight) |
| 40 | T8: `delete_account` template-image cleanup propagates `Err` after cascade committed+serialized | Open (best-effort cleanup fix candidate; same class as #9) |
| 41 | T8: auto-set quota-abort rollback deviates from C# early-return (`failed_add_count` includes quota-aborted upload) | Open — revisit only for strict Phase 6 timer parity (ledger) |
| 42 | T8: copy-template server naming without rename dialog | Open — Phase 5 dialog (§G) |
| 43 | T8: new account not auto-selected after create | Open LOW (cosmetic) |
| 44 | T8: playlist identity by `id` alone (same-id/other-account hidden until reload) | Open LOW — proper fix needs backend composite key (§C) |
| 45 | T8: auto-set/cascade test branch gaps (INF0010, quota abort, already-running, blank/`not_exists` exclusions, token-removal/image-cleanup/dangling-ref assertions) | Open |
| 46 | T8: culture list renders unvirtualized (605 embedded entries) | Open LOW (perf only) |
| 47 | T9: Toast dismissal re-announces previous same-kind toast | Open (track announced-id set) |
| 48 | T9: TemplateScreen shadow adoption can stay diverged after a failed patch; schedule date/time handlers still derive complementary half from render-time schedule | Open (F-13 fix residuals) |
| 49 | T9: flush-on-unmount after fast type→delete surfaces spurious “Could not save” toast after successful delete (no resurrection) | Open — accepted tradeoff recorded for Task 10; this documentation task records, does not fix |
| 50 | T9: accessibility row miscount (“8 findings”, 10 IDs listed) | **Closed by this report** (§Correction: 10) |
| 51 | T9 (fix era): drawer Tab trap yields only to the drawer’s own ConfirmDialog, not App-level native dialogs (unreachable while drawer open; async-completion race only) | Open |

### E. Task 9 remaining LOW list (report §7, for Task 10 rollup)

Items from `task-9-report.md` §7 not already in §D rows above (duplicates
cross-referenced there): Ribbon Title-Case vs screen sentence-case button
labels (each follows its C# source; unification deferred as taste) — open;
CharCounter over-limit state is color + numeral comparison with no visible
“(over)” word (sr-only text exists) — open; concentric-radius nits (toast
8 vs dismiss 4+12; account-section corners) — open, below defect threshold;
account-name/playlist-title blank values rely on server rejection + toast
rather than inline field errors (template name does inline) — open.
Informational: the toast-region container’s role-less `aria-label` was
intentionally dropped in the F-07 restructure (listed in Task 9 §7 so it is
not re-flagged). §7 items 1/3/4/7 duplicate §D #25a/#44/#38/#36; §7 item 2
(auto-set indicator) was superseded by the Task 9 fix round (§D #25c).

### F. Unverified-rendered items (no claim made)

- **Screen-reader walk: Not reviewed.** No screen reader was available in
  any Phase 4 task; live-region/announcement behavior is verified only
  structurally (roles, names, DOM/CDP probes). Owner: hardening (real SR
  pass still owed; Task 9 F-07/F-15 fixes rest on structure, not listening).
- **Retry under live backend failure:** Selectors Retry button (F-05) code
  path + cache eviction inspected and build-verified; click-through against
  a failing command layer never probed (would require killing the backend
  mid-run). Reviewer verified the code path sound; not a confirmed defect.
- **Window-bounds flush on real close:** unmount flush (F-14) is
  code-isolated; closing the actual window inside the 500 ms window was not
  probed (dev launches were process-killed/CDP-driven).
- **`BulkStatusFilter` null wire, live:** serde behavior probe-tested in
  Task 6 (`null` → `All`, `"Finished"` → status, `"All"` → error against the
  untagged enum) and Rust-tested; the rendered drawer was inspected with
  seed data in Task 9, but no live bulk mutation over the null wire was run.
- **`mailto:` in WebView2:** deliberately not exercised (capability denies
  it by Task 1 design; #25d).
- **Template-change live path** (`apply_template_to_upload` from the card
  selector): never exercised in any manual check (Task 7 had no template;
  Task 8/9 manual flows did not drive it). Rust-tested at command level.
- **Native dialogs / browser flows:** template image pickers, sign-in
  browser consent, and real playlist import/auto-set adds need native UI,
  network, and credentials — wiremock/static evidence only (Tasks 8–9).
- **Live failed-upload rendering:** the multiple Rust `upload:finished`
  call sites were source-verified (Task 7 fix); no live failed upload was
  run through the real runner+UI.

### G. Phase 5 — dialogs (full versions)

From the plan’s follow-up list plus Task 6/8 placeholder records. Simple
Phase 4 forms exist where noted; the full C# dialogs do not.

- **PublishAtSchedule editor** (days/time-slots) — Phase 4 has basic fields
  only plus an honest “Edit schedule…” placeholder dialog. Flagged in the
  plan as the hardest remaining piece.
- **DisplayScheduleConfirm** full version (plan list; no Phase 4 counterpart).
- **NewTemplate** full version (Phase 4 simple dialog: name/image/account/
  mode-conditional fields; server defaults are the Task 3 documented shape).
- **CopyTemplate rename dialog** — Phase 4 copies server-side as
  “Copy of …” (`copy_template_impl` takes no name); needs a named-copy
  command variant (§D #42).
- **NewPlaylist** full version — Phase 4 import dialog is a simple form
  (fetch + checklist + account switch); fuller C# `NewPlaylistControl`
  polish remains.
- **NewYouTubeAccount** full dialog — Phase 4 has the name-only create flow
  (`create_account`, Task 8 justified extra).
- **Finished-uploads dialog UI** for a template (command
  `get_template_finished_uploads` exists since Task 3; kebab entry is a
  Phase 5 placeholder dialog in Phase 4).
- **Schedule Overview ribbon dialog** — still honestly disabled from
  Task 6; not wired in Task 8.
- Also carried: About dialog’s bundled `license.rtf`/`privacy.rtf` links
  (omitted in Phase 4 — no bundled-resource opener; Task 6 concern).

### H. Phase 6 — OS integration

From the plan’s follow-up list plus Phase 4 records. None of these run in
Phase 4 (UI controls are session-state-only or honestly disabled where noted):

- **Post-upload action execution** (Close/Sleep/Hibernate/Shutdown/
  FlashTaskbar + postpone-process polling): the status-bar select stores
  session state only; no Rust execution command exists.
- **Automation execution hooks** (`execute_after_each/template/all` paths):
  settings fields persist and validate; nothing executes them. `add_files`
  `consider_automation_dir` defaults false “for Phase 6” (Task 3).
- **FileSystemWatcher auto-import** (automation folder watching → `add_files`):
  not implemented.
- **Taskbar progress reflection:** total-progress % renders as status-bar
  text in Phase 4; no taskbar integration.
- **Auto-set playlists timer:** manual `run_auto_set_playlists` only
  (Task 8 ruling); the 12-hour re-arm, real INF0018 next-run text, and the
  `auto-setting-playlists-changed` emission are Phase 6 (frontend listener
  already exists as a reservation).
- **powercfg verification** of sleep inhibition from an elevated shell
  (§A) — Phase 6 exit condition.

### I. Phase 7β / Phase 8 — distribution and real-data gates

- Real-data β execution of the `PHASE23_REPORT.md` E2E checklist (dedicated
  account/channel; both credential slots; real upload incl. thumbnail+
  playlist; kill-mid-upload resume; quota attribution) — wiring gate
  discharged by Phase 4, execution pending (§A).
- NSIS distribution packaging and NOTICE file (plan follow-up list).
- CI execution of the .NET harness (§A) and MSVC re-verification (§A) as
  distribution gates.

### J. Inherited Phase 1 / Phase 2+3 residuals still open (pointers)

Canonical text in `PHASE1_REPORT.md` §§A–E and `PHASE23_REPORT.md`
§§A–L; not re-litigated here. Phase 4 touched none of them except as noted
in §D (Task 9 triaged the frontend-applicable subset). Still-open groups
include, without limitation: harness-territory shape risks (non-empty dict
real shapes, settings `[]` vs `null`, unknown flag bits, BOM, category
handling — owner CI/hardening); domain/persistence hardening (enum-table
duplication, numeric-string asymmetry, frequency-0/lifted-null pins,
path-normalization, etc. — mostly unassigned); Phase 2+3 typed-error
classification vs C# wrapping and auth/cache/sender/queue hardening items
(owners hardening/Phase 4 where stated there); the **2 pin-pending
`ConstantsTests` cases** (discriminating pins specified in
`PHASE23_REPORT.md` §H); per-upload account/credentials snapshotted at
upload start with settings freely editable mid-session (Phase 2+3 §H asked
Phase 4 to block edits during a session or document it — no Phase 4 record
shows either; carried here as still-open); timing-flake hardening (one
uncaptured 3-failure run at Phase 2+3 Task 10; every run since, including
this report’s fresh 555, is green — names still uncaptured if it recurs);
token-carrying domain/persistence `Debug` conventions (Phase 4 wire DTOs
are sentinel-tested secret-free; the underlying convention item remains as
recorded).

## Conclusion

Phase 4 delivers the complete front-end foundation and main screens for the
Tauri port: single-store startup wiring with retained load outcome, a tracer,
40 secret-free commands (initial state/settings, upload/template/playlist
CRUD + bulk drawer, 1240px image rendering, auth/runner control with
exactly-once session events, account cascade + manual auto-set), and the
full shell/tabbed UI polished through a 15-finding interface pass — all
pinned by 555 green Rust tests, a green frontend build, and live GNU dev
launches covering rendering, IPC persistence across restarts, event-bus
handling, and before/after interface probes. Of the 38 C# cases deferred to
this phase, 8 are now ported as command tests, 6 are retired by the
Tauri-event/GUID-identity design, and 24 remain open — 22 pin-pending test
gaps over landed implementations (including `FirstStart`) and 2 cases
sharing one real code gap (fallback-thumbnail cleanup on upload deletion) —
for 130-case coverage of 92 ported / 12 superseded / 24 deferred /
2 pin-pending. The largest open
risks are unchanged in kind and stated plainly: **no MSVC build has ever
linked**, **no byte of the YouTube layer has been accepted by real Google**,
and **no .NET process has yet read a Rust-written file** — the Phase 7β/8
gates in §I (with the Phase 5 dialogs in §G and Phase 6 OS integration in
§H) are what remain between this foundation and a shippable port.
