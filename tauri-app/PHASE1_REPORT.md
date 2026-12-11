# Tauri Phase 1 Report — Domain, Persistence, and Coverage Matrix

Date: 2026-12-10
Branch: `feat/tauri-phase0-spike` (continued from Phase 0; Phase 1 base `5564fac`, last Phase 1 code commit `21d6957`)
Scope of this report: documentation only. No Rust or C# code was changed for this report.

## Executive summary

- Phase 1 Tasks 1–10 are code-complete and review-clean per the SDD ledger (`progress.md`). Task 10 (the .NET bidirectional-compatibility harness) is **code-complete but not compiled or executed** — this machine has no .NET SDK, and the ledger ruling accepts code-only delivery with execution deferred to CI/beta. Bidirectional JSON compatibility therefore remains **unverified** until that deferred execution happens. This report states that plainly rather than treating harness code as evidence.
- Fresh full Rust suite for this report (GNU+MinGW procedure in `tauri-app/TOOLCHAIN.md`): **257 passed, 0 failed** (239 lib + 0 bin + 18 integration + 0 doc-tests). See “Fresh verification run”.
- C# executed-test recount for this report: **130 cases** (123 `[Test]` methods + 7 `[TestCase]` parameters; arithmetic in “Recount”). The design document’s “126” figure is superseded by this recount.
- Coverage of those 130 cases: **15 ported in Phase 0, 47 ported in Phase 1, 68 deferred** to later phases (Phase 2: 18, Phase 3: 12, Phase 4: 38, including 2 explicitly skipped BasicTests cases). Arithmetic: 15 + 47 + 18 + 12 + 38 = 130.
- Fixtures: all **11/11** `VidUp.Test/TestConfigs` directories had their Task 8 load expectations verified. Write-back (Task 7 DTO round-trips and Task 9 scenario persistence) is verified for the 4 normal fixture dirs; the 7 BrokenJson dirs are load/salvage-verified only, and full .NET↔Rust bidirectional rewrite remains harness-deferred.
- Every deferred minor recorded in the ledger is rolled into “Residuals” below, grouped by theme.

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`:

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0):

```text
running 239 tests
test result: ok. 239 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 239 + 0 + 18 + 0 = **257 passed**. This matches the Task 9 controller re-run recorded in the ledger (239 lib + 18 integration) and the Task 9 report’s final full-suite result; Task 10 added C# harness files only and no Rust tests.

## Phase 1 task inventory (all numbers trace to task reports / ledger)

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `61b4d4a` | Domain enums with dual serde, `ScheduleTime`, `MonthRelativeCombination` | 45 passed |
| 2 | `5953bed` | `Schedule` struct (23 JSON keys) and serde shape | 54 passed (45 + 9) |
| 3 | `f9ffa63` | `Schedule::get_next_date_time` branch-by-branch port | 77 passed |
| 4 | `ec6d5ad`, fix `c4ff8ab` | Schedule editing validation and copy semantics; fix matches C# weekly fill + verbatim slot-0 message | 93 passed, 94 after fix round |
| 5 | `f35ce6a` | Domain models (`YoutubeAccount`, `Playlist`, `Template`, `Upload`, `StatusInformation`, `AutomationSettings`, `Category`, `UserSettings`) | 108 passed |
| 6 | `e327f7c`, fix `0e84aff` | Upload/template domain behaviors and list operations; fix round closes file-size gate and schedule-progress `now` clamp | 166 passed, 171 after fix round |
| 7 | `3a39dcf`, fix `fec956d` | Persistence DTOs, atomic writer, save path; fix round accepts offset datetimes in `Schedule` and resolves Documents known folder | 211 passed, 214 after fix round |
| 8 | `f9f2b49`, fix `61d6121` | Content loading with relinking, salvage layers, repair flags, debounced save, settings load; fix round adds synchronous fallback when no debouncer is attached | 236 passed, 237 after fix round |
| 9 | `03a0eb3` | Basic domain scenario integration tests (`tests/domain_scenarios.rs`, 18 tests) plus `ContentGraph` list/pool glue in `save.rs` | 239 lib + 18 integration = 257 |
| 10 | `21d6957` | .NET JSON compatibility harness (`VidUp.JsonHarness/Program.cs`, `.csproj`); **not compiled/executed** (no SDK) | unchanged (257; no Rust changes) |
| 11 | this report | `PHASE1_REPORT.md` (coverage matrix, harness status, residuals) | fresh run above: 257 passed |

Notes on counts beyond C# cases: several tasks added Rust-only edge tests with no 1:1 C# counterpart (e.g. Phase 0 quarter-hour has 10 Rust tests for 6 C# cases including DST coverage; Task 3 added branch tests beyond the golden cases; Task 9 added one keep-last scenario with no direct C# counterpart plus 2 graph-glue unit tests). Those extra Rust tests are **not** counted as ported C# cases in the matrix below.

## Recount of C# executed cases

Method (re-run for this report over `VidUp.Test/*Tests.cs`, 22 files): count executed cases as `[Test]` methods plus `[TestCase(...)]` parameter attributes. `[TestFixture]` class attributes are excluded (a `[TestFixture]`-only regex artefact would inflate the count), `[TestCase]` attributes are counted separately because the two `[TestCase]`-parameterized methods in `ScheduleNextDateTests.cs` carry no `[Test]` attribute. There are no `[TestCaseSource]`, `[Values]`, `[TestMethod]`, `[Fact]`, or `[Theory]` usages, and no `[Ignore]`/`[Explicit]` markers in these files.

Per-file arithmetic:

