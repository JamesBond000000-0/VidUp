# VidUp Tauri Phase 1 Domain & Persistence Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Phase 1 of the approved design (`docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md` §8): the full Rust domain layer (Schedule calculation/editing, Template/Upload/Account/Playlist models and behaviors, template matching) and the JSON persistence layer (byte-semantic compatible read/write of the existing data files, `.bak` recovery, debounced saves), proven by ported golden tests and a .NET bidirectional-compatibility harness.

**Architecture:** Domain types live in `tauri-app/src-tauri/src/domain/` as ID-referenced entities (no object-graph cycles); raw serde DTOs live in `persistence/raw/` and are converted to/from domain types by explicit resolution/relink passes that mirror `JsonDeserializationContent` ordering and repair flags. Wall-clock timestamps are `chrono::NaiveDateTime` (documented deviation, see Global Constraints). The Phase 0 spike modules are superseded where noted (`json_compat` spike models are replaced; `quarter_hour` and `upload_spike` remain).

**Tech Stack:** Rust (existing workspace), chrono (+chrono-tz dev), serde/serde_json, uuid (serde), thiserror, tempfile/wiremock (dev, already present)

**Spec:** `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md` (Phase 1 scope §8, compatibility §6.3, tests §7)

## Global Constraints

- Existing .NET code (`VidUp.*`) is not modified, except the new additive harness project in Task 10. Fixtures under `VidUp.Test/TestConfigs/` are read-only inputs.
- New Rust code goes under `tauri-app/src-tauri/src/domain/` and `tauri-app/src-tauri/src/persistence/`. No Tauri commands/UI in this phase (library-level domain+persistence only).
- JSON compatibility (design §6.3) is the binding requirement:
  - Same folder (`Documents\VidUp{suffix}`) and same 7 filenames; same root shapes (`uploads.json` is a root array; others are wrapper objects as researched).
  - JSON keys are the C# private field names (camelCase), in declaration order; pretty-printed with 2-space indent.
  - References are ID strings (GUID for account/template/upload, playlistId string for playlist), category is a numeric ID or null, cultures are name strings, enums are written as name strings and read as name **or** numeric (production files use names; some test-internal JSON uses numbers).
  - Unknown fields are ignored on read. Missing fields take C# defaults (false / enum 0 / null / empty as researched per type — not a blanket serde default).
- **Timestamp deviation (documented ruling needed):** All C# `DateTime` fields become `chrono::NaiveDateTime` wall-clock values. Offset-suffixed ISO8601 input is parsed and the offset dropped (wall fields kept); output is offset-less ISO8601. `DateTime.MinValue` is the constant `0001-01-01T00:00:00`. This matches the offset-less Schedule fixtures and C# tick arithmetic; offset-aware conversion for the YouTube API (`publishAt`) is later-phase work. Golden tests must pin wall-clock values accordingly.
- `TimeSpan` schedule values become `ScheduleTime` (time-of-day, `HH:mm:ss` serde). Values ≥24h or negative are parse errors at DTO level (salvage drops the record, see Task 8).
- Cultures are preserved as `Option<String>` exactly as stored (unknown names are kept, not nulled) — a deliberate, documented deviation from C#'s nullfallback, chosen to avoid data loss; the bidirectional harness (Task 10) will surface any observable difference.
- GUID domain IDs are `uuid::Uuid` (canonical lowercase serialization); raw DTOs carry strings and conversion failures follow the loader salvage rules (Task 8), never panic.
- `unsafe` remains confined to `os_windows.rs`. Atomic replace is implemented with copy-to-`.bak` + atomic rename (no `ReplaceFileW`), documented in Task 7.
- Tokens (`refreshToken`, custom credentials) stay inside Rust domain/persistence types; nothing in this phase exposes them to a frontend.
- Verification on this machine uses the GNU+MinGW procedure in `tauri-app/TOOLCHAIN.md` (no MSVC linker; verification-only RUSTFLAGS never committed). The .NET harness in Task 10 requires a .NET 10 SDK that is absent here; its execution is conditional/deferred exactly as Task 10 specifies — never fake its output.

## Review Focus

