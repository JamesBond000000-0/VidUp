# VidUp Tauri Phase 2+3 YouTube Foundation & Upload Engine Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Phase 2 (YouTube foundation: OAuth/token cache/query+post services) and Phase 3 (upload engine: session initiation, chunked resumable sending with pre-send throttling, queue orchestration) of the approved design, plus the carried-over first-write-backup race fix, proven by wiremock/loopback golden tests ported from the C# suite.

**Architecture:** New `youtube/` module in the Rust lib crate: error types + StatusInformation creators, token response parser, credential resolution, PKCE/loopback OAuth service, token cache service, query/post services, and the upload engine (session initiation, chunked sender with 308 Range resync, pre-send throttle ring, queue runner with stats/progress tasks). Services take primitive inputs and return values/status-information records; recording into `Upload` entities stays with the caller (Phase 4 command layer / engine), preserving C#'s observable error-code asymmetry without object-graph side effects. All HTTP uses two reqwest clients (standard: 100s timeout; upload: infinite timeout), both with `redirect::Policy::none()`.

**Tech Stack:** Rust, reqwest 0.12 (rustls, form feature to be verified), tokio (add `fs`, `io-util`, `sync`, `net` features), chrono, serde/serde_json, thiserror, sha2, base64, rand (OsRng), urlencoding via reqwest Url builders, mime_guess, tokio-util (CancellationToken), wiremock (dev, present)

**Spec:** `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md` (Phase 2/3 scope §8, YouTube/OAuth §6.2, tests §7)

## Global Constraints

