# VidUp Tauri Phase 4 Frontend & Command Layer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Phase 4 of the approved design (§8): the Tauri command layer over the Phase 1–3 Rust services, app wiring (single-instance state, plugins, CSP, tracer), and the React/TypeScript frontend shell with the four main screens (upload list/cards, template editor, playlist, settings), file dialogs, drag-and-drop, and image rendering.

**Architecture:** Rust `commands.rs` exposes fine-grained commands over a single-instance `AppState` (`Arc<ContentStore>` opened+debouncer-attached, `Arc<TokenService>`, `Arc<AuthService>`, `Arc<UploadRunner>`, sign-in cancel registry) and pushes upload progress via Tauri events from an `UploadEventSink` implementation. All frontend-facing payloads are secret-free DTOs (`dto.rs` in the command layer): no refresh tokens, client secrets, or session URIs cross to the frontend (client secret is write-only). The React frontend derives display filters locally, debounces text inputs (500ms) before invoking update commands, and the Rust side applies the 250ms trailing debounce saves exactly like the C# VM setters.

**Tech Stack:** Tauri v2 (+ dialog plugin), React 19 + TypeScript + Vite (existing scaffold), CSS (custom design system in `src/styles.css`, no heavy UI kit), image crate (rendering shrink), existing Rust domain/persistence/youtube services

**Spec:** `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md` (§6.1 frontend, §6.4 events/state, §6.5 security/capabilities, §8 Phase 4)

## Global Constraints

