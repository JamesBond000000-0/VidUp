# Tauri Phase 7/8 Report — Distribution and Beta Verification (DRAFT)

Status: **draft**. The parity-audit section (§2) and the NOTICE generation
record (§1) are complete as of Task 3 (2026-12-12, base `f014637`). Task 4
completes this report: §3 is the consolidation input for its residuals
rollup, and §4 lists exactly what Task 4 still owes. Nothing in §1–§2 is
re-derived by Task 4; §4's placeholders are the extension points.

Scope of this draft section: documentation only. No Rust, frontend, or C#
code was changed for Task 3.

## 1. NOTICE generation record (Task 3)

Repo-root `NOTICE` was generated mechanically from lockfile metadata:

- Rust: `cargo metadata --format-version 1 --locked --offline` in
  `tauri-app/src-tauri` (exit 0, no network needed; `--offline` recorded
  pre-emptively). Per-package name/version/license extracted, deduplicated
  by name+version: 509 unique packages including the `tauri-app` workspace
  crate itself (VidUp; excluded from the third-party list), so **508 Rust
  components listed**. License expressions reproduced verbatim (dual
  licenses such as `MIT OR Apache-2.0` kept as-is). The only package with
  no license field was the workspace crate itself.
- JavaScript: `tauri-app/package-lock.json` `packages` entries; per-entry
  name/version/license (string form in this lockfile; object form handled
  by the generator), deduplicated by name+version, root (`""`) package
  skipped: **66 JS components listed** of 67 entries, none license-less.

Counts in the committed `NOTICE`: 508 Rust + 66 JS = 574 entries.
Spot-checks performed for this task: Cargo.lock contains 509 `[[package]]`
entries (matches metadata); every NOTICE Rust name+version is present in
Cargo.lock (0 missing); every NOTICE JS name+version+license matches
package-lock.json (0 mismatches); three seeded-random Rust picks verified
in both NOTICE and Cargo.lock: `gobject-sys 0.22.9 — MIT`,
`zerotrie 0.2.5 — Unicode-3.0`, `hyper 1.13.1 — MIT`.

VidUp's own license identification in NOTICE is quoted from repo-root
`license.md` lines 4–10 (Copyright (C) 2020 Drexel Development; GNU Affero
General Public License v3 or later, AGPL-3.0-or-later). NOTICE is a
summary+inventory with an AGPL obligations pointer (Corresponding Source,
§6/§13); the full text remains `license.md` / the installer combined text
`tauri-app/src-tauri/license-combined.txt` from Phase 7b Task 1.

## 2. Parity audit against parent design §5

### 2.1 Method and row counting

Parent design `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md`
§5 ("機能パリティ範囲") lists its minimum traceability scope as **7 bullet
rows** (lines 108–114). The audit table below (§2.3) has exactly **7 data
rows**, one per §5 bullet, in §5 order. Categories, assigned per row as
the *primary* verdict (documented deviations inside a row are named in
its cell and do not change the primary category):

- **Implemented+verified** — phase reports record discriminating tests
  and/or live manual checks for the row's claims.
- **Implemented-unverified** — code exists (per phase reports and spot
  checks), but a named verification gate for this row is still pending.
- **Not implemented** — in-scope claim with no implementation.
- **Superseded/documented-deviation** — the whole row is replaced by
  design. (No §5 row qualifies; mechanism-level supersessions exist at
  C# test-case level only — `ThrottledBufferedStream` 6 cases and
  `EventAggregator` 5 + `ReferencesAreEqual` 1, per PHASE23/PHASE4 —
  and are noted where relevant.)

Evidence base: `PHASE1_REPORT.md`, `PHASE23_REPORT.md`, `PHASE4_REPORT.md`,
`PHASE5A_REPORT.md`, `PHASE5B_REPORT.md`, `PHASE6A_REPORT.md`,
`PHASE6B_REPORT.md`, `PHASE6C_REPORT.md`, `PHASE6D_REPORT.md`; Phase 7a
create-playlist ledger/task reports; current-code spot checks cited per
row. Where a report claim was thin, the row says so rather than upgrading.

### 2.2 Cross-cutting pending gates (not complete; apply to the release as a whole)

These gates are **pending** and are not marked complete anywhere in this
audit, regardless of per-row categories:

