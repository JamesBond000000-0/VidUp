# Tauri Phase 7/8 Report — Distribution and Beta Verification

Status: **complete as of Phase 7b Task 4 (2026-12-12, base `961fdf8`)**.
§1 (NOTICE generation record) and §2 (parity audit) were completed by
Task 3; Task 4 added the fresh verification run and filled §4 (manual/CI
evidence status, consolidated residuals, Phase 7a outcome pointer,
unchanged gates, final verdict) and applied the Task 3 review's wording
fixes (§2.3 rows 3 and 5, §2.5 sub-gap adjudication, §3 numbering).
§§1–2 evidence is not re-derived by Task 4; corrections there are
wording-only and cite their sources.

Scope: documentation only. No Rust, frontend, or C# code was changed for
Tasks 3–4 of Phase 7b (verified: the `e08b9f5..961fdf8` diff touches no
`.rs` file — bundle config, icons, license text, CI workflow, NOTICE,
and reports/docs only).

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

- **MSVC-linked release build** — **closed by first CI run**
  (2026-12-12, run 48978442946 on tag `tauri-v1.17.1-beta.1`:
  MSVC `cargo test` + NSIS `tauri build` green; never linked on this
  machine locally, `link.exe` absent, TOOLCHAIN.md).
- **.NET JSON harness execution** — **closed by the same first CI run**
  (harness compiled and executed green over copies of all 11 fixture
  dirs; never compiled/executed locally, no .NET SDK).
- **Real-Google E2E** — no test/contact with Google has ever run
  (wiremock/loopback/fake-auth only); owner dedicated-account E2E plus
  same-client refresh-token continuity on a real-data copy are Phase 7β
  beta-checklist gates.
- **Screen-reader walk** — not reviewed in any phase (structural DOM/CDP
  checks only).
- **Lightness re-measurement** — Phase 0 spike numbers are qualified
  GNU-build measurements (`SPIKE_REPORT.md`); MSVC installer **size**
  is now measured (first CI artifact `VidUp_1.17.1_x64-setup.exe`,
  3,951,356 bytes) but memory/startup re-measurement against the
  current .NET installer remains outstanding.
- **Elevated `powercfg /requests`** — procedure written
  (`PHASE6A_REPORT.md` §Residuals D), not performed.

### 2.3 Audit table (7 rows = parent design §5's 7 rows)