| C# test file | `[Test]` | `[TestCase]` | Executed |
|---|---:|---:|---:|
| ApiResponseNullTests.cs | 4 | 0 | 4 |
| BasicTests.cs | 12 | 0 | 12 |
| ConstantsTests.cs | 2 | 0 | 2 |
| EventAggregatorTests.cs | 5 | 0 | 5 |
| HttpHelperTests.cs | 2 | 0 | 2 |
| JsonCorruptionResilienceTests.cs | 4 | 0 | 4 |
| MonthRelativeCombinationTests.cs | 3 | 0 | 3 |
| PowerSavingHelperTests.cs | 1 | 0 | 1 |
| QuarterHourCalculatorTests.cs | 6 | 0 | 6 |
| RemoveUploadsTests.cs | 7 | 0 | 7 |
| ResumePositionEvaluatorTests.cs | 8 | 0 | 8 |
| ScheduleCopyTests.cs | 2 | 0 | 2 |
| ScheduleEdgeCaseTests.cs | 5 | 0 | 5 |
| ScheduleNextDateTests.cs | 5 | 7 | 12 |
| StatusInformationCreatorTests.cs | 5 | 0 | 5 |
| TemplateImageFileHandlingTests.cs | 8 | 0 | 8 |
| ThrottledBufferedStreamTests.cs | 6 | 0 | 6 |
| ThumbnailFileHandlingTests.cs | 20 | 0 | 20 |
| TokenResponseParserTests.cs | 7 | 0 | 7 |
| TracerTests.cs | 3 | 0 | 3 |
| UploadStatsTests.cs | 4 | 0 | 4 |
| UploadVerifyTests.cs | 4 | 0 | 4 |
| **Total** | **123** | **7** | **130** |

`ScheduleNextDateTests.cs` detail: `Weekly_EveryOtherWeekMonday` has 4 `[TestCase]` parameters, `Monthly_EveryOtherMonthOn5th` has 3, total 7; the other 5 methods are plain `[Test]`. Executed for that file: 5 + 4 + 3 = 12.

The design document (`docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md`, §9 and appendix) says “126” tests. The recount above finds **130**; this report uses 130 everywhere.

## Coverage matrix

Phase key: **P0** = ported in Phase 0 spike, **P1** = ported in Phase 1 (task ref given), **Def** = deferred with owning later phase. Owning phases follow design §8: Phase 2 YouTube foundation, Phase 3 upload engine, Phase 4 front-end foundation/main screens, Phase 5 schedule editor, Phase 6 OS integration, Phase 7β/Phase 8 distribution. Where a C# file exercises ViewModel/UI behaviour through domain-adjacent code, the cases are counted as deferred to the phase that owns that behaviour — partial domain equivalents (noted) do not count the C# cases as ported.

### Ported in Phase 0 (15 cases)

| C# file / group | Cases | Phase 0 evidence |
|---|---:|---|
| QuarterHourCalculatorTests.cs (all 6) | 6 | P0 Task 2 `domain::quarter_hour` golden tests (10 Rust tests incl. DST extras) — `SPIKE_REPORT.md` test table |
| ResumePositionEvaluatorTests.cs (all 8) | 8 | P0 Task 5 `upload_spike::evaluate_resume` golden tests (8) — `SPIKE_REPORT.md` |
| PowerSavingHelperTests.cs (1: `DisableAndEnable_DoNotThrow`) | 1 | P0 Task 6 `os_windows::ExecutionStateGuard` state-transition tests (2 Rust tests) — `SPIKE_REPORT.md`; OS-level effect itself remains unverified (see Residuals: powercfg admin check) |
| **Subtotal P0** | **15** | 6 + 8 + 1 |