- Existing .NET code is not modified. Phase 1–3 Rust APIs are consumed as-is; changes only where a task explicitly says so (e.g. `ContentStore` wiring helpers).
- **Single-instance wiring is mandatory:** exactly one `ContentStore`, `TokenService`, `AuthService`, `UploadRunner` in managed state. Startup flow: resolve data dir (exe-dir suffix → `documents_data_dir`) → `load_content` (retaining `LoadOutcome` for reserialize/backup-recovered reporting) → `ContentStore::open`-equivalent construction from that outcome + `attach_debouncer` → if `reserialize` flags are set, write those files back (mirroring `MainWindowViewModel.reSerialize`); backup-recovered files surface as a frontend notice via the initial-state payload. (Phase 1 final-review lesson: `open()` discards the outcome — the command layer must not lose it.)
- **Secrets never cross to the frontend:** DTOs exclude `refresh_token`, `refresh_token_custom_api_credentials`, `client_secret` (settings view exposes `has_client_secret: bool` + client_id), and `resumable_session_uri`. Settings update accepts `client_secret` write-only (`null` = keep, string = set, `""` = clear to empty).
- **Window state is hand-saved to `settings.json`** (`window_width/height/left/top`, immediate serialize, C# parity) — do NOT use the window-state plugin's separate state file (design §6.3 compatibility outranks the §6.1 plugin mention; deviation recorded here). Frontend reports bounds changes debounced (500ms) via `set_window_state`.
- **Capabilities/CSP:** add `tauri-plugin-dialog` (open-file/open-folder permissions only; no save dialog, no fs/shell plugins). Opener restricted to https/http URLs; the Rust `BrowserOpener` impl additionally validates the URL host is `accounts.google.com` before opening. CSP set to a restrictive policy that still allows blob: images for rendered thumbnails (`default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; font-src 'self' data:` — tune only if the built app demonstrably breaks, and record why). `unsafe` stays confined to `os_windows.rs`.
- **Non-persistent session state stays non-persistent:** account filter, resume-uploads toggle, max-upload-kbps, post-upload action selection + postpone toggle, drawer selection — none of these are written to settings.json (C# parity). Only `postpone_post_upload_action_process_name` persists (existing settings field).
- **Save-trigger mapping (binding):** upload/template field edits → debounced schedule saves (template/account changes also schedule template list); settings edits, window bounds, account name, playlist title → immediate serialize; discrete structural ops (add/delete/reorder/bulk) → synchronous saves per the research table in the plan's task specs; app exit flushes pending debounced saves (`stop()` on the store during window close — wire via Tauri `ExitRequested`/close handler, falling back to flush-on-drop only if the event API proves awkward, documented).
- **Validation mirrors the card only where C# had it:** title/description/tags `<`/`>` rejection and the 100/5000/500 character counters with over-limit reddening live on upload cards (not on template fields, matching C# asymmetry). File-size limit uses the injected/metadata length server-side via the existing `*_with_length` domain setters.
- Upload progress semantics are server-confirmed offsets (Phase 2+3 deviation); the UI must not present throttle-recorded positions as sent bytes.
- **UI polish skills (jakubkrehel/skills, installed globally):** frontend tasks must load and follow `better-ui` (concentric radii, shadow-vs-border treatment, image outlines, hover media queries, overscroll containment, `currentColor` icons), `better-colors` (semantic tokens + contrast), `better-typography` (type scale, tabular numbers for counters/stats), `better-layout`, `better-accessibility`, `better-motion` (respect `prefers-reduced-motion`), and `better-writing` (copy/tooltips/errors) as applicable per task. A dedicated polish/review pass is Task 9 using `better-interface` orchestration. Do not use the `upskill`/`viewport-audit` skills (flagged high-risk by the installer audit).
- Dialogs beyond Confirm (new template/copy/new playlist/new account/schedule editor/display schedule) are Phase 5. Phase 4 provides the Confirm dialog component, toast/error surface, and file/folder pickers. About/Donate are simple static dialogs included in the shell task (they were counted in the shell's VIDUP tab).

## Review Focus

1. **Secret leakage through DTOs/events/logs**: every new DTO and event payload audited for token/secret/session-URI absence; settings GET must not echo the stored secret. (Tasks 2–5)
2. **Debounce + immediate-save correctness**: edits land in the graph immediately, writes trail by 250ms (uploads/templates) or happen synchronously (settings/playlists/accounts); exit flushes. A missed flush pairing loses edits on close. (Tasks 3, 6)
3. **Single-instance + open() outcome retention**: duplicate TokenService/Store instances would split caches/graphs; discarded `LoadOutcome` reserialize/backup notices repeat data-loss bugs from Phase 1 lessons. (Task 1)
4. **Runner event ordering**: session-started before starting events; finished-upload events carry enough snapshot that the UI need not re-fetch (or it re-fetches deterministically); session-finished `{dataSent, uploadStopped}` synthesized exactly once per run, including AlreadyRunning rejections (no phantom session events). (Task 5)
5. **Path handling from dialogs/D&D**: only paths the user picked are read (image render by guid resolution first; picked-file preview by explicit user-chosen path with extension+size guards); no fs plugin access. (Tasks 2, 6)

## File Structure

Rust command layer (`tauri-app/src-tauri/src/`):

- `commands.rs` — all `#[tauri::command]` functions + `AppState` + sink impl + opener impl.
- `dto.rs` — secret-free frontend DTOs + conversions from domain types (AccountView, UploadView, TemplateView, PlaylistView, SettingsView, StatsView, event payloads).
- `tracer.rs` — port of `VidUp.Utils/Tracer` (file log `trace_*.txt`, max 5 rotated, settings-gated) used by command-layer error surfacing sparingly (never log secrets/bodies).
- `image_render.rs` — 1240px-wide shrink render (image crate, PNG/JPEG decode), `(path, mtime)` cache, guid-resolved lookup with C# fallback to bundled `images/defaultupload.png` (copy the asset into the Tauri app resources).

Frontend (`tauri-app/src/`):

- `App.tsx` — shell composition (tabs, ribbons, drawer, status bar, screens, dialogs host, toasts).
- `api.ts` — typed invoke wrappers + event listeners mapping to the DTOs.
- `types.ts` — frontend DTO types mirroring `dto.rs`.
- `components/StatusBar.tsx`, `components/Ribbon.tsx` (per-tab toolbars), `components/AdvancedDrawer.tsx`, `components/ConfirmDialog.tsx`, `components/Toast.tsx`, `components/PathField.tsx`, `components/Selectors.tsx` (account/template/playlist/language/category/visibility combos), `components/CharCounter.tsx`.
- `screens/UploadScreen.tsx` (+ `UploadCard.tsx`, `UploadList.tsx`), `screens/TemplateScreen.tsx`, `screens/PlaylistScreen.tsx`, `screens/SettingsScreen.tsx`.
- `styles.css` — design system built on semantic tokens (better-colors/better-typography rules: type scale, tabular nums for counters/stats, contrast-checked tokens; modern redesign per design §6.1: info architecture preserved, visuals renewed; dark-mode-ready CSS variables).
- Icons: `lucide-react` (single icon library, `currentColor`, stroke weight matched to adjacent text per better-ui).
- State: React `useState`/`useReducer` in App + screen-local state; no external store library (keep bundle light).

---

### Task 1: App wiring foundation (state, open flow, plugins, CSP, tracer)

**Files:**
- Create: `tauri-app/src-tauri/src/tracer.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`, `tauri-app/src-tauri/Cargo.toml` (dialog plugin), `tauri-app/package.json` + lockfile (dialog JS), `tauri-app/src-tauri/tauri.conf.json` (CSP, window label/size), `tauri-app/src-tauri/capabilities/default.json`

**Interfaces:**
- Produces: `AppState { store: Arc<ContentStore>, token_service: Arc<TokenService>, auth: AuthService, runner: Arc<UploadRunner>, load_outcome: LoadOutcomeSummary }` constructed in `setup`: resolve dir → `load_content` → build store from outcome graph+settings → `attach_debouncer` → if reserialize flags set, serialize those files → register state. `LoadOutcomeSummary { reserialize: ReserializeFlags (serde), backup_recovered_files: Vec<String> }` stored for `get_initial_state`.
- Tracer: `init(settings)`, `trace(msg)` writing `trace_yyyy-MM-dd_HH-mm-ss-fff.txt` in the data dir when enabled, pruning to newest 5; no-op when disabled/uninitialized (port `Tracer.cs` behavior; 3 adapted tests from `TracerTests.cs`).

- [ ] **Step 1: Write failing tests** — tracer: disabled writes nothing; enabled writes file and prunes to 5 newest; uninitialized trace() does not panic. (State wiring itself is verified in Task 2 via get_initial_state.)
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** wiring + tracer + plugin registration + CSP/capabilities (dialog allow-open only; opener stays https/http default-urls) + window label explicit `"main"`.
- [ ] **Step 4: Run to verify pass** (focused tracer tests + full suite; `npm run build` for frontend compile).
- [ ] **Step 5: Commit** — `feat(tauri): wire app state, plugins, CSP, and tracer`

### Task 2: DTOs and initial-state / settings / categories / cultures commands

**Files:**
- Create: `tauri-app/src-tauri/src/dto.rs`, extend `commands.rs`
- Create: `tauri-app/src-tauri/src/cultures.rs` (embedded candidate list with provenance comment)

**Interfaces:**
- Produces DTOs (Serialize, secret-free): `AccountView{guid,name,is_authenticated}`, `UploadView` (all researched card fields incl. computed `file_exists`, `file_length`, `tags_character_count`, `status_on_deserialization` excluded, `resumable_session_uri` excluded → replaced by `has_resumable_session: bool`), `TemplateView`, `PlaylistView{id,title,account_id}`, `SettingsView` (17 fields minus `client_secret`, plus `has_client_secret: bool`), `StatsView` (the 7 status-bar items + totals computed for idle state).
- Commands: `get_initial_state() -> InitialState { uploads, templates, playlists, accounts, settings, load }`, `get_settings() -> SettingsView`, `update_settings(patch) -> SettingsView` (partial patch; `client_secret: Option<Option<String>>`-style three-state: absent=keep, `""`=clear, value=set; side effects: custom-flag/client changes clear token cache, then immediate serialize), `get_categories() -> Vec<{id,name}>`, `get_cultures(filter: Option<String>) -> Vec<{name, english_name, selected}>` (selected = in current filter list and always first; search matches name/english-name case-insensitively like C#; candidate mother list: embed a static BCP47 list generated at build-of-this-task time from an offline source available on this machine — document provenance in the file header; if no generator is available, embed the list from the `icu_locid` crate's data if its API exposes it, else a curated core list with the limitation recorded).

- [ ] **Step 1: Write failing tests** — DTO redaction: serialized JSON of account/settings/upload views contains no token/secret/session-uri sentinel strings; update_settings secret three-state semantics (keep/clear/set) against a temp store; cultures search/selection ordering (selected first even when not matching search, filter empty = no filter).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add DTOs and initial-state/settings commands`

### Task 3: Upload/template/playlist command layer (CRUD + bulk + image storage)

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`, `tauri-app/src-tauri/src/dto.rs`

**Interfaces:**
- Produces commands (all mutate graph via `with_graph_mut`, save after the closure returns):
  - `update_upload(guid, patch: UploadPatch) -> UploadView` — patch fields map to domain setters (`*_with_length` for title/description/tags using fs metadata length resolved in the command layer; visibility/publish_at via domain setters incl. 15-min rounding; language/category/playlist/thumbnail direct assignment honoring C# interlocks: non-Private visibility clears publish_at — the domain setter does this, use it); stamps `last_modified` with caller-time now. Save: schedule_all_uploads (+ schedule_template_list when template/account changed).
  - `apply_template_to_upload(upload_guid, template_guid, placeholder_txt_path: Option<String>) -> UploadView` — reads .txt body when path given (missing file = empty body), calls domain apply + thumbnail auto-set (exists predicate from command layer, both scans: template thumbnail folder then video folder) + apply_publish_at with existing publish-ats collected from graph; verify-and-pause. Saves S+T.
  - `reset_upload_to_template(guid, attribute) -> UploadView` (attribute enum per research incl. `all`), `set_upload_status(guid, status) -> UploadView` (Pause and reset-status semantics incl. verify gate and BytesSent rule from `UploadViewModel:1014-1052`), `delete_upload(guid)`, `reorder_uploads(ordered_guids)`.
  - `add_files(paths, fallback_account_id) -> { added: [UploadView], result: AddFilesResult }` — sorts paths in the command layer (byte-lexicographic full-path sort, documented approximation of InvariantCulture for the common case), resolves file lengths via metadata, calls graph add_files (consider_automation_dir=false here; the command takes it as a parameter defaulting false for Phase 6 reuse), then service-layer completion per add: thumbnail auto-set + .txt placeholder read (sibling .txt of the video file, case-sensitive `.txt` suffix as C#) via apply-equivalent composition when a template matched, publish-at application with collected existing publish-ats. Synchronous saves (all uploads + list, template list if template_auto_added) mirroring `UploadRibbonViewModel:710-717`.
  - Bulk (drawer) commands: `bulk_delete_uploads(spec: {template: All|None|Guid, status: All|UplStatus, keep_last: bool, account_filter: Option<Uuid>})`, `bulk_reset_status(spec)`, `bulk_reset_attributes(spec)`, `recalculate_publish_at(template_selector, start_date: Option<...>)` — predicate/selector semantics transcribed from `UploadRibbonViewModel:914-1403` (All/None dummies × account filter; confirmations are frontend-side). ResumableSessionUri-nonempty exclusions where C# applies them must be honored via the graph data (dto conversion knows has_resumable_session).
  - Template: `create_template(input)`, `update_template(guid, patch)` (debounced template save; visibility↔schedule interlock via publish_at_schedule presence), `copy_template(guid)`, `delete_template(guid)` (cascade semantics from TemplateList: uploads keep template_id? — transcribe `TemplateList.Delete` behavior: detach uploads (template_id=None) — verify in source), `set_template_account(guid, account_id)` (frontend confirms; command switches + saves both lists), `set_template_image(guid, path: Option<String>, kind: Banner|FallbackThumbnail)` — image storage port: copy into `TemplateImages`/`FallbackThumbnailImages` with collision rename (`image1.png`→`image12.png` pattern from `CopyImageToStorageFolder`), conditional old-image deletion by reference counting across templates/uploads (TemplateImage/Thumbnail test semantics), `get_template_finished_uploads(guid) -> [{video_id,title,exists_on_youtube}]`.
  - Playlist: `update_playlist_title(id, title)` immediate save, `delete_playlist(id)` (save playlists+templates+uploads per C#), `fetch_youtube_playlists(account_id) -> { playlists, status_information }`, `add_playlists(account_id, ids: Vec<String>)` (creates Playlist entities from fetched cache — the command layer fetches first if cache empty; keep simple: fetch then add requested ids).

- [ ] **Step 1: Write failing tests** — command-layer unit tests against a temp-dir store: update_upload save triggers (debounce scheduled flag observable via file mtime/content after flush), apply template placeholder substitution with .txt file, add_files end-to-end on temp video files (template matched by folder, thumbnail sibling found, publish_at slotted, list order sorted), bulk delete keep-last survivor set, template image collision rename + refcount delete, settings secret three-state is Task 2 (not repeated here), category/language assignment round-trips through DTO.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add upload/template/playlist commands`

### Task 4: Image rendering command

**Files:**
- Create: `tauri-app/src-tauri/src/image_render.rs`
- Modify: `tauri-app/src-tauri/Cargo.toml` (`image` crate), `commands.rs`

**Interfaces:**
- Produces: `get_render_image(target: {kind: "template"|"upload", guid} | {path: string}) -> RenderedImage { mime: String, bytes: Vec<u8> }` (Tauri command returning binary via `tauri::ipc::Response`) — guid targets resolve via graph (upload: thumbnail_file_path → template banner → bundled default; template: image_file_path → default), decode PNG/JPEG, shrink to width 1240 keeping aspect (no upscale), cache keyed `(path, mtime)` in a Mutex<HashMap> bounded (evict simplest: clear at >64 entries), missing/undecodable → default image bytes. Path targets (pre-save preview): extension whitelist png/jpg/jpeg + exists + ≤ 32MiB guards, else error. Bundled default copied from `VidUp.UI/images/defaultupload.png` (verify exact source path in repo; if it does not exist, generate a plain placeholder PNG and record that).

- [ ] **Step 1: Write failing tests** — generate a 2000px-wide PNG in temp (image crate encoder in test or hand-built via image crate dev use), assert rendered width == 1240 and mime; guid-missing → default image bytes; path traversal-ish inputs outside whitelist rejected; cache hit returns same bytes after mtime unchanged, re-render after mtime change.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add 1240px image rendering command`

### Task 5: Auth and runner commands + events

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`, `lib.rs` (handler registration, setup wiring of runner sink)

**Interfaces:**
- Produces: `TauriBrowserOpener(AppHandle)` implementing `BrowserOpener` via `app.opener().open_url(url, None::<&str>)` after asserting host == `accounts.google.com` (error otherwise); `TauriUploadEventSink(AppHandle)` implementing `UploadEventSink` emitting `upload:starting|finished|bytes-sent|stats-updated|resumable-session-uri-set` with DTO payloads (stats snapshot converted: durations→seconds f64, no secrets); commands `sign_in(account_guid) -> Result<(), CommandError>` (spawns? No — command is async and awaits completion; cancel registry `Mutex<HashMap<Uuid, CancellationToken>>` in state, duplicate sign-in returns error), `cancel_sign_in(account_guid)`, `sign_out(account_guid)`, `start_uploads(resume_uploads: bool) -> UploaderResultDto` (spawns runner task, emits `upload:session-started` before run and `upload:session-finished {result, dataSent, uploadStopped}` after; AlreadyRunning → error result without session events), `stop_uploads()`, `set_max_upload_kbps(kbps: u64) -> u64` (clamp: ×1024; below 32768 or below half of settings.network_package_size → 0; applies live via throttle handle; not persisted), `set_resume_uploads(bool)` (session-state only, stored in runner-adjacent state; applies from next session — document vs C# live-toggle).
- Runner construction in setup with the sink; `Throttle` limit seeded from... C# default 0 (unlimited) at startup regardless of settings; keep that.

- [ ] **Step 1: Write failing tests** — sink payload serialization (no secret/session-uri fields; stats conversion values), opener host validation (non-Google URL rejected without calling opener), session event synthesis around a fake/quick runner outcome is integration-level: at minimum test the sink DTO conversions and opener guard via unit tests; command-level AlreadyRunning mapping test if feasible without full mock server (reuse a blocking wiremock handler pattern from Phase 2 tests if cheap, else document).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass** (+ `npm run build` still green).
- [ ] **Step 5: Commit** — `feat(tauri): wire auth and upload runner commands with events`

### Task 6: Frontend shell, status bar, drawer, dialogs base

**Files:**
- Create: `tauri-app/src/{api.ts,types.ts,styles.css}`, `tauri-app/src/components/{StatusBar,Ribbon,AdvancedDrawer,ConfirmDialog,Toast,PathField,Selectors,CharCounter}.tsx`, rewrite `App.tsx`, `main.tsx` (keep), delete template assets usage (`assets/react.svg` unreferenced after rewrite — remove import, file may stay harmlessly; do not delete unless trivial)
- Modify: `tauri-app/package.json` (+ `@tauri-apps/plugin-dialog`), `index.html` (title/lang)

**Interfaces:**
- Consumes: Task 2/3/5 commands + events. Produces the shell: 5 tabs with per-tab ribbons (VIDUP tab: About/Donate buttons opening simple static dialogs), left drawer with the 4 expanders wired to bulk commands (confirmations via ConfirmDialog per C# rules: reset-status/reset-attribute always confirm; delete-side confirms only when `status != Finished` or `status == All`; recalculate no confirm), status bar (AppStatus from session events, account filter select, post-upload action select + postpone toggle/process-name (process name persisted via update_settings patch; action/postpone are session state only), max-upload kbps input (500ms debounce, clamps mirrored), autoset-playlists indicator placeholder tied to `auto-setting-playlists-changed` event reserved for Phase 6 — ribbon toggle for AutoSetPlaylists persists setting via update_settings but the timer itself is Phase 6; manual `run_auto_set_playlists` command is Phase 6 too — in Phase 4 the PLAYLISTS ribbon shows the toggle bound to settings and the Set Playlists button disabled with a "Phase 6" tooltip? **Decision:** implement manual run in Task 8 if time-boxed there; otherwise button present but wired in Task 8 — do not ship a dead button claiming function), stats line from `upload:stats-updated` (7 items, "n/a" when idle except totals computed from loaded state), title = product + version from initial state?, window drag-drop for files anywhere on the shell (Tauri drag-drop event → add_files command), ConfirmDialog + Toast/error surface, PathField (display + clear + browse via dialog plugin), Selectors (account/template/playlist/language/category/visibility with account-scoped filtering and dummy All/None handling per screen), CharCounter (100/5000/500 limits, tag count rule incl. quoted-space +2, red over limit).

- [ ] **Step 1: Write failing tests** — frontend has no test runner today; add vitest? **Decision:** skip introducing a frontend test framework in this phase; verification = `npm run build` (tsc strict) + a manual launch checklist recorded in the report (launch built app via `npm run tauri dev`? dev server + webview on this machine may work — attempt and record). Component logic that is pure (counters, filter derivation, clamp) gets unit coverage by extracting to `src/logic.ts` with plain node-run assertions? Keep scope honest: add `logic.ts` pure helpers + a small `node --experimental-strip-types`? Simpler: no new test infra; rely on tsc + manual checklist + Rust-side tests. Document this tradeoff in the report.
- [ ] **Step 2: Implement shell.** Apply the better-ui/better-colors/better-typography rules from the start: concentric border-radius (outer = inner + padding), shadow rings with transparent border fallback for forced-colors mode, `overscroll-behavior: contain` on drawer/dialog/list scroll containers, hover styles only under `@media (hover: hover)`, lucide icons via `currentColor` only, semantic color tokens with checked contrast, tabular numbers for stats/counters, visible focus rings and accessible names on icon-only buttons, drawer/expander transitions honoring `prefers-reduced-motion`.
- [ ] **Step 3: `npm run build` green; attempt dev launch and record outcome honestly.**
- [ ] **Step 4: Commit** — `feat(tauri): add app shell, status bar, drawer, and dialogs base`

### Task 7: Upload screen (list and cards)

**Files:**
- Create: `tauri-app/src/screens/UploadScreen.tsx`, `tauri-app/src/components/UploadCard.tsx`, `tauri-app/src/components/UploadList.tsx`

**Interfaces:**
- Consumes: initial state + upload commands/events. Card fields per research §2.2: header title + drag handle, banner image (get_render_image blob), kebab menu (reset state/pause/remove-combo×5/delete with enable rules), file path + missing warning, title/description/tags with counters+validation+reset buttons, thumbnail path field, template/account/visibility selects (account-scoped candidates), publish-at toggle+date+quarter-time select, video/description language, playlist (+hint), category, status block (color/animation class, start/end, uploaded info, error tooltip from latest status_information). ControlsEnabled = no resumable session; edits debounce 500ms then invoke update commands; template change applies template values (server-side apply or local mirror? Use `apply_template_to_upload` command for template selection change, then refresh view from returned DTO). Account filter derived locally (`All` or account match). Reorder via HTML5 drag-and-drop on card header → `reorder_uploads`. File add via ribbon dialog + shell drop (from Task 6). Progress: bytes-sent events update card progress text; stats events update status bar (shell).

- [ ] **Step 1: Implement** per research field table; `npm run build` green.
- [ ] **Step 2: Manual launch check** (add files from a temp dir with dummy videos, edit fields, verify persistence after restart of app against same data dir — record in report; use a temp data dir via VIDUP_FOLDER_SUFFIX env to avoid touching real Documents).
- [ ] **Step 3: Commit** — `feat(tauri): add upload screen with cards and drag-drop`

### Task 8: Template, playlist, settings screens (+manual auto-set playlists)

**Files:**
- Create: `tauri-app/src/screens/{TemplateScreen,PlaylistScreen,SettingsScreen}.tsx`

**Interfaces:**
- Template: 5 groups per research §3 (display/settings, YouTube standard, advanced, playlist, automation fields as data editing only); mode-conditional fields; visibility↔schedule-toggle interlock (schedule toggle editing itself is Phase 5 — the toggle + numeric fields here, schedule editor button present but opens Phase 5 placeholder dialog); account-change confirm flow; kebab (copy/delete/remove-combo×4/finished-uploads placeholder Phase 5); image/fallback/thumbnail path fields with pickers + rename info hint where the command result reports it.
- Playlist: title edit (immediate save command), read-only id/account, delete confirm; ribbon import button → uses `fetch_youtube_playlists` + checkbox dialog? The import dialog UI is Phase 5 — Phase 4 provides the command path via a minimal inline list? **Decision:** Phase 4 includes a simple import dialog (list from fetch command with checkboxes, excluding already-registered ids, quota/auth error surfaced) because the command layer needs an exercised path; polish moves to Phase 5. Manual "Set Playlists" runs the auto-set orchestration command (Task 3's service exists — if the Rust-side orchestration (grouping/filtering/public-check/add loop) is not yet implemented as a command, implement `run_auto_set_playlists` in Rust in this task (timer itself stays Phase 6; manual trigger + last-run timestamp update included), toggle persists setting only.
- Settings: account section (name edit immediate-save, sign-in/out/delete via commands, kebab, external revoke link via opener), general (tracing toggle/level, network package size kB), language filter (search + selected-fixed list from get_cultures, immediate persist), custom credentials (toggle clears token cache server-side in update_settings; client_id plain, client_secret write-only password field with has-secret indicator), automation delay.

- [ ] **Step 1: Implement**; `npm run build` green.
- [ ] **Step 2: Manual launch check** each screen basic interactions (recorded).
- [ ] **Step 3: Commit** — `feat(tauri): add template, playlist, and settings screens`

### Task 9: UI polish and interface review pass (better-ui / better-interface)

**Files:**
- Modify: `tauri-app/src/styles.css`, `tauri-app/src/components/**`, `tauri-app/src/screens/**` (polish fixes only)
- Create: findings recorded in `tauri-app/PHASE4_REPORT.md` inputs (Task 10 writes the report; this task records its findings into the task report file for Task 10 to roll up)

**Interfaces:**
- Consumes: Tasks 6–8 screens as built.
- Produces: a `better-interface` orchestration review (all seven better-* domains, ranked HIGH/MEDIUM/LOW, evidence-based with file:line and rendered-state checks where possible via dev launch screenshots) and fixes applied for HIGH/MEDIUM findings, with LOW fixes at implementer discretion. Escalation triggers from better-interface (no accessible name, no visible focus, pointer-only reachability, reduced-motion violations, 320px/200% clipping, contrast failures, color-only state, unconfirmed destructive actions, truncated content without recovery path, undiscoverable disclosure, errors naming no recovery, semantic color misuse, motion-only state) are must-fix. Apply better-ui exact values (concentric radii, shadow recipes, image outlines, icon stroke/currentColor, hover media, overscroll containment) across surfaces.

- [ ] **Step 1: Run the better-interface review** over all four screens + shell (load better-accessibility, better-layout, better-writing, better-typography, better-colors, better-ui, better-motion in that order; mark any domain Not reviewed with reason instead of guessing). Capture rendered evidence via dev launch screenshots for each screen where feasible.
- [ ] **Step 2: Fix HIGH and MEDIUM findings** in the screens/styles (prefer deletion/native-element/token fixes per better-interface's cheaper-fix ladder); re-check each fix in the rendered app.
- [ ] **Step 3: `npm run build` green; record before/after notes + remaining LOW findings in the task report.**
- [ ] **Step 4: Commit** — `feat(tauri): polish UI surfaces and fix interface review findings`

### Task 10: Phase 4 report and coverage update

**Files:**
- Create: `tauri-app/PHASE4_REPORT.md`

**Interfaces:**
- Produces: mapping of the 38 Phase-4-deferred C# cases (EventAggregator 5, TemplateImage 8, Thumbnail 20, Tracer 3, BasicTests skip 2) to ported-as-command-tests / superseded-by-Tauri-events / still-deferred (with phase); manual-check records from Tasks 6–8; residuals rollup (new + still-open carried items: MSVC re-verify, powercfg Phase 6, harness CI execution, opener production wiring done?, window-state deviation record, culture list provenance).

- [ ] **Step 1: Write the report** (trace every claim to task reports or recorded manual checks; re-run `cargo test` + `npm run build` and record).
- [ ] **Step 2: Commit** — `docs(tauri): record Phase 4 coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 5 ダイアログ群**: NewTemplate/CopyTemplate/NewPlaylist（本格版）/NewYouTubeAccount/PublishAtScheduleエディタ（最大の難所）/DisplayScheduleConfirmの本格化.
2. **Phase 6 OS連携**: PostUploadAction実行、Automation実行フック、FileSystemWatcher自動取込、タスクバー進捗反映、自動プレイリストタイマー（12時間）.
3. **Phase 7 β / Phase 8 配布**: 実データβテスト、NSIS配布、NOTICE、CIでの.NETハーネス実行とMSVC再検証.