| # | §5 row | Category | Evidence / gaps |
|---|---|---|---|
| 1 | テンプレート (CRUD, image explore/copy/orphan-delete, display+YouTube-default and advanced settings, `#0#` placeholder + `.txt` completion, thumbnail auto-explore, publish-slot conflict avoidance) | **Implemented-unverified** | Implemented: Template domain/commands CRUD+copy (PHASE1 Task 5/6; PHASE4 command tests), display/advanced settings screens (PHASE4, CDP manual checks), image set/clear refcount copy+delete (`set_template_image_impl`; Banner collision/refcount ported TI-2/4/5, fallback refcount TH-08/09), upload-delete fallback cleanup added by `d90afa8` with 4 named tests (PHASE5A §D — closes the PHASE4 TH-17/19 code gap), `#0#`+`.txt` completion (domain/template.rs tests, spot-checked :761ff), thumbnail candidate scan (`find_thumbnail*` domain tests), publish-slot search (`find_free_publish_slot`/`compute_publish_at`, domain/template.rs:132–416, `compute_publish_at_daily_skips_colliding_slots` spot-checked). Unverified: 22 pin-pending image/`FirstStart` command-level test gaps remain open at PHASE6D (TI-1/3/6/7/8, TH-01/02/10/14 fallback add-copy family, TH-16/20 template-delete entry points, etc.; PHASE4 §B list, inherited unchanged through PHASE6D §C) — implementations landed, discriminating command tests owed (hardening). Gate: those pinning tests + §2.2 gates. |
| 2 | アップロード (file add incl. Explorer D&D + folder-watch intake, template estimation, in-app reorder, title/description/tag + file-size validation, language/category/visibility/publish/playlist, queue run/stop, speed-limit setting, remaining-bytes/time stats, crash resume via uploadprogress, quota-error stop) | **Implemented-unverified** | Implemented: add-files + template estimation (folder distance/name match) and list ops (PHASE1 Task 6 tests), D&D/reorder/file-select UI live over CDP (PHASE4 Tasks 6–7), folder-watch intake live-proven end-to-end (PHASE6D Task 3: direct/subfolder/rename-into/locked-retry/resync intakes exactly once; retry-exhaustion/rescan/no-account branches unit-only, stated there), validation limits (domain/upload.rs:21–28 TITLE_LIMIT 100 / DESCRIPTION_LIMIT 5000 / FILE_SIZE_LIMIT 125 GiB, spot-checked, with tests), queue orchestration + stats + chunked resumable sender with 308 resume-query and quota-immediate-stop (PHASE23 Tasks 8–10 wiremock suite; quota tests in youtube/upload.rs spot-checked), crash-resume evaluator 8 cases ported Phase 0→Task 8/9 (PHASE23). Documented deviation: chunked sender supersedes C# single-PUT/`ThrottledBufferedStream` (6 C# cases superseded by design, PHASE23 deviation record; throttle logic ported as 16 pure tests). Unverified: real-Google upload E2E never run (owner beta gate, §2.2); `ConstantsTests` discriminating MB edge still unpinned (stats.rs:13 defines the factor; no test asserts the 1,073,740,808-byte edge — spot-checked); timing-flake residual in queue/throttle tests (PHASE23 §I; PHASE6B first-run flake recorded). Gates: real-Google E2E + §2.2. |
| 3 | 公開スケジュール (daily/weekly/monthly date-based+relative/specific-datetime next-time computation; editor mutual conversion, validation, draft representation) | **Implemented+verified** | Implemented+verified: `Schedule::get_next_date_time` branch port with golden tests (PHASE1 Task 3; ScheduleNextDate/Edge/Copy/MonthRelative/QuarterHour cases inside the 47-case Phase 1 port), PublishAtSchedule editor complete or complete-with-documented-deviation for every frequency with live Task 4 checks (per-frequency edits, server rejection direct+via dialog, shadow rollback, Reset preservation, focus return; PHASE5B — with the recorded limit that the monthly **date-based** slot path was not separately driven live in PHASE5B Task 4a: the mode switch + relative activation were, while date-based slot editing rests on the 166 assertions + Task 3 inspection), 166 schedule-draft golden assertions green in every fresh run PHASE5B–6D and again in the Phase 7b Task 4 fresh run (§4.1), Schedule Overview month projection (PHASE5A). Documented deviations (PHASE5B, deliberate): validate-before-mutate with ACCEPT disabled (vs C# accept-anyway), mode-conditional monthly missing-entry rule, SpecificDate exemption, Reset SpecificDate re-initialization (C# bug not reproduced). Verified at component level on the GNU suite; §2.2 release gates still apply to the shipped binary/JSON shapes. |
| 4 | YouTube連携 (OAuth sign-in/account add, token cache+refresh, playlist list fetch, post-publish playlist add, thumbnail setting, video public-state query + not-found judgement) | **Implemented-unverified** | Implemented: loopback+PKCE sign-in mechanics vs fake browser/wiremock token endpoint (PHASE23 Task 4; PKCE vector, validation order, timeout/cancel pins), production host-validated opener (`accounts.google.com` only, PHASE4 Task 5), token parser 7/7 ported and token cache incl. concurrent clear/remove (PHASE23 Tasks 3/5), playlist/playlist-item/video query services incl. `items`-null DTO strengthening and already-not-found playlist parity fix `0c60fdf` (PHASE23 Task 6), post-processing `add_to_playlist` + `add_thumbnail` (PHASE23 Task 7), 12-hour auto-set timer (PHASE6A). Unverified: **no real Google contact ever** — PHASE23 states explicit non-claims, PHASE4 records the owner E2E checklist unblocked wiring-wise but never executed; live consent, real token refresh, and same-client continuity for existing users' refreshTokens are owner Phase 7β gates. YouTube playlist *creation* is not this row (see §2.4). Gate: owner real-Google E2E (§2.2). |
| 5 | 自動化 (on completion — per-file/template/overall — launch registered external exe with result JSON; pre/post execution delay; startup cleanup of stale result files) | **Implemented+verified** | Implemented+verified: executor core (single-flight, spacing vs `AutomationExecutionDelayInSeconds`, C# filename/payload rules, recorded-fake tests, automation.rs) and each/template-normal/template-abort/all hook firing from captured `FinishedRecord`s (PHASE6B Tasks 1–2, 11 wiring tests + final-fix-wave absolutize/dedupe pins); startup cleanup of `automationinfo_uploadfinished_*.json` (unit + live restart observation: the planted fake **and all 9 legit payloads from prior sessions deleted** — legit-payload deletion at startup is C# parity per PHASE6B; only the marker script (outside the data dir) and the store JSONs were untouched); live marker-script runs over CDP observed payload contents, `Failed` status casing, `templateName` presence rules, and ≈2.00 s spacing at a 2 s setting (PHASE6B Task 3). Honest limits recorded there and not upgraded: run-1 template-hook marker line absent (payload written; that spawn unproven, runs 2–3 complete), template-abort hook and multi-upload ordering and cross-template dedupe unit-evidenced only (single template seeded live). Documented deviations: captured-vs-live record semantics (snapshot-miss skip), single-argument spawn vs C# unquoted concatenation, `BTreeMap` payload key order. |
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

Known sub-gaps carried inside rows (evidence, not upgraded), with their
§5 mapping adjudicated here (Task 4, superseding the draft's
"no §5 bullet verbatim" shorthand):

- **Reset-to-template `Account` variant missing** — maps to **row 1**
  (テンプレート: copy/edit family). Resetting an upload's fields to
  its template's values is template-copy/edit behaviour at upload
  level; C#'s account reset (`CopyYoutubeAccountFromTemplate`)
  is unexpressible because `UploadTemplateAttribute` has no
  `Account` variant (`UploadTemplateAttribute`, commands.rs:456–467
  at Task 3 spot-check; PHASE4 §C backend gap, inherited unchanged
  through PHASE6D; the other reset attributes exist and are wired).
  Adjudication: this sub-gap sits **inside** row 1's scope, so row
  1's Implemented-unverified category already carries it — it is
  part of why row 1 is not verified, not a separate unimplemented
  row and not counted as covered.
- **No `thumbnail_exists` DTO field** — maps to the **row 1
  thumbnail / row 2 upload-presentation** area (closest §5 homes:
  row 1's thumbnail handling and row 2's per-upload display/validation).
  `UploadView` exposes video `file_exists`/`file_length` only, so
  the C#-style thumbnail-missing warning cannot be reproduced
  (PHASE4 §C). Adjudication: a display-warning sub-feature inside
  rows 1–2, both already Implemented-unverified for other named
  gates; it changes no row category, is not a separate §5 row, and
  is not counted as covered.

Neither sub-gap is an unimplemented §5 row, so the distribution
verdict above is unchanged; both remain explicit hardening items
in the §3 rollup.

## 3. Residuals consolidation (final-review triage input)

Task 4 recount: every Phase 7b ledger deferred-minor line below was
cross-checked line-by-line against
`.superpowers/sdd/2026-12-11-vidup-tauri-phase7b-distribution/progress.md`
(Task 1 line 30, Task 2 line 33, Task 3 line 36, Task 4 line 39) and
consolidated here verbatim in substance; §4.3 restates their
dispositions.

### 3.1 Phase 7b ledger deferred minors (Tasks 1–4)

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
- **Task 3** (`961fdf8`, NOTICE + parity audit): five wording nits
  deferred to Task 4 absorption (ledger line 36) — (a) row 5
  payload-deletion misstatement, (b) row 3 monthly-date-based live
  gap parenthetical, (c) §2.5 sub-gap mapping adjudication,
  (d) NOTICE footer full-resolution scope
  sentence, (e) §3 heading numbering (letters follow ledger line 36
  order). Disposition in Task 4: (a), (b), (c), (e) fixed in this
  completion
  (rows 3/5, §2.5, this §3 numbering); (d) left as-is by ruling —
  the scope sentence lives in `NOTICE` itself (the VidUp license
  section, NOTICE lines 31–33: "summary and third-party inventory
  only; it is not a copy of either license"), NOTICE totals are
  unchanged (508+66=574), and no
  totals line changed, so `NOTICE` was not touched.
- **Task 1 schema note** (Task 1 report §3/§9, review-clean): brief
  wording placed `licenseFile` under `bundle.windows.nsis`; the
  installed CLI 2.13.0 schema places it at `bundle.licenseFile`, where
  it was set. First bundler validation is CI `tauri build`.
- **Task 4** (`f68c947`, fix round `6f5e2d2`): ledger-line-39 minors
  — manual-check chronology ambiguity ((a) return-to-None then
  (b) "With FlashTaskbar selected" without the re-selection step
  stated); real-settings baseline SHA256 truncated + temp driver
  evidence deleted (inherent provenance limit, disclosed); citation
  nits (launch call site :4756-era → current :5457; facet 4 should
  cite both production `AppState` constructions `lib.rs:234-235` +
  `:263-264`) — final review to triage (see §4.3).

### 3.2 Earlier-phase CARRY inputs (by pointer)

Canonical text stays in the phase reports (inherited unchanged; this
report does not re-derive them): the 22 pin-pending image/`FirstStart` gaps and 2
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

## 4. Task 4 completion — fresh verification, evidence status, verdict

### 4.1 Fresh verification run (2026-12-12, HEAD `961fdf8` before this report commit)

Procedure per `tauri-app/TOOLCHAIN.md` (GNU+MinGW, shell-only;
nothing committed). This machine's canonical winlibs tree is stripped
(no `ld.exe`), so the restored full tree used since Phase 6d was
prepended to PATH, exactly as recorded in `PHASE6D_REPORT.md`:

```powershell
# from tauri-app/src-tauri/
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs-full\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 679 tests
test result: ok. 679 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 679 + 0 + 18 + 9 + 0 = **706 passed**, by suite: lib 679,
bin 0, `tests/domain_scenarios.rs` 18, `tests/task5_events.rs` 9,
doc-tests 0.

Frontend (from `tauri-app/`):

```powershell
node --experimental-strip-types scripts/schedule-draft-assertions.mjs
npm run build
```

- Schedule-draft golden assertions: **166 checks passed**, exit 0
  (unchanged since Phase 5b; neither 7a nor 7b touched draft logic).
- `npm run build` (`tsc && vite build`): **exit 0**, 2246 modules
  transformed. Only warning: the pre-existing
  `INEFFECTIVE_DYNAMIC_IMPORT` notice for `@tauri-apps/plugin-dialog`.

Reconciliation by name: **706 = 7a-end floor, delta 0 in Phase 7b.**
Phase 7b Tasks 1–3 added no Rust tests (their diff `e08b9f5..961fdf8`
contains no `.rs` file: `tauri.conf.json`, icons, license-combined
text, `package.json`/`package-lock.json` version fields,
`.github/workflows/tauri-release.yml`, `NOTICE`, and this report).
Against the Phase 6d fresh run (693 = 666 lib + 18 + 9), the +13 is
entirely Phase 7a create-playlist (§4.4): 6 command tests
(`create_youtube_playlist_success_posts_registers_and_persists`,
`_quota_maps_err0016_without_registering`,
`_auth_maps_err0015_without_registering`,
`_blank_title_errs_before_any_http`,
`_missing_account_errs_before_http`,
`_duplicate_response_id_registers_once`; commands.rs), 4 service
tests (`create_playlist_success_posts_snippet_status_and_returns_server_id_and_title`,
`create_playlist_quota_403_carries_err0016`,
`create_playlist_auth_failure_carries_err0015`,
`create_playlist_non_quota_500_is_err`; youtube/playlists.rs), and
3 DTO tests (`playlist_privacy_wire_values_are_the_lowercase_api_values`,
`playlist_create_request_serializes_snippet_and_status`,
`playlist_create_response_parses_id_and_snippet_title`;
youtube/dto.rs) — all in `28feab0`; the 7a dialog tasks (`80be811`,
`e08b9f5`) changed no Rust. 666 + 13 = 679 ✓. The +1 frontend module
vs Phase 6d (2245 → 2246) is the 7a create-playlist dialog.

Commit inventory for Phase 7b, verified against `git log`:
`22cbb09` "feat(tauri): productize bundle configuration for
distribution" (Task 1), `f014637` "ci(tauri): add Windows release
workflow" (Task 2), `961fdf8` "docs: add NOTICE and parity audit
inventory" (Task 3), and this commit (Task 4). Phase 7a commits:
`28feab0`, `80be811`, `e08b9f5` (§4.4).

### 4.2 Manual and CI evidence status

Manual (live) evidence rollup, unchanged by Task 4 and not upgraded:
CDP live records in PHASE4 (frontend/command wiring), PHASE5A/5B
(dialogs incl. schedule editor — with the row-3 monthly-date-based
limit now stated in §2.3), PHASE6A (session OS, real
`SetThreadExecutionState` lifecycle vs real OS; elevated
`powercfg` not performed), PHASE6B (automation hooks: 3 marker
sessions + spacing + restart cleanup), PHASE6C (post-upload actions
live wiring; flash/Sleep/Hibernate/Shutdown dispatches never fired
live), PHASE6D (folder watching: 7-step/5-intake live pass), and
Phase 7a (`80be811` CDP manual: default `private`, ERR0015 inline,
focus return; success path wiremock-only). Canonical text stays in
those reports; this report adds no new live claim.

CI evidence — **first live run recorded (2026-12-12)**: the
`tauri-release` workflow (`f014637`) ran on the `tauri-v1.17.1-beta.1`
tag push (run 48978442946, conclusion `success`): MSVC `cargo test`,
.NET JSON harness over fixture copies, and NSIS `tauri build` all
passed, producing prerelease asset `VidUp_1.17.1_x64-setup.exe`
(3,951,356 bytes; https://github.com/JamesBond000000-0/VidUp/releases/tag/tauri-v1.17.1-beta.1).
`workflow_dispatch` from the feature branch returns 404 by design
(the workflow is not on the default branch yet), so the tag trigger
was used for the first run. The §2.2 gates **MSVC-linked release
build** and **.NET JSON harness execution** are closed by this run.
Every other §2.2 gate (real-Google E2E, screen-reader walk,
lightness memory/startup re-measurement, elevated `powercfg`)
remains pending, now with owner procedures in `BETA_CHECKLIST.md`
(repo root, Task 4).

### 4.3 Residuals consolidated — final-review triage input

All Phase 7b ledger deferred minors, by task (recount vs
`progress.md` lines 30/33/36/39 done for this section; dispositions are
triage input for the final review, not closures unless stated):

- **Task 1** (`22cbb09`): Cargo.toml version left `0.1.0` (handled
  as provably harmless fallback-only; optional bump); App.tsx stale
  doc example "VidUp 0.1.0"; icon.png 512px upscale softness
  (immaterial); license txt angle-bracket URL retained. Plus the
  schema note (§3.1): `licenseFile` sits at `bundle.licenseFile`
  per the installed CLI 2.13.0 schema, not under
  `bundle.windows.nsis` as the brief worded it — first bundler
  validation is the CI `tauri build` (§4.2).
- **Task 2** (`f014637`): harness JSON output is log-visible, not
  machine-asserted (counts/reserialize flags; exit 0 covers repaired
  loads, so a shape regression could pass); vacuous-pass if fixture
  enumeration ever returns zero dirs (add a count guard);
  `rust-toolchain@stable` mutable ref + node `"20"` float vs
  lockfile engines ^20.19/>=22.12 (pin SHA + explicit node line
  opportunistically). Plus the recorded fact: no live dispatch yet
  (§4.2).
- **Task 3** (`961fdf8`): wording nits (a)–(e) in ledger-line-36
  order ((d) = NOTICE scope sentence, (e) = §3 heading numbering) —
  (a), (b), (c), (e) fixed by
  this Task 4 completion (§2.3 rows 3/5, §2.5, §3 numbering);
  (d) verified no-op: the scope sentence is in `NOTICE` lines 31–33
  (VidUp license section, not the Generation method footer) and its
  totals (508 Rust + 66 JS = 574) are unchanged, so
  `NOTICE` is untouched.
- **Task 4** (`f68c947`, fix round `6f5e2d2`): ledger-line-39 minors
  — manual-check chronology ambiguity in an earlier phase report
  ((a) return-to-None then (b) "With FlashTaskbar selected" without
  the re-selection step stated); real-settings baseline SHA256
  truncated + temp driver evidence deleted (inherent provenance
  limit, disclosed); citation nits (launch call site :4756-era →
  current :5457; facet 4 should cite both production `AppState`
  constructions `lib.rs:234-235` + `:263-264`). Disposition: final
  review to triage (provenance/citation facets carried to the
  Phase 7β evidence procedure); none marked complete here.

Carried by pointer (§3.2–§3.3), unchanged: the 22 pin-pending
image/`FirstStart` gaps and 2 `ConstantsTests` pins; Phase 4 §C
backend gaps incl. the two adjudicated in §2.5; About-dialog
bundled-resource links; culture-list provenance variance; PHASE6A
§A (9 facets), PHASE6B §A, PHASE6C §A (5 open), PHASE6D §A
(5 open/carried of 6); Phase 7a CARRY ×3 (§3.3); and all §2.2
cross-cutting gates (§4.5). Nothing in §§1–3 marks any of these
complete.

### 4.4 Phase 7a outcomes (pointer — create-playlist delivered)

Phase 7a (Plan A) is complete: service+command `28feab0` (13 tests,
§4.1; suite 706 green at its Task 1), create dialog `80be811`
(CDP manual recorded in §2.4), Escape busy-guard fix wave `e08b9f5`
(closes the 7a final review's FIX-BEFORE-PUSH; code-inspection
evidence, no live race claim). Evidence of record is the Phase 7a
ledger (`.superpowers/sdd/2026-12-11-vidup-tauri-phase7a-create-playlist/progress.md`)
and its task reports, summarised in §2.4 above. Classification
stands: **Implemented-unverified**, not parity debt; real-Google
create E2E is a beta-checklist step (`BETA_CHECKLIST.md` §4.4 /
step 4.4), and its 3 CARRY minors are in §3.3.

### 4.5 Unchanged gates restated and final distribution verdict

Gates unchanged by Tasks 3–4 (restated from §2.2; MSVC/harness since
closed by the first CI run recorded in §4.2 — this report commit
postdates that run): MSVC-linked release build (**closed** by run
48978442946, §4.2); .NET JSON harness first execution (**closed**,
same run); real-Google E2E
incl. create-playlist smoke and same-client token continuity
(owner beta, `BETA_CHECKLIST.md` steps 4.3–4.4); screen-reader walk
(not done); lightness re-measurement under MSVC (outstanding);
elevated `powercfg /requests` (procedure in `PHASE6A_REPORT.md`
§Residuals D, reproduced in `BETA_CHECKLIST.md` step 5; not
performed).

Final verdict (unchanged from §2.5; Task 4 evidence — fresh totals
706/166/build-green, §4.2–§4.4 — changes no gate state): the §5
audit has **0 rows not implemented**, so the audit distribution-stop
condition is not triggered by an unimplemented row; **formal
(Phase 8) release remains blocked** until the §2.2/§4.5 gates pass
or are explicitly accepted. The Phase 7β mechanism is now fully
prepared: productized bundle config (`22cbb09`), CI workflow
(`f014637`, first dispatch post-push), `NOTICE` + this audit
(`961fdf8`), and the owner beta checklist (`BETA_CHECKLIST.md`,
this commit). This report claims no gate closed that the beta has
not yet run.