- **MSVC-linked release build** — never linked on this machine
  (`link.exe` absent, TOOLCHAIN.md); first MSVC compile/link is the
  Phase 7b CI workflow's first post-push dispatch (Task 2 report).
- **.NET JSON harness execution** — `VidUp.JsonHarness` code-complete,
  never compiled/executed locally (no .NET SDK); CI step authored in
  Task 2, first execution post-push.
- **Real-Google E2E** — no test/contact with Google has ever run
  (wiremock/loopback/fake-auth only); owner dedicated-account E2E plus
  same-client refresh-token continuity on a real-data copy are Phase 7β
  beta-checklist gates.
- **Screen-reader walk** — not reviewed in any phase (structural DOM/CDP
  checks only).
- **Lightness re-measurement** — Phase 0 spike numbers are qualified
  GNU-build measurements (`SPIKE_REPORT.md`); MSVC size/memory
  re-measurement against the current .NET installer remains outstanding.
- **Elevated `powercfg /requests`** — procedure written
  (`PHASE6A_REPORT.md` §Residuals D), not performed.

### 2.3 Audit table (7 rows = parent design §5's 7 rows)

| # | §5 row | Category | Evidence / gaps |
|---|---|---|---|
| 1 | テンプレート (CRUD, image explore/copy/orphan-delete, display+YouTube-default and advanced settings, `#0#` placeholder + `.txt` completion, thumbnail auto-explore, publish-slot conflict avoidance) | **Implemented-unverified** | Implemented: Template domain/commands CRUD+copy (PHASE1 Task 5/6; PHASE4 command tests), display/advanced settings screens (PHASE4, CDP manual checks), image set/clear refcount copy+delete (`set_template_image_impl`; Banner collision/refcount ported TI-2/4/5, fallback refcount TH-08/09), upload-delete fallback cleanup added by `d90afa8` with 4 named tests (PHASE5A §D — closes the PHASE4 TH-17/19 code gap), `#0#`+`.txt` completion (domain/template.rs tests, spot-checked :761ff), thumbnail candidate scan (`find_thumbnail*` domain tests), publish-slot search (`find_free_publish_slot`/`compute_publish_at`, domain/template.rs:132–416, `compute_publish_at_daily_skips_colliding_slots` spot-checked). Unverified: 22 pin-pending image/`FirstStart` command-level test gaps remain open at PHASE6D (TI-1/3/6/7/8, TH-01/02/10/14 fallback add-copy family, TH-16/20 template-delete entry points, etc.; PHASE4 §B list, inherited unchanged through PHASE6D §C) — implementations landed, discriminating command tests owed (hardening). Gate: those pinning tests + §2.2 gates. |
| 2 | アップロード (file add incl. Explorer D&D + folder-watch intake, template estimation, in-app reorder, title/description/tag + file-size validation, language/category/visibility/publish/playlist, queue run/stop, speed-limit setting, remaining-bytes/time stats, crash resume via uploadprogress, quota-error stop) | **Implemented-unverified** | Implemented: add-files + template estimation (folder distance/name match) and list ops (PHASE1 Task 6 tests), D&D/reorder/file-select UI live over CDP (PHASE4 Tasks 6–7), folder-watch intake live-proven end-to-end (PHASE6D Task 3: direct/subfolder/rename-into/locked-retry/resync intakes exactly once; retry-exhaustion/rescan/no-account branches unit-only, stated there), validation limits (domain/upload.rs:21–28 TITLE_LIMIT 100 / DESCRIPTION_LIMIT 5000 / FILE_SIZE_LIMIT 125 GiB, spot-checked, with tests), queue orchestration + stats + chunked resumable sender with 308 resume-query and quota-immediate-stop (PHASE23 Tasks 8–10 wiremock suite; quota tests in youtube/upload.rs spot-checked), crash-resume evaluator 8 cases ported Phase 0→Task 8/9 (PHASE23). Documented deviation: chunked sender supersedes C# single-PUT/`ThrottledBufferedStream` (6 C# cases superseded by design, PHASE23 deviation record; throttle logic ported as 16 pure tests). Unverified: real-Google upload E2E never run (owner beta gate, §2.2); `ConstantsTests` discriminating MB edge still unpinned (stats.rs:13 defines the factor; no test asserts the 1,073,740,808-byte edge — spot-checked); timing-flake residual in queue/throttle tests (PHASE23 §I; PHASE6B first-run flake recorded). Gates: real-Google E2E + §2.2. |
| 3 | 公開スケジュール (daily/weekly/monthly date-based+relative/specific-datetime next-time computation; editor mutual conversion, validation, draft representation) | **Implemented+verified** | Implemented+verified: `Schedule::get_next_date_time` branch port with golden tests (PHASE1 Task 3; ScheduleNextDate/Edge/Copy/MonthRelative/QuarterHour cases inside the 47-case Phase 1 port), PublishAtSchedule editor complete or complete-with-documented-deviation for every frequency with live Task 4 checks (per-frequency edits, server rejection direct+via dialog, shadow rollback, Reset preservation, focus return; PHASE5B), 166 schedule-draft golden assertions green in every fresh run PHASE5B–6D, Schedule Overview month projection (PHASE5A). Documented deviations (PHASE5B, deliberate): validate-before-mutate with ACCEPT disabled (vs C# accept-anyway), mode-conditional monthly missing-entry rule, SpecificDate exemption, Reset SpecificDate re-initialization (C# bug not reproduced). Verified at component level on the GNU suite; §2.2 release gates still apply to the shipped binary/JSON shapes. |
| 4 | YouTube連携 (OAuth sign-in/account add, token cache+refresh, playlist list fetch, post-publish playlist add, thumbnail setting, video public-state query + not-found judgement) | **Implemented-unverified** | Implemented: loopback+PKCE sign-in mechanics vs fake browser/wiremock token endpoint (PHASE23 Task 4; PKCE vector, validation order, timeout/cancel pins), production host-validated opener (`accounts.google.com` only, PHASE4 Task 5), token parser 7/7 ported and token cache incl. concurrent clear/remove (PHASE23 Tasks 3/5), playlist/playlist-item/video query services incl. `items`-null DTO strengthening and already-not-found playlist parity fix `0c60fdf` (PHASE23 Task 6), post-processing `add_to_playlist` + `add_thumbnail` (PHASE23 Task 7), 12-hour auto-set timer (PHASE6A). Unverified: **no real Google contact ever** — PHASE23 states explicit non-claims, PHASE4 records the owner E2E checklist unblocked wiring-wise but never executed; live consent, real token refresh, and same-client continuity for existing users' refreshTokens are owner Phase 7β gates. YouTube playlist *creation* is not this row (see §2.4). Gate: owner real-Google E2E (§2.2). |
| 5 | 自動化 (on completion — per-file/template/overall — launch registered external exe with result JSON; pre/post execution delay; startup cleanup of stale result files) | **Implemented+verified** | Implemented+verified: executor core (single-flight, spacing vs `AutomationExecutionDelayInSeconds`, C# filename/payload rules, recorded-fake tests, automation.rs) and each/template-normal/template-abort/all hook firing from captured `FinishedRecord`s (PHASE6B Tasks 1–2, 11 wiring tests + final-fix-wave absolutize/dedupe pins); startup cleanup of `automationinfo_uploadfinished_*.json` (unit + live restart observation: planted payloads deleted, legit/temp files untouched); live marker-script runs over CDP observed payload contents, `Failed` status casing, `templateName` presence rules, and ≈2.00 s spacing at a 2 s setting (PHASE6B Task 3). Honest limits recorded there and not upgraded: run-1 template-hook marker line absent (payload written; that spawn unproven, runs 2–3 complete), template-abort hook and multi-upload ordering and cross-template dedupe unit-evidenced only (single template seeded live). Documented deviations: captured-vs-live record semantics (snapshot-miss skip), single-argument spawn vs C# unquoted concatenation, `BTreeMap` payload key order. |
| 6 | アップロード後アクション (postpone until target process exits — polling, sleep inhibition, sleep/hibernate, shutdown, taskbar progress + end-of-session flash) | **Implemented-unverified** | Implemented: postpone loop with process-existence polling and snapshot-failure-keeps-waiting ruling, per-action dispatch (None/FlashTaskbar/Close/Sleep/Hibernate/Shutdown) behind recording fakes, gate suppression when no data was sent, spawn-after-teardown ordering (PHASE6C Tasks 1–4 + final fix wave; live: real StatusBar select + postpone checkbox + persisted process name + clean exit over CDP), sleep inhibition held by dedicated-thread `SetThreadExecutionState` owner per session (PHASE6A), Rust-driven taskbar progress on every session exit path (PHASE6A; live Wry calls exercised). Documented deviation: FlashTaskbar is the faithful C# `Paused@100` mapping, not a Win32 flash/attention API. Unverified: the flash itself and every Sleep/Hibernate/Shutdown/Close dispatch were **never fired live** (by design; unit-evidenced with fakes, PHASE6C Task 4 honesty limits), taskbar bar never visually observed at a non-zero percentage (PHASE6A), OS-level sleep effect unproven pending elevated `powercfg /requests` (PHASE6A §Residuals D procedure, §2.2). Gates: elevated powercfg + human desktop visual/dispatch check (beta checklist). |
| 7 | 設定・基盤 (window position/size persistence, trace log with max-5 rotation, language-filter list incl. Japanese (Culture list), custom API credentials, corrupt-JSON `.bak` recovery + notification, 250 ms debounce save) | **Implemented-unverified** | Implemented: bounds hand-save via settings patch (500 ms debounced; PHASE4 deviation record — no window-state plugin; real-close flush unprobed), tracer with prune-to-5 (TracerTests 3/3 ported PHASE4), embedded 605-entry culture list + `get_cultures` (PHASE4 Task 2; provenance caveat: generated offline 2026-12-11 from this machine's PowerShell `[CultureInfo]::GetCultures`, may differ on other Windows/.NET versions), custom-credentials resolution + custom token slot (PHASE23 Task 4/5 tests; secrets never leave Rust), `.bak` salvage/repair-flag loading with all 11 fixture dirs load-verified (PHASE1 Task 8; BrokenJson dirs load/salvage-verified only), 250 ms trailing debouncer (persistence/debounce.rs:19 `DEBOUNCE_DELAY`, spot-checked, with timing tests), first-write timestamped backup gate (PHASE23 Task 1). Unverified: bidirectional .NET↔Rust JSON compatibility — harness never executed, incl. the deferred Rust sample-generator for populated dict shapes (PHASE1 Residuals A; §2.2 CI gate); `FirstStart` fresh-storage case among the 22 pin-pending gaps (row 1); screen-reader walk (§2.2); About-dialog bundled `license.rtf`/`privacy.rtf` links still omitted (PHASE4 §G, still open at PHASE6D — Task 1's installer combined text does not close the in-app links). Gates: CI harness first run + SR walk. |

### 2.4 Out-of-parity new feature: playlist creation on YouTube (Phase 7a)

Not a §5 row: parent §5 row 4 covers playlist *list fetch* and
*post-publish add* only. Creating a playlist on YouTube has no C#
precedent (owner-approved new feature, distribution design §4.1;
PHASE5A/5B/6A–6D recorded it as unimplemented-but-not-parity-debt).
Classification at HEAD `f014637`: **Implemented-unverified** (not parity
debt). Evidence: service+command `28feab0` (wiremock tests for
success/quota ERR0016/auth ERR0015/blank-title/missing-account/duplicate;
full suite 706 green at Task 1), create dialog `80be811` (CDP manual:
default `private`, ERR0015 branch shown inline with dialog open, focus
return after Cancel; success path wiremock-only — no real account),
Escape busy-guard fix wave `e08b9f5` (code-inspection evidence, no live
race claim). Real-Google create E2E joins the §2.2 beta gate. Phase 7a
ledger CARRY minors are in §3.3.

### 2.5 Audit verdict

Row-count check: parent design §5 = **7 rows**; audit table §2.3 = **7
rows**. Verdicts by category: Implemented+verified **2** (rows 3, 5);
Implemented-unverified **5** (rows 1, 2, 4, 6, 7); Not implemented **0**;
Superseded-as-whole-row **0** (documented deviations inside rows 2, 3,
5, 6 named in their cells).

Distribution consequence, stated precisely: there is **no in-scope §5
row that is not implemented**, so the §5-audit distribution-stop
condition (未対応 = stop) is not triggered by an unimplemented row.
Formal (Phase 8) release nevertheless remains blocked until the §2.2
pending gates pass — MSVC-linked release + harness first execution (CI
dispatch), real-Google E2E and token continuity (owner beta), SR walk,
lightness re-measurement, elevated `powercfg` — because rows 1, 2, 4, 6,
7 each carry a named unverified gate. The Phase 7β prerelease +
owner beta checklist (Task 4) is the mechanism designed to close those
gates; this audit does not claim them closed.

Known sub-gaps carried inside verified/unverified rows (evidence, not
upgraded): reset-to-template has no `Account` attribute variant
(`UploadTemplateAttribute`, commands.rs:456–467, spot-checked at HEAD;
PHASE4 §C backend gap, inherited unchanged through PHASE6D) and there is
no `thumbnail_exists` DTO field for the C#-style thumbnail-missing
warning (PHASE4 §C). Both are recorded here so Task 4's final rollup
triages them explicitly; neither maps to a §5 bullet verbatim, and the
audit does not silently count them as covered.

## 3. Residuals / audit-input consolidation (Task 4 input)

Phase 7b ledger deferred minors so far, consolidated verbatim from
`.superpowers/sdd/2026-12-11-vidup-tauri-phase7b-distribution/progress.md`
(Task 1 line 30, Task 2 line 33) for final-review triage in Task 4:

- **Task 1** (`22cbb09`, bundle config): Cargo.toml version left `0.1.0`
  (provably harmless fallback-only; optional bump); App.tsx stale doc
  example "VidUp 0.1.0"; icon.png 512px upscale softness (immaterial);
  license txt angle-bracket URL retained — final review to triage.
- **Task 2** (`f014637`, CI workflow): harness JSON output log-visible
  not machine-asserted (counts/reserialize flags; exit 0 covers repaired
  loads — shape regression could pass); vacuous-pass if fixture
  enumeration ever returns zero dirs (add count guard); `rust-toolchain@
  stable` mutable ref + node `"20"` float vs lockfile engines
  ^20.19/>=22.12 (pin SHA + explicit node line opportunistically) —
  final review to triage. Task 2 also recorded: no live dispatch yet
  (post-push first run; §2.2).
- **Task 1 schema note** (Task 1 report §3/§9, review-clean): brief
  wording placed `licenseFile` under `bundle.windows.nsis`; the
  installed CLI 2.13.0 schema places it at `bundle.licenseFile`, where
  it was set. First bundler validation is CI `tauri build`.

Earlier-phase CARRY inputs relevant to this audit (canonical text stays
in the phase reports; Task 4 rolls these up, this draft does not
re-derive): the 22 pin-pending image/`FirstStart` gaps and 2
`ConstantsTests` pins (§2.3 rows 1–2); Phase 4 §C backend gaps
(reset-to-template `Account` variant, `thumbnail_exists` DTO,
`StatusInformationView` quota/auth classification, playlist id-only
identity); About-dialog bundled-resource links; culture-list provenance
variance; per-phase triage facets in PHASE6A §A (9), PHASE6B §A,
PHASE6C §A (5 open), PHASE6D §A (5 open/carried of 6 facets), inherited
by pointer in PHASE6D §C.

### 3.3 Phase 7a CARRY inputs (create-playlist)

From the Phase 7a ledger final review (all CARRY with named owners, no
Critical): duplicate-id create view carries the request title while the
graph keeps the pre-existing registration (next commands.rs touch);
resource-endpoint 401 → `Err(Http)` parity behavior unpinned by test
(token-endpoint 401 pinned; next playlists.rs touch); displayed account
name reads the live prop rather than the snapshotted submit guid (next
dialog touch; backend rejects inline, no wrong-channel risk). The
Escape busy-guard FIX-BEFORE-PUSH item was closed by `e08b9f5`.

## 4. What Task 4 still owes (extension points — do not rewrite §1–§3)

- Fresh verification totals for the final HEAD (cargo test GNU suite,
  harness/draft assertions, `npm run build`) replacing the per-phase
  historical counts quoted above.
- Manual-check rollup across phases (CDP live records PHASE4–6D + 7a)
  and the final residual triage of §3 items.
- Beta checklist companion (`BETA_CHECKLIST.md`, Task 4): owner steps
  for Secrets registration, first CI dispatch, prerelease tag,
  real-data-copy verification (token continuity, first-write backup,
  WPF rollback, elevated `powercfg`), closing the §2.2 gates row by row.
- Final distribution verdict restated against the then-current gate
  states (this draft's §2.5 verdict stands unless Task 4 evidence
  changes it; any change must cite the new evidence).