- Existing .NET code is not modified. Phase 1 domain/persistence APIs are consumed as-is; changes to them only where a task explicitly says so (Task 1 backup race touches `persistence/save.rs` only).
- **Carried-over residual (Phase 1 final adjudication):** Task 1 of this plan fixes the first-write-backup completion race before any new wiring relies on it.
- Tokens and client secrets never reach the frontend, events, or logs. Error bodies are kept out of `Debug` output (redacted). Build-time default credentials come from `option_env!("VIDUP_YOUTUBE_CLIENT_ID")` / `option_env!("VIDUP_YOUTUBE_CLIENT_SECRET")` (empty when absent, matching the source-build behavior); custom credentials come from a settings snapshot. No secret material in the repository.
- **Documented deviations from C# (decided here, do not silently "fix" them back):**
  1. Error-wrapping quirk is NOT replicated: auth errors are typed (`ApiResponse` only for HTTP error responses carrying an API body; local/timeout/validation errors are distinct variants). StatusInformation flag mapping follows the typed semantics.
  2. Loopback listener accepts requests until one carries `code`/`error`/`state` query keys (favicon-proof), instead of C#'s first-connection-wins. Validation order after acceptance remains error → code/state missing → state mismatch, and the browser response is still sent before validation.
  3. Authorization URL and all API URLs are fully percent-encoded via URL builders (C# encoded only scope/redirect_uri and concatenated the rest, and sent query values unencoded).
  4. Code-exchange POST sends `scope` as an empty value exactly like C# (kept for wire compatibility; real-E2E gate will confirm Google accepts it — it did for years of C# releases).
  5. Upload body strategy is **chunked PUT (1 MiB chunks, sequential) with per-chunk 308 Range resync**, deviating from C#'s single remaining-body PUT. Observable outcomes (resume position, progress, final videoId, retry budgets) are preserved; wire behavior differs. The Phase 0 spike's `evaluate_resume` is reused; `send_file_chunked` is redesigned, not promoted as-is.
  6. Session URI is persisted immediately on receipt (atomic save via ContentStore), improving on C#'s pre-send-only persistence.
  7. Token cache key is account `Uuid` (C# used object reference identity).
  8. Empty client_id/secret are sent as-is to Google (mirroring C# source builds, which surface Google's `Missing required parameter: client_id`); no client-side early rejection.
  9. `publishAt` is serialized as RFC3339 with the system local offset for that wall time (NaiveDateTime wall-clock domain value + `Local` offset at send time).
- Throttling is **pre-send**: a 3-second sliding window (544 slots × 31.25ms), max delay per check 2s, limit 0 = unlimited, limit is runtime-adjustable via shared atomic. First-chunk burst behavior (empty history ⇒ no delay) matches C#.
- Cancellation: one `tokio_util::CancellationToken` per upload session, propagated to send, throttle sleeps, retry sleeps, token fetch, and post-processing. User cancellation yields `Stopped`, never `Failed`.
- Real-account E2E is NOT part of this plan's automated gates (no credentials/network in CI here); wiremock + loopback-simulated Google flows are. The owner-run E2E checklist is recorded in Task 11's report.
- Verification uses the GNU+MinGW procedure in `tauri-app/TOOLCHAIN.md` (no MSVC linker; verification-only RUSTFLAGS never committed).

## Review Focus

1. **Quota vs auth vs other HTTP errors**: query services return `StatusInformation` for auth/quota and `Err` otherwise; post services record into the upload via returned records (result StatusInformation stays null for non-quota/generic failures — C# asymmetry preserved). Any conflation breaks queue-stop behavior. (Tasks 6, 7, 10)
2. **308 handling**: redirects must never be followed (`Policy::none()` on both clients); per-chunk Range resync must trust the server's received range over local offset. (Task 9)
3. **200/201 without video id**: must re-query resume state, never blindly resend (duplicate-upload risk). (Task 9)
4. **Token cache race**: check-fetch-store serialized by one gate; clear/remove deliberately ungated like C# (a fetch completing after remove may re-cache — documented, mirrored). (Task 5)
5. **Loopback OAuth**: wrong-state/code acceptance, timeout, and secrets in logs/URLs on the wire. (Task 4)

## File Structure

YouTube module (`tauri-app/src-tauri/src/youtube/`):

- `mod.rs` — public facade.
- `error.rs` — `YoutubeError` enum (Auth/ApiResponse/Http{status,reason,body}/Transport/Cancelled/Parse), `HttpStatusError` shape, status-information creators porting `StatusInformationCreatorYoutube` + generic creator (error codes ERR0001/0007-0019/0021-0032/INF0017 as researched).
- `token.rs` — `TokenResponseParser` port (returns access token + expires_in secs / refresh-token-to-store), `AccessToken { token, expires_at: Instant }` with redacted Debug.
- `credentials.rs` — resolution: settings snapshot (use_custom, client_id, client_secret) vs build-time defaults; single `resolve_credentials` used by all flows.
- `auth.rs` — PKCE primitives (random32 base64url, S256 challenge), authorization URL builder (pure, injectable state/verifier/port), interactive flow service: bind loopback → opener trait → accept-until-query-request (10 min timeout) → respond → validate → code exchange → store refresh token (existing-value retention) → persist account list. Sign-out: clear active slot + cache remove.
- `token_cache.rs` — `TokenService`: cache map + single fetch semaphore, `ensure_access_token(account_id, refresh_token, credentials, cancel)`, `clear_all`, `remove(account_id)`, bearer header builder; two reqwest clients owned here or in `client.rs`.
- `client.rs` — `StandardClient` (100s timeout) and `UploadClient` (infinite timeout), both `redirect::Policy::none()`.
- `dto.rs` — API response DTOs (playlists, playlist items, videos) with `items` missing-or-null → empty; playlist-item post request DTO (`kind: "youtube#video"` constant on serialize).
- `playlists.rs` — `get_playlists`, `get_playlist_items` (404 → not_found set), `add_to_playlist`.
- `videos.rs` — `is_public` (50-chunks, missing IDs simply absent from map).
- `thumbnail.rs` — `add_thumbnail` (raw file stream body, mime_guess by extension, unknown → `application/octet-stream`).
- `upload.rs` — engine: session initiation DTO + Slug sanitizer, `initiate_session`, `query_resume_position`, chunked sender (`send_chunked` redesign of the spike incl. finalizing empty PUT and 200-without-id requery), retry budgets (3 tries / 5s, reset on progress, quota immediate-fail), `get_result` 1MiB-delta classification.
- `throttle.rs` — 544-slot ring (31.25ms), 3s window check pre-send, 15s speed stats, shared `Arc<AtomicU64>` limit.
- `queue.rs` — `UploadRunner`: per-session cancel token, predicates, sequential loop, 2s stats + 30s progress tasks, event enum (`Starting`, `Finished`, `BytesSent`, `StatsUpdated`, `SessionUriSet`), post-processing order (thumbnail → playlist only on Finished), quota queue-stop, schedule-progress update + template-list save on data-sent.
- `stats.rs` — `UploadStats` port of the researched computations.

Phase 0 leftovers: `upload_spike.rs` is deleted in Task 9 once the real sender replaces it (its evaluator + tests migrate into `youtube/upload.rs`).

---

### Task 1: Fix first-write backup completion race (carried residual)

**Files:**
- Modify: `tauri-app/src-tauri/src/persistence/save.rs`

**Interfaces:**
- Consumes: `ensure_first_write_backup` (Task 7/Phase 1 final fix), ContentStore serialize paths.

- [ ] **Step 1: Write failing test** — deterministic concurrency test: two threads call serialize on a fresh store concurrently (barrier-synchronized start); assert the backup folder's copy of the target file equals the pre-write content (not post-write). Pre-fix this fails intermittently — to make it deterministic, structure the test to force the interleaving (e.g. hold the winner inside the backup via a large pre-existing file set, or expose the race by starting both threads at a barrier with the backup made slow by many files). If a deterministic reproduction proves impractical, use a bounded stress loop (e.g. 50 iterations of concurrent first writes on fresh stores) and assert the invariant every iteration.
- [ ] **Step 2: Run to verify failure** (at least intermittently / by construction argument in report).
- [ ] **Step 3: Implement** completion synchronization: replace the `AtomicBool::swap` once-gate with a `Mutex<BackupState>` + `Condvar` (NotStarted/InProgress/Done) or an equivalent `OnceLock`-style completion wait — losers wait until the winner's backup copy finishes before their write proceeds. Backup failure still proceeds (documented once-attempt semantics preserved).
- [ ] **Step 4: Run to verify pass** (focused persistence tests + full suite).
- [ ] **Step 5: Commit** — `fix(tauri): synchronize first-write backup completion`

### Task 2: YouTube error types and status-information creators

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/{mod,error}.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`

**Interfaces:**
- Produces: `YoutubeError` (variants per Global Constraints deviation 1) with `is_quota()` (body contains `quotaExceeded`, case-sensitive), `to_status_information(code, message)` helpers porting both creators (auth variant: base AuthenticationError, +AuthenticationApiResponseError and "Server denied authentication" only for ApiResponse variant, inner HttpStatus detail format reproduced exactly; http variant: QuotaError if body contains quotaExceeded else Other, message format `{source: }{message} {status} {reason} with content '{body}'.`, blank message → `"Server denied request"`), generic creator (`Other`, `{source: }{message}: {Type}: {msg}`, blank → `"Something went wrong"`). Error bodies redacted in `Debug`.

- [ ] **Step 1: Write failing tests** — transcribe `StatusInformationCreatorTests.cs` 5 cases (asserts on flags + message contents exactly as researched, incl. full derived strings where the research recorded them).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add YouTube error types and status creators`

### Task 3: Token response parser

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/token.rs`

**Interfaces:**
- Produces: `parse_access_token_response(json: &str, now: Instant) -> Result<AccessToken, YoutubeError>`, `refresh_token_to_store(json: &str, existing: Option<&str>) -> Option<String>` mirroring `TokenResponseParser` (numeric expires_in accepted via serde_json Number→string→parse like C#'s Dictionary<string,string> coercion; blank access_token → Parse error; missing access_token/expires_in → Parse error; no positivity check on expires_in).

- [ ] **Step 1: Write failing tests** — transcribe all 7 `TokenResponseParserTests` cases (expiry asserted as now+3600s±10s window adapted to Instant injection) plus blank-token and null-content cases from the research notes.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): port token response parser`

### Task 4: Credentials, PKCE, and the interactive OAuth flow

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/{credentials,auth}.rs`
- Modify: `tauri-app/src-tauri/Cargo.toml` (`sha2`, `base64`, `rand` or `getrandom`, `tokio` features `net`/`io-util`/`sync` — verify exact feature needs at build time)

**Interfaces:**
- Produces: `resolve_credentials(snapshot: &CredentialSnapshot) -> (String, String)` (custom from snapshot, else build-time `option_env!` defaults); `random_base64url_32()`, `pkce_challenge(verifier)`, `build_authorization_url(client_id, state, challenge, redirect_uri) -> String` (parameter order per research, full percent-encoding per deviation 3); `trait BrowserOpener: Send + Sync { fn open(&self, url: &str) -> Result<(), YoutubeError>; }`; `AuthService` (or free functions) with `sign_in(store: &ContentStore, account_guid: Uuid, opener: &dyn BrowserOpener, cancel: CancellationToken) -> Result<(), YoutubeError>` implementing: snapshot credentials+existing refresh token → bind `127.0.0.1:0` → build redirect_uri from `local_addr` → opener.open(url) → accept loop until query-bearing request or 10min timeout → write meta-refresh HTML response → validate error→code/state presence→state match → exchange code (form order per research incl. `scope=""`) → `refresh_token_to_store` with existing retention → empty → `MissingRefreshToken` error → write into the snapshot-chosen slot via store graph mutation → `serialize_youtube_account_list()`. `sign_out(store, guid, token_service)` clears active slot + cache remove + serialize. Concurrent sign-in for same account rejected via in-progress guid set with RAII guard.

- [ ] **Step 1: Write failing tests** — PKCE known-vector test (RFC 7636 App. B vector verifier→challenge); URL builder exact-string test with injected state/challenge/port; loopback integration test with fake opener that itself issues the redirect request (reqwest GET to redirect_uri with `?code=...&state=...` — state captured from the URL passed to the fake opener) against a wiremock token endpoint: asserts stored refresh token (new / retained-when-absent), account list file written, wrong-state rejection, timeout variant type with shortened timeout injection if the design allows (else skip timeout test and say so).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.** Browser opener production impl is out of scope here (trait only + a recording fake in tests); record the Phase 4 wiring obligation in the report.
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add OAuth interactive flow with loopback listener`

### Task 5: Token cache service and HTTP clients

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/{client,token_cache}.rs`

**Interfaces:**
- Produces: `client::standard_client()`, `client::upload_client()` (shared instances via OnceLock or owned by TokenService — implementer's choice, documented); `TokenService { clients, cache: Mutex<HashMap<Uuid, AccessToken>>, fetch_gate: Semaphore }` with `ensure_access_token(account_id, refresh_token, credentials, cancel) -> Result<AccessToken, YoutubeError>` (gate-serialized check→fetch→store; refetch when missing or expiry−now < 60s — strictly `<`, exactly-60s still valid; fresh token returned as-is even if already expiring), `bearer_header(...)`, `clear_all()`, `remove(account_id)` (unknown = no-op, neither takes the gate), `build_authenticated_request(method, url, account...)` helper returning a reqwest RequestBuilder with Authorization set.

- [ ] **Step 1: Write failing tests** — wiremock token endpoint: ensure caches (second call no HTTP), refetch near expiry (inject expires_in=30 → second ensure refetches; expires_in=3600 → no refetch), concurrent ensures (32 tasks, mixed clear/remove/ensure like HttpHelperTests) never panic/dirty-cache-error and only Auth-class errors surface for the unauthenticated account, remove(unknown) no-op. Redacted Debug assertions for AccessToken.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add token cache service and HTTP clients`

### Task 6: Query DTOs and playlist/video query services

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/{dto,playlists,videos}.rs`

**Interfaces:**
- Produces: DTOs with `items` missing-or-null → empty (`null_as_empty` custom deserializer, Phase 1 pattern); nested snippet/status/resourceId as `Option` with documented skip-vs-error choice (plan decision: item missing snippet/status/resourceId → skip item, matching robust reading; note deviation from C# NRE); `get_playlists(token_service, account_id, refresh, creds) -> Result<GetPlaylistsOutcome, YoutubeError>` where outcome = `{ playlists: Vec<PlaylistApi{id,title}>, status_information: Option<StatusInformation> }` (auth/quota → Some + partial list kept; pagination loop, no recursion, no page cap but same-token loop guard: if nextPageToken repeats the previous token, stop — documented safety deviation); `get_playlist_items(inputs: &[(playlist_id, account...)]) -> ...` returning map + `not_found: HashSet<String>` (404 per playlist, partial results kept, auth/quota short-circuit) ; `is_public(...)` with `chunks(50)`, duplicate response ids last-wins (documented deviation from C# Dictionary.Add throw).

- [ ] **Step 1: Write failing tests** — wiremock: two-page playlists pagination; items missing and items:null both empty; playlist items 404 → not_found contains id, other playlist still processed; is_public 51 ids → 2 requests (50+1), 50 ids → 1 request, missing id absent from map, privacyStatus public/non-public mapping; quota 403 body → outcome carries quota StatusInformation (ERR0019/0016/0014 codes asserted); non-quota 500 → Err.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add playlist/video query services`

### Task 7: Post-processing services (add to playlist, thumbnail)

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/thumbnail.rs`, extend `playlists.rs`
- Modify: `tauri-app/Cargo.toml` (`mime_guess`)

**Interfaces:**
- Produces: `add_to_playlist(...) -> AddToPlaylistOutcome { success: bool, status_information: Option<StatusInformation>, upload_records: Vec<StatusInformation> }` preserving the C# asymmetry exactly (auth/quota → both result and upload_records; non-quota/generic → upload_records only, result None; precondition unmet → success with no records; cancelled → success=false, no records), error codes ERR0010/0011/0012/0001; `add_thumbnail(...) -> Result<bool, Vec<StatusInformation>>`-shaped outcome with preconditions (videoId/thumbnail path/exists — existence checked by caller-injected predicate or std::fs in service? Keep service fs-free: caller passes `thumbnail_exists: bool` and an async-stream factory? Simplest faithful shape: service takes `thumbnail_bytes: Vec<u8>`? For large thumbnails streaming matters little (images are small); plan decision: caller reads file bytes (Phase 4/engine), service takes bytes + mime from path extension (mime_guess, unknown → `application/octet-stream`). Cancellation → (false, no records).

- [ ] **Step 1: Write failing tests** — wiremock: precondition skips (no HTTP), auth error records both, quota records both, non-quota records upload-only, generic transport error records upload-only ERR0001; thumbnail: no-file precondition true, mime from .png/.jpg/unknown, auth ERR0007/http ERR0008 records, cancelled ERR-free false.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add playlist/thumbnail post-processing services`

### Task 8: Upload session initiation and resume query

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/upload.rs` (session initiation + query; sender lands in Task 9)

**Interfaces:**
- Produces: `initiate_session(upload_view, file_length, mime, token_service...) -> Result<String, UploadFailure>` — POST DTO (snippet: title/description/tags/defaultAudioLanguage/defaultLanguage with `-`→`_` replacement on language names/categoryId numeric-or-null; status: privacyStatus lowercased visibility, publishAt RFC3339-with-local-offset only when present), Slug sanitizer (0x20..=0x7E and tab kept, else `_` per char), headers Slug/X-Upload-Content-Length/X-Upload-Content-Type/Authorization, `Location` header → session URI (immediately persisted by caller via store — return the URI and let engine persist before first PUT, per deviation 6; provide the persist call in Task 10's engine, here just return it). Retry: max 3 attempts, 5s cancellable waits, quota → immediate Fail, auth → record ERR0030 + retry, http → ERR0031, generic → ERR0032, exhausted → ERR0029.
- `query_resume_position(session_uri, file_length, ...) -> Result<ResumeOutcome, UploadFailure>` — empty PUT `Content-Range: bytes */{len}`, evaluate via ported `evaluate_resume` (migrated from upload_spike.rs, keeping its tests), same 3×5s retry shape (ERR0025/0026, quota immediate, ERR0022 exhausted).

- [ ] **Step 1: Write failing tests** — wiremock: initiation success asserts method/URL query (`part=snippet,status&uploadType=resumable`), JSON body fields (languages underscore-replaced, categoryId number, publishAt present/absent), Slug header sanitization (Japanese filename → underscores), Location returned; quota 403 → immediate fail after 1 attempt; 500 → 3 attempts then fail. Query: 308 Range bytes=0-999 → Resume(1000); 200 with id → Completed(videoId); 200 without id → Failed-path retry then fail.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add upload session initiation and resume query`

### Task 9: Chunked sender with 308 resync and pre-send throttle

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/throttle.rs`
- Modify: `tauri-app/src-tauri/src/youtube/upload.rs`; delete `src-tauri/src/upload_spike.rs` (migrate its evaluator + tests first)

**Interfaces:**
- Produces: `Throttle` (544-slot ring, 31.25ms slots, 3s-window check before send, ≤2s waits sliced, `Arc<AtomicU64>` limit, 15s speed stats, clock-injectable internally for tests via `Instant` params on the pure decision function `should_delay(now_slot, history...) -> Duration`); `send_chunks(...)` — sequential 1MiB PUTs (last chunk remainder), `Content-Range: bytes {start}-{end}/{total}` on **every** chunk PUT incl. offset 0 (total is always known; the C# single-PUT no-header-at-offset-0 special case does not apply to the chunked strategy), with `Content-Length` = chunk length; per-chunk 308 → resync offset from `evaluate_resume` (Range end+1; no/invalid Range → 0 per evaluator, documented), 200/201+id → Completed, 200/201 without id → resume query (Task 8) then continue/finish accordingly, other statuses → retry budget (3 tries per position, 5s waits, budget resets when server position advances, quota → immediate Fail), offset==total before sending → finalizing empty PUT `bytes */{total}`; pre-send throttle check before every chunk; cancellation checked between chunks and during sleeps; progress callback `(bytes_sent)` invoked per chunk (throttle-recorded position, corrected by server Range on resync).
- `get_result(initial_bytes, final_bytes, stopped: bool) -> UploadResult` with strict `> 1MiB` delta rule.

- [ ] **Step 1: Write failing tests** — throttle pure-logic tests (window sums, cap, zero=unlimited, speed stats incl. short-history divide); wiremock sender tests: happy path 3 chunks with 308s (Range asserted each time), partial-chunk resync (308 Range less than sent → next PUT starts at Range+1), 200-without-id → query → resume → completes, quota mid-send → immediate stop, cancel during throttle wait → Stopped without further requests, finalizing PUT when offset==total (mock resume Completed path). Timing asserts are lower-bounds only.
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** (delete upload_spike.rs only after its evaluator tests pass from the new home).
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add chunked resumable sender with pre-send throttling`

### Task 10: Queue orchestration (Uploader port)

**Files:**
- Create: `tauri-app/src-tauri/src/youtube/{queue,stats}.rs`
- Modify: `tauri-app/src-tauri/src/youtube/mod.rs`, `persistence/save.rs` (only if a store accessor for progress/graph mutation is genuinely missing — justify in report)

**Interfaces:**
- Produces: `UploadRunner` over `ContentStore`: `run(session_params) -> Result<UploaderResult, ...>` with per-session `CancellationToken` (fresh each run, `stop()` cancels current), predicates (Ready always; Failed/Stopped only when resume flag on; file-exists via injected predicate or std::fs in runner — runner is not pure domain, fs is fine here), sequential loop mirroring Uploader.cs:227-316 incl. unauthenticated ERR0017 path, `Finished`-only post-processing (thumbnail then playlist, records appended via graph mutation), quota queue-stop, unexpected-error stop-session, `updateSchedules` + template serialize when data sent, 2s stats task (bytes-sent + stats events), 30s progress persist (only when ≥30s since last), events enum emitted via a callback sink trait (the Phase 4 command layer will forward to Tauri events; tests collect into a Vec). `UploadStats` computations per research (failed upload counts only sent bytes; zero-state no-NaN rules).

- [ ] **Step 1: Write failing tests** — wiremock end-to-end (initiation→chunks→thumbnail→playlist) for one upload asserting final status Finished + videoId recorded + files persisted; two-upload queue with quota error on first → second untouched; stop() during chunked send → Stopped, resume run continues from server Range; unauthenticated account → ERR0017 + Failed, session continues to next upload; stats golden adapted from UploadStatsTests (0.15 progress case with real byte counts, zero-upload zeros, zero-byte file 100%).
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run to verify pass.**
- [ ] **Step 5: Commit** — `feat(tauri): add upload queue orchestration`

### Task 11: Phase 2+3 report and coverage update

**Files:**
- Create: `tauri-app/PHASE23_REPORT.md`; update `tauri-app/PHASE1_REPORT.md` residuals pointer if the implementer shows a cleaner place (optional, justify).

**Interfaces:**
- Produces: mapping of the remaining 68 deferred C# cases (P2 18 / P3 12 / P4 38 per Phase 1 recount) to ported/deferred-with-phase; wiremock/loopback test inventory; chunked-vs-single-PUT deviation record; owner real-E2E checklist (dedicated test account: first sign-in, re-sign-in refresh retention, one real upload incl. thumbnail+playlist, resume after kill mid-upload, quota behavior spot-check); residuals carried to Phase 4+ (Tauri command wiring for sign-in/browser opener, playlist auto-add timer orchestration, MSVC re-verify, powercfg admin check, harness first CI execution incl. non-empty dict shape capture).

- [ ] **Step 1: Write the report** (trace every number to task reports or the fresh full-suite run in this task).
- [ ] **Step 2: Commit** — `docs(tauri): record Phase 2+3 coverage and E2E checklist`

---

## 後続プラン（本計画の範囲外）

1. **Phase 4 フロント主要画面**: Tauriコマンド層（サインイン含む）、ブラウザ起動配線、メイン4画面＋ステータスバー、プレイリスト自動付与タイマー.
2. **Phase 5 スケジュールエディタ / Phase 6 OS連携（自動化フック・ウォッチャー・powercfg出口条件） / Phase 7 β・Phase 8配布**: 設計§8のとおり。