Inputs/failure modes this phase must not mishandle (each pinned by the owning task's tests):

1. **Non-empty schedule dictionaries** (`weeklyDayTimes` by weekday, monthly-relative KV list): no production fixture exists; shapes are Newtonsoft-standard inferences. Read must accept name-or-numeric enum forms; Task 10 harness must capture the real C# shape before beta. (Tasks 2, 10)
2. **Truncated/corrupt JSON files**: load must not throw/panic; `.bak` fallback when the main file is unparseable, per-file empty/default otherwise, broken main file left untouched on disk (except `uploadprogress.json`, always deleted after load attempt). (Task 8)
3. **Month-end clamping with nominal-day slot lookup** (31st-slot times apply on Feb 28); **inactive month-relative combinations keep their day-times** and revive on reactivation. (Tasks 2, 3)
4. **Unknown IDs** (category 9999, unknown playlist/account/template GUIDs): per-type fallback + reserialize flag, exactly as the C# converter table; upload `template` resolution is side-effect-free (no template-apply on load). (Task 8)
5. **DST/timezone**: schedule arithmetic is wall-clock (naive); `DateTime.Now` equivalents are injected as `now` parameters in domain functions so golden tests are deterministic. (Task 3)

## File Structure

Domain (`tauri-app/src-tauri/src/domain/`):

- `mod.rs` — public re-exports for domain types.
- `enums.rs` — `ScheduleFrequency` (SpecificDate=0, Daily=1, Weekly=2, Monthly=3), `DayPosition` (First..Fifth=0..4, Last=5, LastMinus1..4=6..9), `Visibility` (Public=0, Unlisted=1, Private=2), `UplStatus` (ReadyForUpload=0, Paused=1, Uploading=2, Stopped=3, Finished=4, Failed=5), `TemplateMode` (FolderBased=0, FileNameBased=1), `TraceLevel` (Normal=0, Detailed=1), `StatusInformationType` bitflags (QuotaError=1, AuthenticationError=2, AuthenticationApiResponseError=4, Other=8) — all with dual name/numeric serde (write name, except flags write Newtonsoft-style `"A, B"` joined names; see Task 1).
- `schedule_time.rs` — `ScheduleTime` (time-of-day) with `HH:mm:ss` serde.
- `schedule.rs` — `Schedule` struct (23 JSON keys), `MonthRelativeCombination` (value-eq struct), `get_next_date_time`, editing/validation methods, copy (= `Clone` with dormant-entry preservation).
- `category.rs` — `Category { id: i32, name: &'static str }` + the 32-entry static table (IDs 1,2,10,15,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44; note "Comedy" appears twice, Ids 23 and 34 — keep both) + `by_id`.
- `account.rs` — `YoutubeAccount { guid: Uuid, name: String, refresh_token: Option<String>, refresh_token_custom_api_credentials: Option<String> }` + `active_refresh_token(use_custom: bool)` and `is_authenticated(use_custom: bool)` with the flag passed in (no global settings read).
- `playlist.rs` — `Playlist { playlist_id: String, title: String, created, last_modified, not_exists_on_youtube: bool, youtube_account_id: Uuid }`.
- `status_information.rs` — `StatusInformation { date_time, code, message, status_information_type }` + flag predicates `is_quota_error()`, `is_authentication_error()`, `is_authentication_api_response_error()`, `is_other_error()`.
- `automation_settings.rs` — `AutomationSettings` (8 fields as researched).
- `template.rs` — `Template` (27 fields as researched, references as IDs, `publish_at_schedule: Option<Schedule>`) + apply-to-upload logic entry points used by Task 6.
- `upload.rs` — `Upload` (24 fields as researched, references as IDs) + status setter side effects, `verify_for_upload`, publish-at/visibility interaction.
- `user_settings.rs` — `UserSettings` (17 fields) with C# defaults.
- `lists.rs` — `TemplateList`/`UploadList` behaviors: `get_template_for_file_path`, `add_files`, `delete_uploads`, remaining-bytes aggregates, `set_schedule_progress`.
- (Existing `domain/quarter_hour.rs` stays and is used by upload publish-at rounding.)

Persistence (`tauri-app/src-tauri/src/persistence/`):

- `mod.rs` — public facade (`ContentStore`, `load_content`, `load_settings`, `StoragePaths`).
- `paths.rs` — data-dir resolution: explicit dir for tests; `documents_dir(suffix)` and `resolve_folder_suffix(exe_dir)` (`VIDUP_FOLDER_SUFFIX` env override, else `appsettings.json` `FolderSuffix`, else `""` — documented deviation from C#'s throw-on-missing).
- `atomic.rs` — `write_text_atomic`, `write_json_atomic` (tmp → copy dest to `.bak` → atomic rename over dest; best-effort tmp cleanup on error, original error returned).
- `raw/` — DTOs mirroring each file's JSON shape with ID strings (account/playlist/template/upload/upload_list/progress/settings/automation/schedule). `raw/schedule.rs` carries the KV-list form for monthly-relative day-times.
- `convert.rs` — domain ⇄ raw conversions (reference ID extraction/insertion) and salvage helpers.
- `load.rs` — `load_content(dir) -> LoadOutcome` (never fails on corrupt content), `get_read_path` `.bak` logic, ordered relinking, repair checks 1–12 from research, `ReserializeFlags` monotonic latch.
- `save.rs` — `ContentStore::serialize_*` (snapshot under lock, serialize to string, atomic write), uploads dedup merge (upload list order then per-template extras).
- `debounce.rs` — 250ms trailing debounce for AllUploads/TemplateList only, `flush_pending`, `stop` (flush → disable → join).

Superseded spike code: Task 5 replaces `json_compat.rs` spike structs/loaders with domain types (module removed after migrating `ensure_first_write_backup` into `persistence/` — keep the function name/behavior, move its tests). `upload_spike.rs` is untouched this phase.

Harness: `VidUp.JsonHarness/VidUp.JsonHarness.csproj` + `Program.cs` (Task 10, net10.0 console referencing `VidUp.Json` only).

---

### Task 1: Enums with dual serde, ScheduleTime, MonthRelativeCombination

**Files:**
- Create: `tauri-app/src-tauri/src/domain/enums.rs`, `schedule_time.rs`
- Modify: `tauri-app/src-tauri/src/domain/mod.rs`, `tauri-app/src-tauri/Cargo.toml` (add `uuid` with `serde` feature)

**Interfaces:**
- Produces: enums listed in File Structure, each `Deserialize` accepting name string or integer, `Serialize` emitting the name string (flags: single name, or `", "`-joined names for combinations — Newtonsoft `StringEnumConverter` flags format).
- `ScheduleTime { hour: u8, minute: u8, second: u8 }` with `Ord`, `from_hms`, `to_naive_time()`, serde as `"HH:mm:ss"` (reject ≥24:00:00, negatives, fractional).
- `MonthRelativeCombination { day_position: DayPosition, day_of_week: Weekday }` with `PartialEq/Eq/Hash/Clone`, JSON `{"dayPosition":..,"dayOfWeek":..}` dual-read.
- Weekday numbering helpers: `dotnet_day_of_week_number(Weekday) -> u32` (Sunday=0..Saturday=6) and `weekday_from_dotnet_number(u32) -> Option<Weekday>`; schedule arrays are Monday-first (index 0=Monday) via `monday_first_index(Weekday) -> usize`.

- [ ] **Step 1: Write failing tests** — dual-read each enum from name and number (`"Monthly"`/`3`, `"Friday"`/`5`, `"LastMinus2"`/`7`, flags `1`, `"QuotaError"`, `"QuotaError, Other"`); serialize emits names; `ScheduleTime` parses `"08:30:00"`, rejects `"24:00:00"` and `"-01:00:00"`; `MonthRelativeCombination` value equality + hash lookup in a `HashMap` with a distinct equal instance.
- [ ] **Step 2: Run to verify failure** — `cargo test enums` (GNU procedure) → FAIL (types undefined).
- [ ] **Step 3: Implement** — hand-written `Deserialize` via an untagged helper (`StringOrInt`) per enum; `ScheduleTime` via `NaiveTime` parse with range check.
- [ ] **Step 4: Run to verify pass** — focused + full suite.
- [ ] **Step 5: Commit** — `feat(tauri): add domain enums and schedule time types`

### Task 2: Schedule struct and JSON shape

**Files:**
- Create: `tauri-app/src-tauri/src/domain/schedule.rs`
- Modify: `tauri-app/src-tauri/src/domain/mod.rs`

**Interfaces:**
- Consumes: Task 1 types; `ScheduleTime`; `NaiveDateTime`.
- Produces: `Schedule` with exactly the 23 researched JSON keys in declaration order; `Schedule::new(now: NaiveDateTime) -> Self` mirroring `resetAllSchedules` (Daily default, specificDate = next quarter hour of now+1day — compute via `quarter_hour::rounded_to_next_quarter_hour`); `ScheduleError` thiserror enum (`InvalidSchedule(String)` at minimum); `Clone` preserving dormant relative day-times entries and `uploaded_until`/`ignore_uploads_before`.
- Serde rules: `daily_days: [bool; 3]`, `weekly_days: [bool; 7]`, `monthly_month_date_based_dates: [bool; 31]` via custom deserializers that pad with `false` / truncate overlong arrays (fixture anomaly: 7-element `dailyDays` must load). Dicts are `BTreeMap<i32, [Option<ScheduleTime>; 3]>` (int keys) and `BTreeMap<Weekday, [Option<ScheduleTime>; 3]>` (keys accept weekday name or numeric string). Monthly-relative day-times: internal `BTreeMap<MonthRelativeCombination, [Option<ScheduleTime>; 3]>`? — **No:** use `Vec<(MonthRelativeCombination, [Option<ScheduleTime>; 3])>` internally or a `HashMap` with custom serde presenting the `[{"Key":{...},"Value":[...]}]` list form; missing key → `None` (preserve null-vs-empty distinction; default `new()` sets the `(First,Monday)` entry). Missing `monthlyMonthRelativeBasedCombinations` → empty `Vec` (deserialization-clear semantics; never resurrect `(First,Monday)`).
- Slot arrays shorter than 3 in JSON are padded with `None` to length 3 on read.

- [ ] **Step 1: Write failing tests** — (a) `new(now)` defaults match `resetAllSchedules` researched values; (b) round-trip the `BrokenJson_MonthlyRelativeNoCombinations` fixture's `publishAtSchedule` object (read from `VidUp.Test/TestConfigs/.../templatelist.json`): loads, combinations empty, re-serializes to a semantically equal `serde_json::Value`; (c) numeric-enum JSON (`"scheduleFrequency":2`) loads; (d) KV-list monthly-relative form with two entries incl. one combination **not** in the combinations list round-trips and the dormant entry is retained; (e) 7-element `dailyDays` loads truncated to 3.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** the struct + custom serde (custom `Deserialize` for the relative day-times proxy field; `#[serde(default)]` only where C# defaults match — e.g. missing dicts default empty, missing `ignoreUploadsBefore` default `None`, missing `uploadedUntil` default MIN).
- [ ] **Step 4: Run to verify pass** (focused + full).
- [ ] **Step 5: Commit** — `feat(tauri): add Schedule type with compatible JSON shape`

### Task 3: Schedule next-datetime calculation

**Files:**
- Modify: `tauri-app/src-tauri/src/domain/schedule.rs`

**Interfaces:**
- Produces: `pub fn get_next_date_time(&self, after: NaiveDateTime, ignore_start_date_limitations: bool, now: NaiveDateTime) -> Result<NaiveDateTime, ScheduleError>` implementing the researched branch semantics exactly:
  - Lower-bound clamp (`getDateTimeAfter`): if `!ignore` → max with `now + 24h`; always max with `start_date`; if `!ignore` → max with `uploaded_until`.
  - SpecificDate: `now`-based tomorrow logic (ignores `after`).
  - Daily/Weekly/Monthly-date-based: period-grid candidate search with cycle advancement restarting search at period start (BUG-07), month-end clamp keeping nominal day for advanced slot lookup (BUG-12).
  - Monthly-relative: scan up to 1200 months, same-date duplicate combinations dropped (first wins), sorted candidates.
  - Advanced epochs: smallest slot strictly after `after.time`, else next candidate's slot 0; exact-equal times are skipped.
  - No active day/combination → `ScheduleError::InvalidSchedule`.
  - Frequency values outside 0..=3 cannot occur (enum); zero-frequency divisors are impossible by type (documented deviation from C# possible div-by-zero).

- [ ] **Step 1: Write failing tests** — transcribe all 22 researched golden cases: `ScheduleNextDateTests` (weekly 2-week Monday 12:00: 2026-01-07 09:00→2026-01-19 12:00; 2026-01-14 09:00→2026-01-19; 2026-01-19 11:00→same-day 12:00; 13:00→2026-02-02; 3-week Friday→2026-01-30; Mon+Thu→2026-01-08 Thu; monthly 2-mo day5: 2026-02-20→2026-03-05, 2026-01-20→2026-03-05, 03-05 11:00→same day; days 10+20→2026-03-10; relative 1st-Monday→2026-02-02; relative 2-mo 2nd-Friday→2026-03-13), `ScheduleEdgeCaseTests` (31st→Feb 28; 30th fallback→Feb 28; weekly no-day error; monthly no-day error; relative no-combination error), `ScheduleCopyTests` (uploadedUntil/ignoreUploadsBefore preserved + JSON equality — the JSON part lands in Task 4), `MonthRelativeCombinationTests` calculation parts (2nd-Friday advanced 08:30 → 2026-02-13 08:30; deactivate/reactivate). Builders mirror `ScheduleTestData` (weekly start 2026-01-05 Mon, monthly start 2026-01-01, default time 12:00, call with `ignore=true`).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** branch-by-branch from `Schedule.cs:1094-1665` semantics in the research notes; helper functions per frequency mirroring the C# private methods' structure.
- [ ] **Step 4: Run to verify pass** (focused + full).
- [ ] **Step 5: Commit** — `feat(tauri): port Schedule get-next-date-time calculation`

### Task 4: Schedule editing validation and copy semantics

**Files:**
- Modify: `tauri-app/src-tauri/src/domain/schedule.rs`

**Interfaces:**
- Produces: `set_day_time_*` for daily/weekly/monthly-date/monthly-relative and `set_day_active_*` counterparts mirroring `Schedule.cs:534-1037` rules: slot0 required; strict slot ordering; slot2 null unless slot1 present; invalid → `ScheduleError::InvalidSchedule`; daily index ranges validated (other modes: validate indices explicitly and return `InvalidSchedule` instead of C#'s inconsistent behavior — documented unification). Activating an advanced schedule or a day auto-fills missing entries with `[00:00:00, None, None]` (`check_day_times` semantics). Deactivating a monthly-relative combination keeps its day-times entry (dormant). `StartDate` setter-equivalent `set_start_date` resets `uploaded_until` to MIN. `set_specific_date_time(value, now)` enforces ≥ now+24h.
- Copy: `Clone` (derive) must preserve dormant entries and produce identical JSON — covered by `ScheduleCopyTests` JSON-equality case.

- [ ] **Step 1: Write failing tests** — slot-rule violations per mode (slot0 null, slot1≤slot0, slot2 without slot1, equaladjacent slots), activation auto-fill `[00:00:00,None,None]`, last-active-day cannot be deactivated (weekly/monthly-date), relative deactivate keeps entry and reactivation revives it (extends Task 3's MonthRelative case), `set_start_date` resets `uploaded_until`, copy JSON equality incl. monthly-relative advanced (transcribe `ScheduleCopyTests` second case: 2-mo 2nd-Friday advanced slot0 08:30, uploadedUntil 2026-03-01 10:30, ignoreUploadsBefore 2026-02-01 → serialize(copy) == serialize(original) as `serde_json::Value`).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add Schedule editing validation and copy semantics`

### Task 5: Domain models and their JSON shapes

**Files:**
- Create: `tauri-app/src-tauri/src/domain/{account,playlist,template,upload,status_information,automation_settings,category,user_settings}.rs`
- Modify: `tauri-app/src-tauri/src/domain/mod.rs`, `tauri-app/src-tauri/src/lib.rs` (remove `pub mod json_compat;`)
- Delete: `tauri-app/src-tauri/src/json_compat.rs` (spike models/loaders superseded by domain types; `ensure_first_write_backup` is re-added under `persistence/backup.rs` in Task 7 with its tests ported then — between Tasks 5 and 7 the function temporarily does not exist, which is fine because nothing calls it yet)

**Interfaces:**
- Produces the researched model structs with domain-typed references:
  - `Template { guid: Uuid, created: NaiveDateTime, last_modified: NaiveDateTime, name: String, title: Option<String>, description: Option<String>, tags: Vec<String>, visibility: Visibility, upload_ids: Vec<Uuid>, image_file_path: Option<String>, template_mode: TemplateMode, root_folder_path: Option<String>, part_of_file_name: Option<String>, thumbnail_folder_path: Option<String>, thumbnail_fallback_file_path: Option<String>, is_default: bool, placeholder_folder_path: Option<String>, playlist_id: Option<String>, use_publish_at_schedule: bool, publish_at_schedule: Option<Schedule>, set_playlist_after_publication: bool, video_language: Option<String>, description_language: Option<String>, category_id: Option<i32>, youtube_account_id: Uuid, enable_automation: bool, automation_settings: Option<AutomationSettings> }`
  - `Upload { guid, created, last_modified, upload_start: Option<NaiveDateTime>, upload_end, file_path: String, thumbnail_file_path: Option<String>, playlist_id: Option<String>, template_id: Option<Uuid>, status: UplStatus, publish_at: Option<NaiveDateTime>, status_information: Vec<StatusInformation>, title: String, description: Option<String>, tags: Vec<String>, visibility: Visibility, resumable_session_uri: Option<String>, bytes_sent: i64, video_id: Option<String>, not_exists_on_youtube: bool, video_language: Option<String>, description_language: Option<String>, category_id: Option<i32>, youtube_account_id: Uuid }` (JSON key for status list is `statusInformation`; for status enum field key is `uploadStatus` — handled in raw DTOs Task 7, domain field names here are Rust-side).
  - Domain serde is **not** derived directly for Template/Upload (raw DTO conversion in Task 7 owns JSON). Domain structs derive `Clone/Debug/PartialEq` only. Field-order/JSON-shape guarantees are tested at the raw DTO layer in Task 7.
  - `UserSettings` with researched defaults (all false/0/None/empty; `last_auto_add_to_playlist` = MIN).
  - `Category::by_id(id: i32) -> Option<&'static Category>`.
- Normalization helpers (explicit, not serde hooks): `Upload::normalize_after_load()` (Uploading→Stopped clearing? No — record `status_on_deserialization` separately: field `status_on_deserialization: Option<UplStatus>` non-persisted, set by loader; tags/status_information null→empty handled at DTO layer), `Template::normalize_after_load()` (uploads/tags null→empty at DTO layer).

- [ ] **Step 1: Write failing tests** — compile-level shape tests: construct each model from researched fixture values (template example: guid `61ed37cf-2e7c-4f98-8348-9b469a76fc66`, playlist `"FirstPlaylistId"`, account `8aa4ba25-5c5e-4206-86f1-9de211b34bd0`); `Category::by_id(24)` name is YouTube's Entertainment entry per `Category.cs` table (verify name from source when writing the test), `by_id(9999)` is `None`, both Comedy entries (23, 34) exist; `UserSettings::default()` equals researched defaults; `YoutubeAccount::active_refresh_token` honors the passed flag.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** structs + category table (transcribe all 32 rows from `Category.cs:16-53` verbatim).
- [ ] **Step 4: Run to verify pass** (focused + full; spike `json_compat` tests removed with the module — test count changes are expected and must be explained in the report).
- [ ] **Step 5: Commit** — `feat(tauri): add domain models with researched field shapes`

### Task 6: Domain behaviors (upload/template logic)

**Files:**
- Create: `tauri-app/src-tauri/src/domain/lists.rs`
- Modify: `tauri-app/src-tauri/src/domain/upload.rs`, `template.rs`

**Interfaces:**
- Produces:
  - `Upload::set_status(&mut self, new_status: UplStatus, now: NaiveDateTime) -> Result<(), DomainError>` — Paused gate (only Paused settable when validation fails is handled by setters below; direct `set_status` to non-Paused returns Err when `!verify_for_upload()`), side effects per researched table (ReadyForUpload clears session/bytes/start/end/status info; Uploading sets start only if unset and clears status info; Finished sets end; Stopped clears status info).
  - `Upload::verify_for_upload(&self) -> Result<(), VerifyError>` + `tags_character_count(tags) -> usize` (tag len + 2 if contains space/comma? — transcribe exact `Upload.cs:208-231` rule) + limits (title ≤100 chars, description ≤5000, tags total ≤500, file ≤125 GiB via injected `file_length: u64` parameter to avoid filesystem in the pure check; document the parameter deviation).
  - `Upload::set_publish_at(&mut self, at: Option<NaiveDateTime>)` (Some → visibility=Private + quarter-hour rounding via existing `quarter_hour`; None → clear only) and `set_visibility` (non-Private clears publish_at).
  - `Template::apply_to_upload(&self, upload: &mut Upload, now: NaiveDateTime) -> Result<(), DomainError>` — account match required; copies title/description/tags (with `#n#` placeholder substitution from filename + optional `.txt` body via injected `placeholder_content: &str` parameter — filesystem reading stays in the caller/service, keeping this pure and testable), visibility/playlist (null when `set_playlist_after_publication`)/languages/category; thumbnail auto-detection and publish-at slot search are **separate** methods taking explicit candidate lists/paths injected by the caller: `find_thumbnail(template, file_path, exists: impl Fn(&Path)->bool)` and publish-at computed via `Schedule::get_next_date_time` against existing publish_ats passed in. (Filesystem-touching helpers get thin wrappers in Task 7's store layer if needed; pure logic is what's golden-tested here.)
  - `lists::get_template_for_file_path(templates: &[Template], file_path: &Path, consider_automation_dir: bool) -> Option<&Template>` (deviating-folder parent match → filename-part match → nearest FolderBased ancestor; transcription of `TemplateList.cs:97-164` priority asymmetry).
  - `lists::add_files(templates: &mut Vec<Template>, uploads: &mut Vec<Upload>, files: &[PathBuf], fallback_account_id: Uuid, consider_automation_dir: bool, now) -> AddFilesResult` (template match → default template → bare upload with fallback account; automation `add_with_status` initial status; **no sorting inside** — caller passes sorted files, documented deviation from UI-layer sort).
  - `lists::delete_uploads(uploads, templates, predicate_description…, keep_last_per_template: bool)` — implement as `retain` with keep-last-per-template pre-pass and template back-reference cleanup (finished uploads stay in template lists), mirroring `UploadList.cs:261-304` semantics; predicate is a closure parameter.
  - `Template::set_schedule_progress(&mut self, finished_publish_ats: &[NaiveDateTime])` per `Template.cs:533-563` (uploaded_until advances to max finished publish_at after ignore_uploads_before filtering — transcribe exact rule).

- [ ] **Step 1: Write failing tests** — transcribe/adapt from `UploadVerifyTests.cs` (4 cases: transcribe verbatim from the file, including 125GiB boundary using injected file length, and `SetPublishAtTime` null-safety equivalent); status setter side-effect table tests (one per target status); publish-at/visibility interaction; placeholder substitution (filename only / filename+.txt content injected / clear-template case); template matching priority (deviating folder beats filename beats nearest folder; default-template fallback; bare upload fallback); `add_files` result flags; `delete_uploads` keep-last + finished-retention (adapt `RemoveUploadsTests` semantics at domain level — fixtures' expected survivors are in the research notes: Finished uploads remain in uploads/templates, ReadyForUpload removed ones detach); `set_schedule_progress` advance/no-advance cases.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** from the cited C# methods.
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): port upload/template domain behaviors`

### Task 7: Persistence raw DTOs, atomic writer, and save path

**Files:**
- Create: `tauri-app/src-tauri/src/persistence/{mod,paths,atomic,bytes}.rs` (name the backup module `backup.rs`), `persistence/raw/{mod,account,playlist,template,upload,upload_list,progress,settings,automation,schedule}.rs`, `persistence/convert.rs`, `persistence/save.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs` (`pub mod persistence;`), `tauri-app/src-tauri/Cargo.toml` (`uuid` already added Task 5; no new deps expected)

**Interfaces:**
- Produces:
  - `paths::StoragePaths::from_dir(dir: PathBuf)` with fields for the 7 files (+ `.bak`/`.tmp` derived); `documents_data_dir(suffix: &str) -> PathBuf` (Documents\VidUp{suffix}); `resolve_folder_suffix(exe_dir: &Path) -> String`.
  - `atomic::write_text_atomic(path, content: &str) -> Result<(), PersistenceError>`: write `path.tmp` (same dir), flush+sync, if dest exists copy dest→`path.bak` (overwrite), then rename tmp over dest (atomic replace on Windows via std). On any error: best-effort remove tmp, return original error, dest untouched if replace didn't happen. `write_json_atomic<T: Serialize>` same via `serde_json::to_string_pretty` (2-space).
  - `backup::ensure_first_write_backup(dir, stamp)` ported from Phase 0 (same marker semantics; tests migrated from the deleted spike module, plus stamp validation: stamp must match `[A-Za-z0-9_-]+` else `InvalidInput`).
  - Raw DTOs with researched JSON keys/order/defaults. `raw::ScheduleRaw` = the full Schedule JSON shape (Task 2 serde reused via `Schedule` itself where identical — DTO layer maps domain Schedule ⇄ raw 1:1; monthly-relative proxy handled inside Schedule's own serde from Task 2).
  - `convert::template_to_raw(&Template) -> TemplateRaw`, `upload_to_raw`, `raw_to_template`, etc. Reference fields become ID strings; `statusInformation` objects nest directly.
  - `save::ContentStore` — owns `paths`, `Mutex<ContentGraph>` (graph type from Task 8's load; define `ContentGraph` here as the shared struct: accounts/playlists/templates/uploads_all/upload_list_order Vec<Uuid>), per-file `Mutex<()>` locks, `AtomicBool enabled`, write counter with `begin_write/end_write` (RAII guard), stop-wait via `Mutex+Condvar` equivalent of `CountdownEvent` with 10s timeout in `stop()`.
    - `serialize_all_uploads()` — dedup merge (upload_list order first, then template-only uploads), snapshot+serialize+write all inside the file lock, retry up to 5× at 20ms **only** on serialize errors (mirrors H-3; in Rust the snapshot is cloned under lock so retry is belt-and-braces — implement snapshot clone then serialize outside? Keep C# structure: clone snapshot under lock, serialize, write; retry loop on serialize error only).
    - `serialize_upload_list/template_list/playlist_list/youtube_account_list/upload_progress/settings` synchronous atomic writes.
    - `write_upload_result(file_name, &UploadResultAutomationInfo)` — `NullValueHandling.Ignore` equivalent (`skip_serializing_if = "Option::is_none"` on template_name), atomic write.

- [ ] **Step 1: Write failing tests** — atomic writer: first write creates file no `.bak`; second write rotates previous content to `.bak`; failed serialize (a `Serialize` impl that errors — use a custom failing type) leaves dest untouched and no `.tmp` remains; backup stamp validation rejects `"../evil"`; raw DTO round-trips against every normal fixture file in `TestConfigs` (semantic `Value` equality after load+write of each single file's DTO — settings/uploadprogress fixtures don't exist in TestConfigs; construct those two from researched shapes); uploads dedup merge order test.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add persistence DTOs, atomic writer, and save path`

### Task 8: Persistence load, relinking, salvage, and settings

**Files:**
- Create: `tauri-app/src-tauri/src/persistence/{load,debounce}.rs`
- Modify: `tauri-app/src-tauri/src/persistence/mod.rs`, `save.rs` (debounce integration)

**Interfaces:**
- Produces:
  - `load::load_content(dir: &Path) -> LoadOutcome { graph: ContentGraph, reserialize: ReserializeFlags, backup_recovered_files: Vec<String> }` — never errors on corrupt content. Steps in researched order: accounts (missing/corrupt/null → one Default Account + flag) → playlists (account resolve with replacement-account fallback) → uploads raw (template forced None in pass 1; resolve playlist/account/category/culture; record-level salvage) → templates (uploads resolve against all-uploads; drop unknown + flag) → template back-reference pass (re-read uploads.json template GUIDs; resolve to template entities; **no** apply-to-upload side effects) → uploadlist GUID resolution (unknown dropped + flag) → integrity checks 9/10 (asymmetric authority: upload's template pointer wins; remove from the losing template's list) → uploadprogress restore (only when deserialized status was Uploading; always delete file if it existed).
  - `ReserializeFlags` monotonic latch struct with the 5 researched flags; `mark_*` methods only ever set true.
  - File-level salvage: `get_read_path` logic (main → `.bak` if main unparseable and bak parses, recorded in `backup_recovered_files`) — plus the documented improvement: if main is missing but `.bak` exists and parses, use `.bak` (recorded; protects the Task 7 rename window). Record-level salvage: parse file as `serde_json::Value`; structural failure → whole-file fallback (empty/default per file); per-record conversion failure → skip record + set that file's reserialize flag. Null-literal and explicit-null fields normalize per researched tables (tags/status_information/uploads → empty; templates null → empty list).
  - Replacement account: created once per load call (name format `Missing account replacement {yyyyy-MM-dd_HH-mm-ss}` — replicate the 5-digit-year format string literally via chrono formatting `"yyyyy-MM-dd_HH-mm-ss"` equivalent; new Uuid), appended to accounts, shared by all unknown-account resolutions in that load.
  - Culture resolution: known name → keep string; unknown → keep string (Task: documented deviation) — no flag.
  - `load_settings(dir) -> UserSettings` (missing/corrupt/null → defaults; `.bak` recovery) and store `serialize_settings`.
  - `debounce::Debouncer` for AllUploads/TemplateList: `schedule_all_uploads()`, `schedule_template_list()`, `flush_pending()`, `stop()` integrated into `ContentStore` (trailing 250ms reset semantics, exceptions swallowed to a trace-free no-op — log via `eprintln`? No: silent, matching C# catch-and-trace with tracer being Phase-later; document).

- [ ] **Step 1: Write failing tests** —
  - Fixture loads: every `TestConfigs` directory (11) loads via `load_content` on a temp copy; for the 4 normal dirs assert counts (accounts=1, templates=1 or 6 for RemoveUploadsTests dir — transcribe from fixture contents, uploads counts per dir) and specific expectations per BrokenJson variant from the research table (UnknownCategoryId → category None + flags; MalformedGuids → bad-guid upload dropped, empty-account upload gets replacement account; ExplicitNulls → empty tags/status; TemplatesNull → 0 templates; MonthlyRelativeNoCombinations → schedule loads, combinations empty, `get_next_date_time` errors InvalidSchedule rather than panicking; TruncatedUploads → uploads empty, other files still load).
  - Corruption suite ported from `JsonCorruptionResilienceTests.cs` (4 cases verbatim semantics: truncated files → defaults + default account; null-literal files → same; settings truncated → defaults; settings corrupt main + good `.bak` → values recovered — the `.bak` case the C# suite only tests for settings).
  - `.bak` recovery for a content file (write good file, write via store, corrupt main, reload → recovered values + `backup_recovered_files` contains it; corrupt main file bytes unchanged on disk after load when no reserialize write is performed).
  - Reserialize flags: unknown playlist in uploads → `all_uploads` flag; unknown GUID in uploadlist → `upload_list` flag; template mismatch fixture → `all_uploads` (+`template_list`) flags per research table.
  - Debounce: schedule twice 100ms apart → no write before 250ms from last schedule, exactly one write after; `flush_pending` writes immediately; `stop` flushes (use small temp dirs + polling with generous timeouts, no exact-ms asserts beyond lower bounds).
  - UploadProgress: file with Uploading-status upload restores bytes_sent and is deleted; file present but corrupt is also deleted.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add content loading with relinking and repair flags`

### Task 9: Domain service integration tests (Basic/Remove scenarios rewritten)

**Files:**
- Create: `tauri-app/src-tauri/tests/domain_scenarios.rs` (integration tests) — or module tests in `lists.rs`/`upload.rs` if the implementer shows integration tests cannot access internals cleanly; choose one and justify in the report.

**Interfaces:**
- Consumes: Tasks 5–8 public APIs only (as a future UI/command layer would).

- [ ] **Step 1: Write failing tests** — rewrite the domain-meaningful subset of `BasicTests.cs` (AddFirstUpload/AddFirstTemplate/AddFirstPlaylist/AddUploadWithoutTemplateMatch/AddUploadWithTemplateMatch/Add2UploadsWithAndWithoutTemplateMatch + deletion cases RemoveUploadReadyToUploadWithoutTemplate/RemoveUploadFinishedWithoutTemplate) and `RemoveUploadsTests.cs` (7) against domain+persistence APIs on temp dirs, using the same `TestConfigs` fixtures and `{BaseDir}` placeholder replacement semantics from `TestHelper.cs`. Assertions mirror the C# ones (template matched/not, uploads counts, Finished retention in template lists, keepLast behavior). Skip `FirstStart` file-existence and object-identity tests (documented in the Phase 1 report, Task 11).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** any missing glue (service functions) the scenarios expose — no test-only backdoors in production code.
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): port basic domain scenario tests`

### Task 10: .NET bidirectional compatibility harness (code + conditional execution)

**Files:**
- Create: `VidUp.JsonHarness/VidUp.JsonHarness.csproj`, `VidUp.JsonHarness/Program.cs`
- Create: `tauri-app/src-tauri/tests/harness_fixtures.rs` (only if needed to generate sample dirs the harness consumes)

**Interfaces:**
- Produces: net10.0 console referencing `VidUp.Json` (transitively Business/Utils), **not** referencing `VidUp.UI`. CLI: `VidUp.JsonHarness <dir> --load-only|--write`; stdout one JSON line `{accounts,playlists,templates,uploads,uploadList,reserialize{...},backupRecovered[...]}`; exit 0 load-ok (defaults/replacements included), 1 unexpected exception, 2 bad args. `--write` mirrors `MainWindowViewModel.reSerialize` order. Setup inside: `Settings.Instance = new Settings("", "")` first (Cultures static-init requirement), 1 dir = 1 process (static state).
- Execution rule (binding): check `dotnet --version` first. If a .NET 10 SDK is present, run both directions on temp copies of all 11 fixture dirs + a Rust-generated sample containing non-empty `weeklyDayTimes` and monthly-relative day-times, and record outputs. If absent (expected on this machine), commit the harness code, record the exact commands and the deferral (CI/beta gate) in the Phase 1 report — do not install an SDK and do not fabricate harness output.

- [ ] **Step 1: Write the harness** per the-researched procedure (clear repositories, direct `JsonDeserializationContent` call, summary JSON). If SDK present: `--load-only` on a fixture copy must exit 0.
- [ ] **Step 2: Conditional execution** as ruled above; capture outputs into the report file verbatim.
- [ ] **Step 3: Commit** — `feat(tauri): add .NET JSON compatibility harness`

### Task 11: Phase 1 report and coverage matrix

**Files:**
- Create: `tauri-app/PHASE1_REPORT.md`

**Interfaces:**
- Produces: coverage matrix mapping every C# test file/case group (130 executed cases by the researched recount) to: ported in Phase 0 / ported in Phase 1 (task ref) / deferred with owning later phase; fixture-dir coverage (11/11 load + write-back status); harness status (executed vs deferred-to-CI/beta with commands); residuals list carried to later phases (non-empty dict real shapes, culture-list generation, image storage side effects, MSVC re-verify, powercfg admin check).

- [ ] **Step 1: Write the report** from the ledger/test outputs (every number traceable to a test run in this phase; re-run full `cargo test` and record the count).
- [ ] **Step 2: Commit** — `docs(tauri): record Phase 1 coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 2 YouTube基盤**: OAuth、トークンキャッシュ、照会系、サムネイル設定、プレイリスト追加。専用テスト環境での実E2Eを出口条件。
2. **Phase 3 アップロードエンジン**: セッション開始、`redirect::Policy::none()` 配線、308 Range再同期、送信前スロットル（ストリーム式）、キュー統括、進捗イベント、クォータ停止。実E2Eを出口条件。
3. **Phase 4 フロント主要画面 / Phase 5 スケジュールエディタ / Phase 6 OS連携 / Phase 7β・Phase 8配布**: 設計§8のとおり。