Phase 0 spike elements that are **not** counted as ported cases: the single chunked-send test in `upload_spike` (ThrottledBufferedStreamTests cases remain deferred to Phase 3), and the `json_compat` fixture-load tests (superseded by the full Phase 1 models in Tasks 5/7/8; the C# cases they gestured at are counted under their owning Phase 1 tasks below).

### Ported in Phase 1 (47 cases)

| C# file / group | Cases | Phase 1 ref |
|---|---:|---|
| BasicTests.cs — 10 of 12 (see deferred row for the other 2): `AddFirstUpload`, `AddFirstTemplate`, `AddFirstPlaylist`, `AddUploadWithoutTemplateMatch`, `AddUploadWithTemplateMatch`, `Add2UploadsWithAndWithoutTemplateMatch`, `RemoveUploadReadyToUploadWithoutTemplate`, `RemoveUploadReadyToUploadWithTemplate`, `RemoveUploadFinishedWithoutTemplate`, `RemoveUploadFinishedWithTemplate` | 10 | Task 9 scenarios in `tests/domain_scenarios.rs` (same names, snake_case) |
| RemoveUploadsTests.cs (all 7): `RemoveFinishedAllTemplates`, `RemoveFinishedOneTemplate`, `RemoveFinishedWithoutTemplate`, `RemovePausedWithTemplate`, `RemoveReadyForUploadAllTemplates`, `RemoveAllWithOneTemplate`, `RemoveAll` | 7 | Task 9 (`remove_*` scenarios) |
| ScheduleNextDateTests.cs (all 12 executed: 5 `[Test]` + 7 `[TestCase]`) | 12 | Task 3 `get_next_date_time` golden transcription (Task 3 report lists the 12 cases) |
| ScheduleEdgeCaseTests.cs (all 5): 31st clamp, 30th fallback clamp, weekly no-active-day error, monthly no-active-day error, relative no-combination error | 5 | Task 3 |
| ScheduleCopyTests.cs (both): `Copy_KeepsUploadedUntilAndIgnoreUploadsBefore`, `Copy_SerializesIdenticallyToOriginal` | 2 | Task 3 (calculation half) + Task 4 (JSON-equality half, `copy_clone_serializes_identically_including_monthly_relative_advanced`) |
| MonthRelativeCombinationTests.cs (all 3): `Combination_UsesValueEquality`, `AdvancedRelative_LoadRoundtrip_CalculatesWithDayTimes`, `DeactivatedCombination_KeepsDayTimes_AndAppliesThemOnReactivation` | 3 | Task 2 (value equality, `schedule_time` tests) + Task 3 (calculation) + Task 4 (setter-level deactivate/reactivate) |
| UploadVerifyTests.cs (all 4): oversized-file fail, small-file pass, `SetPublishAtTime` without publish-at, `SetPublishAtTime` with publish-at | 4 | Task 6 (`verify_for_upload` with injected length; `set_publish_at_time`) |
| JsonCorruptionResilienceTests.cs (all 4): truncated files, null-literal files, settings truncated, settings corrupt-main recovers from `.bak` | 4 | Task 8 corruption-suite port (plus extra content `.bak`-recovery tests beyond the C# four) |
| **Subtotal P1** | **47** | 10 + 7 + 12 + 5 + 2 + 3 + 4 + 4 |

Adaptations and explicitly skipped BasicTests cases (Task 9 report): `FirstStart` was skipped per brief (fresh-start file-existence only; empty-start behaviour is implicitly exercised by the AddFirst* scenarios, which also start from an empty data dir) and `ReferencesAreEqual` was skipped per brief (C# object identity across view models; the Rust port identifies entities by GUID, so identity assertions became GUID assertions in the ported scenarios). Both are counted as deferred below, not as ported. One C# sub-assertion family has no domain equivalent yet: `ImageFilePathForRendering` rendering-fallback checks (Task 9 deferred minor → Residuals, Phase 4).

### Deferred (68 cases)

| C# file / group | Cases | Owning later phase | Reason / partial equivalents |
|---|---:|---|---|
| ApiResponseNullTests.cs (4: YouTube playlist/playlist-item/video list responses without `items`) | 4 | Phase 2 (YouTube 照会系） | YouTube API response DTOs do not exist yet |
| HttpHelperTests.cs (2: parallel token-cache access, null-account removal) | 2 | Phase 2 (OAuth / token cache) | `HttpHelper` token cache is Phase 2 work |
| StatusInformationCreatorTests.cs (5: API/auth error → `StatusInformation` creation) | 5 | Phase 2 （認証/API エラー処理） | Domain `StatusInformation` type + predicates ported in Task 5, but the YouTube-side creator logic is Phase 2 |
| TokenResponseParserTests.cs (7: access-token parse, refresh-token retention) | 7 | Phase 2 (OAuth) | Token endpoint parsing is Phase 2 |
| **Subtotal Phase 2** | **18** | | 4 + 2 + 5 + 7 |
| ConstantsTests.cs (2: `ByteMegaByteFactor` = 2^20; `CurrentFileMbLeft` uses correct factor) | 2 | Phase 3 （アップロード統計/進捗） | Second case exercises `UploadStats`; stats engine is Phase 3 |
| ThrottledBufferedStreamTests.cs (6: read/release/failure/dispose/concurrent stream throttle) | 6 | Phase 3 (upload engine, stream throttle) | Phase 0 chunked-send spike is a design seed only; no ported cases counted |
| UploadStatsTests.cs (4: gate release on throw, failed-upload progress, zero/NaN guards) | 4 | Phase 3 （統計と進捗） | `UploadStats` equivalent is Phase 3 |
| **Subtotal Phase 3** | **12** | | 2 + 6 + 4 |
| EventAggregatorTests.cs (5: publish/subscribe/dispose/throwing-handler/concurrency) | 5 | Phase 4 (front-end foundation) | UI event aggregation has no Rust equivalent yet |
| TemplateImageFileHandlingTests.cs (8: template image add/remove file handling via view models) | 8 | Phase 4 （主要画面・画像表示） | Image-storage file side effects are Phase 4; see Residuals |
| ThumbnailFileHandlingTests.cs (20: fallback/individual thumbnail add/remove file handling via view models) | 20 | Phase 4 （主要画面・画像表示） | Task 6 ported the pure candidate-scan logic (`find_thumbnail*`), but these C# cases assert ViewModel-driven file copy/delete side effects; not counted as ported |
| TracerTests.cs (3: write without settings, write with tracing, prune keeps 4 newest) | 3 | Phase 4 (app foundation/logging) | No tracer exists yet; Task 8 debounce callbacks deliberately swallow errors pending a later tracer |
| BasicTests.cs skipped pair: `FirstStart`, `ReferencesAreEqual` | 2 | Phase 4 (app shell / view models) | Skipped per Task 9 brief; GUID equality substitutes for object identity in the port |
| **Subtotal Phase 4** | **38** | | 5 + 8 + 20 + 3 + 2 |

No C# case group is assigned to Phase 5, 6, 7β, or 8 in this matrix: Phase 5 (schedule editor UI) will consume the Task 3/4 pure functions but has no additional C# test file of its own; Phase 6 items (folder watching, external hooks, taskbar progress) and Phase 7β/8 gates are exercised through real-data/beta and distribution verification rather than through additional `VidUp.Test` files. Phase 7β does own the harness’s first real-data execution together with CI (see harness section).

Totals check: P0 15 + P1 47 + Phase 2 18 + Phase 3 12 + Phase 4 38 = **130**.

## Fixture-directory coverage (11/11)

All 11 directories under `VidUp.Test/TestConfigs` (listed in the table; `git status` clean in the task reports confirms real fixtures were never written — all loads ran on temp copies). Load expectations are from Task 8 (verified per-dir counts/flags), write-back status is from Task 7 DTO round-trips and Task 9 scenario persistence. “Bidirectional” (Rust-written files re-read by .NET and vice versa) is **not** established by either: that is the Task 10 harness, deferred to CI/beta.

| # | Directory (files present) | Task 8 load verified | Write-back status in Phase 1 |
|---|---|---|---|
| 1 | BasicTests_AddUploadWithoutTemplateMatch (accountlist, playlistlist, templatelist) | 1 account / 1 playlist / 1 template / 0 uploads / 0 upload-list order | Task 7: `accountlist.json` strict Value equality; playlist/template subset-preservation vs full key set (fixtures predate current fields — see Task 7 normalization note). Task 9: `add_upload_without_template_match` asserts persisted JSON fields + upload-list linkage for the created upload |
| 2 | BasicTests_RemoveUploadFinishedWithoutTemplate (5 files) | 1/1/1/2/2; templated upload keeps its template, template lists it | Task 7 strict/subset round-trips as above; no `uploadlist` strict-equality caveat (present here). Task 9: `remove_upload_finished_without_template` persists all four files and asserts counts/GUIDs |
| 3 | BasicTests_RemoveUploadReadyToUploadWithoutTemplate (5 files) | 1/1/1/2/2 | Task 7 as above. Task 9: `remove_upload_ready_to_upload_without_template` (+ `..._with_template` reuses the WithoutTemplate fixture per C#) persists and asserts |
| 4 | RemoveUploadsTests_RemoveFinishedAllTemplates (accountlist, templatelist, uploadlist, uploads) | 1 account / 0 playlists / 6 templates / 10 uploads / 10 order | Task 7 as above (account/upload strict). Task 9: all 7 remove scenarios start from this fixture and assert persisted counts per template |
| 5 | BrokenJson_ExplicitNulls (5 files) | Null tags/statusInformation/template-uploads normalize to empty; integrity check 9 nulls the upload’s template pointer | Load/salvage only. No scenario write-back; bidirectional rewrite unverified (harness deferred) |
| 6 | BrokenJson_MalformedGuids (5 files) | Bad-GUID upload dropped; empty-account upload resolved to replacement account (accounts = 2); flags `all_uploads`+`youtube_account_list`+`upload_list` | Load/salvage only; harness deferred |
| 7 | BrokenJson_MonthlyRelativeNoCombinations (5 files) | Schedule loads, combinations empty, `get_next_date_time` → `Err(InvalidSchedule)` (no panic) | Schedule shape round-trip: Task 2 fixture test (modulo documented normalizations: 7-element `dailyDays` truncation, absent monthly-relative keys materialized) + Task 7 `ScheduleRaw` alias test. Full bidirectional rewrite unverified (harness deferred) |
| 8 | BrokenJson_TemplateMismatch (5 files) | First template keeps upload + pointer, second emptied; flags `all_uploads`+`template_list` | Load/salvage only; harness deferred |
| 9 | BrokenJson_TemplatesNull (5 files) | 0 templates, uploads kept, template pointer null | Load/salvage only; harness deferred |
| 10 | BrokenJson_TruncatedUploads (5 files) | Uploads empty, other files load, template references dropped | Load/salvage only; harness deferred |
| 11 | BrokenJson_UnknownCategoryId (5 files) | Category 9999 → null on template + upload; flags `all_uploads`+`template_list` | Load/salvage only; harness deferred |

Task 7 round-trip method (for the “subset-preservation” entries above): because the fixtures predate several current C# fields, carry offset-suffixed datetimes, and include legacy keys current C# no longer writes, literal fixture-Value equality is impossible even for a faithful port. Task 7 therefore asserted, per normal-fixture file: (1) every fixture key/value survives load+write identically after wall-clock normalization (offsets stripped) and legacy-key removal; (2) the written key set equals the full researched key list (Template 27 keys, Upload 24 keys, order-pinned); (3) added keys carry the researched zero defaults. `accountlist.json` and `uploadlist.json` needed no normalization and were asserted with strict equality.

## Harness status (Task 10): code complete, execution deferred to CI/beta

### What exists

- `VidUp.JsonHarness/VidUp.JsonHarness.csproj` — net10.0 console exe, single `ProjectReference` to `VidUp.Json` (transitively Business/Utils), no `VidUp.UI` reference. `VidUp.sln` was deliberately not edited.
- `VidUp.JsonHarness/Program.cs` — CLI `VidUp.JsonHarness <dir> --load-only|--write`. Every API call was source-verified by the Task 10 reviewer (table in `task-10-report.md`), but the harness has **never been compiled**: this machine has no .NET SDK (`dotnet --version` in-repo: exit −2147450725, “No .NET SDKs were found”; outside the repo `dotnet --list-sdks` prints nothing). No SDK was installed (binding ruling) and no harness output was fabricated. The first CI build is the real compile check.

Behaviour contract (as implemented in `Program.cs`): argument validation first (exit 2 path touches only `System.*`); `Settings.Instance = new Settings("", "")` before any Business/Json static init (Cultures static-ctor requirement); clear both repositories; `Deserialize` via `JsonDeserializationContent`; copy repositories out, then clear (mirrors `MainWindowViewModel.deserializeContent`); with `--write`, re-serialize in `MainWindowViewModel.reSerialize` order under the same per-flag conditions, then `FlushPendingSerializations()` + `StopSerialization()` + wait up to 10 s (mirrors `MainWindow.closed`). stdout is exactly one JSON summary line, printed only after all work succeeds. One directory per process (static loader state) — callers must spawn one process per directory.

Frozen summary-line keys (implemented in `Program.cs` `BuildSummaryLine`, lines 134–167; this freezes the Task 10 deferred minor “freeze `reserialize{}` inner key names”):

```json
{"accounts":N,"playlists":N,"templates":N,"uploads":N,"uploadList":N,
 "reserialize":{"allUploads":B,"uploadList":B,"templateList":B,"playlistList":B,"youtubeAccountList":B},
 "backupRecovered":["<file>",...]}
```

Inner `reserialize` keys, exactly as written: `allUploads`, `uploadList`, `templateList`, `playlistList`, `youtubeAccountList`. Outer keys: `accounts`, `playlists`, `templates`, `uploads`, `uploadList`, `reserialize`, `backupRecovered`. `uploads` is `JsonDeserializationContent.AllUploads.Count`; `uploadList` is `UploadList.UploadCount`. A CI/Rust consumer must use these spellings; if a future consumer needs different names, `BuildSummaryLine` is the single place to change.

Exit codes (spelled out here per the Task 10 deferred minor):

| Exit | Meaning | stdout / stderr |
|---:|---|---|
| 0 | Load succeeded (defaults/replacements/repair flags included); with `--write`, re-serialization also completed | exactly one summary JSON line on stdout |
| 1 | Unexpected exception — **including the stop-timeout**: if `StopSerialization()`’s countdown does not complete within 10 s, `Program.cs` throws `TimeoutException`, caught by the top-level handler | exception details on stderr, **no summary line on stdout** |
| 2 | Bad arguments: arg count ≠ 2, second arg not `--load-only`/`--write`, first arg empty/whitespace, **or directory does not exist** (`Directory.Exists` check) | usage line on stderr (`Usage: VidUp.JsonHarness <dir> --load-only|--write`), nothing on stdout |

Note the deviation from the app: the WPF app only logs a serialization-stop timeout and continues; the harness treats it as exit 1 (Task 10 judgment call, kept deliberately).

### Deferred CI/beta execution — exact procedure (no invention needed)

Prerequisite: a machine/CI agent with .NET SDK 10.0.100+ (`global.json` pins 10.0.100, rollForward latestFeature). **Always run on temp copies**: even `--load-only` is not read-only (`Deserialize` deletes `uploadprogress.json` after reading it), and `--write` rewrites files by design.

```powershell
dotnet --version
dotnet build VidUp.JsonHarness/VidUp.JsonHarness.csproj

# Canonical run form (use this; do not guess an exe path):
#   dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build -- <dir> --load-only
#   dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build -- <dir> --write

foreach ($d in Get-ChildItem -Directory VidUp.Test\TestConfigs) {
  $copy = Join-Path $env:TEMP ("vidup-harness-" + $d.Name + "-" + [guid]::NewGuid().ToString("N"))
  Copy-Item -Recurse $d.FullName $copy
  dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build -- $copy --load-only
  "exit=$LASTEXITCODE  dir=$($d.Name)"
}
# Expected: exit 0 + exactly one summary JSON line for every one of the 11 dirs:
# BasicTests_AddUploadWithoutTemplateMatch, BasicTests_RemoveUploadFinishedWithoutTemplate,
# BasicTests_RemoveUploadReadyToUploadWithoutTemplate, RemoveUploadsTests_RemoveFinishedAllTemplates,
# BrokenJson_ExplicitNulls, BrokenJson_MalformedGuids, BrokenJson_MonthlyRelativeNoCombinations,
# BrokenJson_TemplateMismatch, BrokenJson_TemplatesNull, BrokenJson_TruncatedUploads,
# BrokenJson_UnknownCategoryId
# Cross-check the five counts against the Task 8 load table above (account/playlist/template/uploads/uploadList).
# backupRecovered should list only files actually recovered from .bak (normally empty for pristine fixture copies).

# Write cycle (a fresh temp copy per dir; ideally all 11):
dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build -- $copy --write
"exit=$LASTEXITCODE"   # expect 0 + summary line; files rewritten only where their reserialize flag was true
dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build -- $copy --load-only
# Expect exit 0; after a .NET rewrite the reserialize flags should have converged (all false) on reload.
# Then load the .NET-written dir through the Rust loader (load_content) and assert the same counts and
# that a Rust DTO round-trip of the .NET-written files is a fixed point.

# Bad-args spot checks: no args / wrong flag / missing dir -> exit 2, usage on stderr, no stdout line.
```

Known deviation to keep in mind during that first run: `--write` is flag-conditional (mirrors `reSerialize` exactly), so files whose reserialize flag is false are not rewritten by .NET and Rust-written bytes remain. If introductory bidirectional testing expects .NET to rewrite every file, that is a deliberate, documented deviation point (Task 10 concern 3).

### Rust-generated sample (non-empty dict shapes) — generator is deferred work

The sample directory needed to exercise populated `weeklyDayTimes` and monthly-relative day-times through the harness **does not exist yet**. Task 10 deliberately did not create `tauri-app/src-tauri/tests/harness_fixtures.rs` (the brief made it conditional; with no SDK, executing it was impossible). This subsection names that future implementation step concretely, as Task 10’s deferred minor requires; the generator itself is deferred work owned by whoever sets up the CI gate, before or alongside the first harness run:

Future step (named): add an ignored Rust test (e.g. `#[ignore = "harness sample generator; run explicitly"] fn generate_harness_sample()` in a new `tauri-app/src-tauri/tests/harness_fixtures.rs`) **or** an example binary performing the same steps — pick one when implementing; do not create both. The step must:

1. Build a small in-memory graph (1 account, 1 playlist belonging to it, 1 template, 1 upload in the upload list) using the Phase 1 domain types, with the template’s `publish_at_schedule` set to a schedule that has **both**:
   - non-empty `weeklyDayTimes`: weekly advanced schedule with a Monday entry whose slot 0 is set, e.g. `{"Monday": ["08:30:00", null, null]}` in JSON; and
   - a monthly-relative entry: `monthlyMonthRelativeBasedCombinations` containing `(Second, Friday)` and `monthlyMonthRelativeBasedDayTimes` as the KV-list `[{"Key": {"dayPosition": "Second", "dayOfWeek": "Friday"}, "Value": ["07:15:00", null, null]}]` (PascalCase `Key`/`Value`, per the Task 2 controller resolution; the Rust writer emits this form via domain `Schedule` serde).
   Use the Task 2/3/4 setters/builders where practical (e.g. `weekly_set_day_time`, `monthly_relative_set_day_time`, `monthly_relative_set_day_active`) rather than hand-assembling JSON, so the sample exercises the production serializer.
2. Write the graph to a fresh output directory (e.g. `target/harness-sample/rust-sample/` under `tauri-app/`, wiped/recreated by the generator) through `ContentStore::serialize_*` (Task 7 save path). Expected output directory contents — exactly these five files (the loader defaults a missing settings file; `uploadprogress.json` must be absent):
   - `accountlist.json` (1 account)
   - `playlistlist.json` (1 playlist, `youtubeAccount` = the account GUID)
   - `templatelist.json` (1 template whose `publishAtSchedule.weeklyDayTimes` is the non-empty Monday map above and whose monthly-relative combination + KV-list day-times are as above; assert these substrings/shapes in the generator before finishing)
   - `uploads.json` (1 upload, `template` = the template GUID)
   - `uploadlist.json` (the upload GUID, in list order)
3. Leave the directory in place for the harness: copy it to a temp dir (never run `--write` on the original), then `dotnet run --project VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build -- <copy> --load-only` (expect exit 0, counts 1/1/1/1/1), `--write` (expect exit 0), reload the .NET-written copy through Rust `load_content`, and assert the weekly Monday slot and the monthly-relative (Second, Friday) 07:15:00 entry survive (.NET load → Rust load) with no repair flags that would indicate a shape mismatch. Any mismatch here is the evidence that resolves the “non-empty dict real shapes” residual below.

## Controller rulings applied in Phase 1 (from the ledger)

- Phase 1 continues on the Phase 0 worktree/branch `feat/tauri-phase0-spike` (PR #4) rather than a new branch.
- Domain `Schedule` serde (Task 2) is the single source of truth for schedule JSON; Task 7’s raw layer reuses it instead of a duplicate `ScheduleRaw` shape (the raw module exposes `ScheduleRaw` as an alias).
- Weekday map ordering: `chrono::Weekday` was not needed — the domain `Weekday` enum already derives `Ord`, so Task 2 used `BTreeMap<Weekday, _>` directly (keys parsed from names or .NET numeric strings; written as names).
- Task 10 harness execution stays conditional (no SDK install); code-only delivery + deferred CI/beta execution accepted — with the explicit obligation (discharged by the harness section above) that the Phase 1 report state the deferral plainly.
- Task 4 (plan-mandated Important accepted): weekly `set_day_active` fixed to C# semantics — fill a missing day-times entry whenever the advanced schedule is enabled (regardless of the active value, after the last-active-day check) — plus the verbatim C# slot-0 message `"Weekly Time 1 must not be unset."`.
- Task 6 (plan-mandated Importants accepted as real): length-aware canonical paths (`set_status_with_length`, title/description/tags `*_with_length`, `add_files` injected length resolver with `None` = missing file = 0), `set_schedule_progress_with_now` with the transcribed `Template.cs:539-541` prefilter, non-advance guard returning `Err(InvalidSchedule)`, and full `add_files` service-delegation documentation. Brief no-length signatures remain as documented delegating wrappers.
- Task 7 (Critical + Important): wall-clock (de)serializers attached to the 4 `Schedule` datetime fields on the single-source domain `Schedule` (helpers in `domain/wall_time.rs`, reused by persistence), with an offset/`Z`/fractional regression test on all 4 fields; `documents_data_dir` fixed immediately via `SHGetKnownFolderPath` in `os_windows` with USERPROFILE fallback.
- Task 8 (Important accepted, minimal fix over refactor): with no debouncer attached, `schedule_all_uploads`/`schedule_template_list` fall back to synchronous serialize (never a silent no-op); `flush_pending` stays a no-op only because nothing is pending in that state; `new()` is safe-but-synchronous, `new_arc`/`attach_debouncer` is the debounced path.

## Residuals carried to later phases

Grouped by theme. Every ledger deferred minor is listed; the owning phase is given where the ledger, a task report, or the plan assigns one, otherwise “unassigned” (fix when next touched / in a hardening pass). Items already mitigated by a later task but still open as code-quality work say so.

### A. Compatibility shapes still unverified against real .NET-written files (harness territory)

- **Non-empty dict/KV-list real shapes** (Tasks 2, 10; ledger plan-mandated defect scan): populated `weeklyDayTimes`, monthly-relative KV-list, and int-keyed day-times dicts rest on the C# proxy/serializer definitions, not on a captured real file (no TestConfigs fixture populates them). The read side accepts variants (including lowercase `key`/`value` — see below); the Rust sample-generator step in the harness section is how this gets proven in CI/beta. Owner: CI gate setup / Phase 7β first execution.
- **Settings empty-filter `[]` vs C# `null`** (Task 7): the Rust writer emits `[]` where C# writes `null`; the Task 10 harness/CI consumer must agree a normalization before asserting byte/value equality. Owner: CI gate setup.
- **Unknown flags bits rejected** (Task 1): `StatusInformationType` rejects bits outside the known four instead of preserving a raw `u32`. Relax only if the harness finds unknown bits in real files. Owner: unassigned (harness-triggered).
- **UTF-8 BOM rejected** (Task 8): `serde_json` rejects BOM-prefixed files that C# `StreamReader` accepts. Trim BOM before parse. Owner: unassigned.
- **Non-integer category values drop the whole record** (Task 8): instead of nulling the category + flagging, a non-integer category fails DTO conversion for that record. Value-layer category normalization later. Owner: unassigned.
- **Raw GUID fields outside the loader path** (Task 7, mitigated by Task 8): strict DTO parse still fails whole records on empty/invalid GUID strings; Task 8’s loader performs the Value-layer repair (unknown account → replacement, invalid template → null, GUID-list filtering) before DTO parse, so residual risk is confined to any future non-loader DTO-parse callers. Owner: unassigned.
- **Culture-list generation** (Task 8 documented deviation; brief §Residuals): upload/template culture strings are kept verbatim by the Rust loader with no flag, and no CultureInfo-list generation/validation exists. Real generation/validation is deferred work. Owner: unassigned (no phase assigned in the ledger; needed before any culture-list feature work).
- **Duplicate JSON keys normalize differently from C#** (Task 2): the monthly-relative Vec keeps both entries; the weekday `BTreeMap` loses order/winner. No real-file impact expected. Owner: unassigned.
- **Lowercase `key`/`value` aliases accepted beyond the brief’s PascalCase** (Task 2): accepted on read, unpinned by tests — pin or remove. Owner: unassigned.
- **Token DTOs derive `Debug`** (Task 7): redaction/logging conventions for token-carrying types are not yet defined; tokens must never reach frontend/logs/events (domain doc warning in Task 5). Owner: unassigned (must be settled before Phase 2 token handling/logging).

### B. Domain hardening and thin test coverage

- **`ScheduleTime` pub fields** (Task 1): invalid values (`hour >= 24`) can be constructed directly and panic in `to_naive_time`. Restrict fields or unify construction via `from_hms`. Owner: unassigned.
- **Enum member tables duplicated** between definitions and macro invocations (Task 1): drift risk when adding members (tests assert every name/number mapping today). Owner: unassigned.
- **Numeric-string asymmetry** (Task 1): regular enums reject numeric strings (`"5"`) while flags accept them. Task 2 handled the Weekday map-key case specifically; the general asymmetry remains. Owner: unassigned.
- **Int-key parse error lacks the offending key** (Task 2; weekday side includes it). Owner: unassigned.
- **Missing-key defaults only partially pinned** (Task 2): add one explicit partial-object defaults test. Owner: unassigned.
- **Truncate test uses an all-true array only** (Task 2): add a distinguishable pattern pinning head-kept semantics. Owner: unassigned.
- **Unchecked subtractions remain** (Task 3): some `expect`/`unreachable!`/day-1 unchecked subtractions beside the checked-add helpers (unreachable with current callers). Result-ify or add invariant comments. Owner: unassigned.
- **Frequency-0 coverage is Daily-only** (Task 3): weekly/monthly/negative frequencies, missing slot-0 error, duplicate-relative-date first-wins, and Fifth-absent-month advance are unpinned. Add parameterized tests. Owner: unassigned (Phase 5 schedule editor will exercise more of this surface).
- **Repeated same-day/next-candidate pattern** (Task 3): four branches duplicate it; optional closure-helper extraction. Owner: unassigned.
- **Lifted-null slot semantics unpinned** (Task 4): broken loaded entries (slot 1 set while slot 0 unset) retain C# lifted-null behaviour without a pinning test. Add a fixed test. Owner: unassigned.
- **Copy/coverage gaps** (Task 4): copy test lacks dormant entries (as recorded in the ledger; the Task 4 copy test does include the monthly-relative advanced entry — dormant-entry coverage is the recorded gap), monthly-relative duplicate day-times branch, and the date-based direction of `set_monthly_month_date_based` are untested directly. Owner: unassigned.
- **Setter-family duplication** (Task 4): entry-getter/message duplication retained across the four setter families. Owner: unassigned.
- **`normalize_after_load` is not idempotent** (Task 5, mitigated by Task 8): a second call overwrites a recorded `Uploading` with `Stopped`. Task 8 calls it exactly once per upload (single call site, grep-verified in the Task 8 report); an `is_none` guard would make misuse impossible. Owner: unassigned.
- **Disclosed extras beyond briefs** (Task 5): `Eq` derives, `is_authenticated`, `AutomationSettings::default`, pub `CATEGORIES` — harmless, recorded for awareness. Owner: none needed.
- **Unasserted fixture-sample fields / doc wording** (Task 5): some fixture-sample fields not asserted in model tests; `upload.rs` module doc wording vs the non-persisted field — polish. Owner: unassigned.
- **`publish_at`/`visibility` setters do not stamp `last_modified`** (Task 6): C# stamps it. Add `now`-variants or document that callers stamp (currently caller-stamped by documentation). Owner: unassigned.
- **Placeholder-substitution edge tests are thin** (Task 6): `##a#`, name-tail/txt-head boundary, replacement-induced later matches. Owner: unassigned.
- **Path comparison does not resolve `.`/`..`** (Task 6): C# compares normalized `DirectoryInfo.FullName`s. Normalize at the service boundary or add a lexical helper. Owner: unassigned (Phase 4 file-selection work will touch this).
- **`add_files` discards `apply_to_upload`’s result** (Task 6): pushes `upload_ids` unconditionally; old-template detach remains caller responsibility (documented in fix round). Revisit acknowledgement/registration semantics. Owner: unassigned.
- **`is_blank` duplicated in 3 files** (Task 6): consolidate to a `pub(crate)` helper. Owner: unassigned.
- **Post-copy re-verify deviation** (Task 6 fix round, deliberate): template-copied over-limit title/description/tags now pause at creation where C# would leave the initial status until a later edit — controller-directed; recorded here so a future parity audit does not “fix” it unknowingly. Owner: none (accepted ruling).

### C. Persistence and test-harness quality

- **`uploadprogress` `.bak` residue** (Task 8 ledger): potential stale `.bak` reapplying on a later load after restore; delete both main and `.bak` on consume in all paths (the Task 8 progress-restore path deletes a consumed `.bak`; audit the remaining paths). Owner: unassigned.
- **`with_graph_mut` deadlock prohibition undocumented** (Task 7): calling `serialize_*` inside the closure deadlocks. Document the prohibition. Owner: unassigned.
- **Fixture round-trip helper silently skips missing files** (Task 7): assert consumed fixture count per file type. Owner: unassigned.
- **`stop()` order wording** (Task 8): implementation is flush→join→disable vs the global wording flush→disable→join (intentional, documented in code comments). Align wording. Owner: unassigned.
- **Flag-assertion and performance polish** (Task 8): `ExplicitNulls`/`TemplatesNull` tests don’t assert check-9/backref flags; GUID lookups are linear searches. Owner: unassigned.
- **Task 9 harness caveats** (Task 9 ledger): (a) `ImageFilePathForRendering` sub-assertions omitted — add when the UI rendering fallback exists (Phase 4); (b) AddFirst* file-absence assertions are partly self-fulfilling via selective serialization in the test harness — caveat or command-layer tests later (Phase 4 command layer); (c) harness sorts by file name vs C# full-path InvariantCulture sort (same order on this fixture) — align or note equivalence; (d) fixture copy copies all files as text vs TestHelper’s named 5 — name the 5 explicitly; (e) Add2 JSON check validates tag count, not elements, and entry-verification blocks are duplicated — extract helper + assert tag elements; (f) a comment claims reading `templatelist.json` where the test reads in-memory graph counts. Owner: Phase 4 where stated, otherwise unassigned.
- **Task 10 minors discharged by this report vs still deferred**: frozen `reserialize{}` key names (discharged above, as implemented), exit-code expectations (discharged above), canonical `dotnet run --project … --no-build` form (discharged above). Still deferred: the Rust sample **generator itself** (named future step above) and the first real CI execution. Owner: CI gate setup / Phase 7β.

### D. Deferred feature areas (C# tests awaiting their owning phase)

- **Phase 2 — YouTube foundation** (18 cases: ApiResponseNull, HttpHelper, StatusInformationCreator, TokenResponseParser): OAuth, token cache, query services. The Phase 1 domain models for accounts/status-information exist, and token-handling redaction conventions (section A) must be settled here.
- **Phase 3 — upload engine** (12 cases: Constants, ThrottledBufferedStream, UploadStats): stream-style pre-send throttle, queue orchestration, progress events, quota stop, real E2E exit gate. The Phase 0 `upload_spike` seed (resume evaluation + chunked send) is input to the redesign, not a port.
- **Phase 4 — front-end foundation/main screens** (38 cases: EventAggregator, TemplateImageFileHandling, ThumbnailFileHandling, Tracer, BasicTests `FirstStart`/`ReferencesAreEqual`): shell, upload list/cards, template editing, playlists, settings, file selection/D&D, **image display and image-storage side effects** (template-image and thumbnail file handling, including the rendering-fallback image assertions noted in Task 9). The Task 6 thumbnail candidate-scan logic is the domain seed for this work.
- **Phase 5 — schedule editor** consumes Task 3/4 pure functions; no separate C# test file is deferred to it (see matrix note).
- **Phase 6 — OS integration**: folder watching, external execution hooks, post-upload actions, process wait, taskbar progress; includes the powercfg verification below as an exit condition.

### E. Environment and verification residuals (from Phase 0, still open)

- **MSVC re-verify** (Phase 0 / brief): all Phase 0–1 Rust verification used the GNU+MinGW toolchain (`tauri-app/TOOLCHAIN.md`); the default MSVC toolchain cannot link on this machine (`link.exe not found`). MSVC build + size/memory re-measurement remain outstanding before any productization decision. Owner: unassigned (pre-distribution gate).
- **powercfg admin check** (Phase 0, `SPIKE_REPORT.md`): `powercfg /requests` could not be run without elevation, so OS-level sleep inhibition by `ExecutionStateGuard` is code-evidenced (identical flags to .NET `PowerSavingHelper` + passing state-transition tests) but not OS-verified. Re-verify from an elevated shell; `SPIKE_REPORT.md` names Phase 6 as the exit-condition owner for using sleep inhibition as a product feature.
- **GNU linker `.rsrc merge failure` warning** (Tasks 1–10): recurring manifest-merge warning from the portable MinGW toolchain; tests pass regardless. Owner: none while GNU remains verification-only.
- **Effective memory footprint with WebView2 sharing** (Phase 0 residual, `SPIKE_REPORT.md`): not a Phase 1 code residual, but still open — do not claim “Tauri is lighter” beyond the Phase 0 spike’s qualified measurements. Owner: unassigned.

## Conclusion

Phase 1 delivers the domain core (`Schedule` calculation/editing, upload/template behaviours), full JSON DTO persistence with atomic writes and salvage-on-load, 18 scenario tests reproducing the C# Basic/RemoveUploads behaviours against the real fixtures, and a source-verified (but never compiled) .NET harness. Of 130 recounted C# executed cases, 62 are ported (15 Phase 0 + 47 Phase 1) and 68 are deferred with named owning phases. The single largest open risk is also the most plainly stated: **.NET↔Rust bidirectional compatibility is implemented and unit-verified on the Rust side, but no .NET process has yet read a Rust-written file (or vice versa)** — the CI/beta procedure above is the gate that closes this, including the populated-dict sample that no current fixture exercises.
