# Tauri Phase 2+3 Report — YouTube Foundation, Upload Engine, and Coverage Update

Date: 2026-12-10
Branch: `feat/tauri-phase0-spike` (continued; PR #4 updated by push at phase end)
Base before Task 1: `a2a131d`; last Phase 2+3 code commit before this report: `5ffc8ae`
Scope of this report: documentation only. No Rust or C# code was changed for this report.

This report supersedes the coverage counts in `PHASE1_REPORT.md` (which is left
unaltered as the historical Phase 1 snapshot: its 130-case recount and its
Phase 0/1 splits are carried forward unchanged below, and its residuals are
rolled up in “Residuals”).

## Executive summary

- Phase 2+3 Tasks 1–10 are code-complete and review-clean per the SDD ledger
  (`progress.md`), including review fix rounds for Task 6 (already-not-found
  playlist parity, `0c60fdf`) and Task 10 (save-failure surfacing + RAII
  session guard, `5ffc8ae`).
- Fresh full Rust suite for this report (GNU+MinGW procedure in
  `tauri-app/TOOLCHAIN.md`): **453 passed, 0 failed** (435 lib + 0 bin + 18
  integration + 0 doc-tests), exit code 0 — verified on two consecutive runs
  in this task (before and after writing this documentation-only report; code
  tree identical). See “Fresh verification run” for the flake caveat that
  accompanies this result.
- Coverage of the 130 recounted C# executed cases: **84 ported** (15 Phase 0 +
  47 Phase 1 + 18 Phase 2 + 4 Phase 3), **6 superseded by design** (the C#
  `ThrottledBufferedStream` cases, whose producer/consumer stream was
  deliberately not ported — see the deviation record), **38 still deferred
  to Phase 4**, and — kept in a visually distinct bucket so it cannot be
  misread as ported — **2 pin-pending/hardening** (the `ConstantsTests` pair:
  the implementation landed in Task 10 but no discriminating Rust test pins
  the C# edge; see the Phase 3 matrix row and Residuals §H). Arithmetic:
  84 + 6 + 38 + 2 = 130. Of the 68 cases deferred at the end of Phase 1, this
  plan accounts for 30 (18 Phase 2 + 12 Phase 3) and leaves the 38 Phase 4
  cases untouched.
- Everything proven in this phase is proven against wiremock servers, a
  loopback listener with a fake browser opener, or pure-function unit tests.
  **No test in this phase contacts Google, needs credentials, or proves real
  Google behaviour** (details and explicit non-claims in “Wiremock/loopback
  test inventory”). Real acceptance is gated on the owner E2E checklist below,
  which cannot run until Phase 4 wires the production browser opener and
  Tauri commands.

## Fresh verification run (this report)

Procedure per `tauri-app/TOOLCHAIN.md`, from `tauri-app/src-tauri/`:

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin;" + $env:PATH
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Result (exit code 0; run twice in this task with identical results — the
second run confirms the green after this documentation-only file was written,
the code tree being unchanged):

```text
running 435 tests
test result: ok. 435 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 18 tests
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Total: 435 + 0 + 18 + 0 = **453 passed**. This matches the Task 10 fix-round
full-suite result (435 lib + 18 integration) in `task-10-report.md`.

Flake caveat (transparency, from the ledger): at Task 10 completion the
controller’s first full rerun showed 432/435 lib passing (3 failures, names not
captured due to filtered output), followed by two fully green reruns. This
report’s two fresh runs are both fully green, but that earlier observation
stands: timing-sensitive tests exist somewhere in queue/throttle/debounce,
their names were not captured, and **flake hardening remains an open residual**
(see “Residuals” §I). A future failure should be re-run once with unfiltered
output and the failing names recorded before any hardening is attempted.

## Phase 2+3 task inventory (all numbers trace to task reports / ledger)

| Task | Commit(s) | Deliverable | Full-suite count at completion (task report) |
|---|---|---|---|
| 1 | `5d59f1e` | First-write backup completion synchronization (condvar gate) in `persistence/save.rs` | 256 lib + 18 integration |
| 2 | `d9edecd` | YouTube error types (`YoutubeError`/`HttpStatusError`) + status-information creators | 266 lib + 18 |
| 3 | `64fe694` | Token response parser (`parse_access_token_response`, `refresh_token_to_store`) | 282 lib + 18 |
| 4 | `3c295c5` | Credentials resolution, PKCE helpers, loopback OAuth interactive flow (`AuthService`, `BrowserOpener` trait), standard client | 304 lib + 18 |
| 5 | `82e4c77` | Token cache service (`TokenService`, fetch gate, cache) + shared standard/upload clients | 319 lib + 18 |
| 6 | `45f3d0e`, fix `0c60fdf` | Query DTOs + playlist/playlist-item/video query services; fix restores C# parity for already-not-found inputs | 350 lib + 18, 352 after fix |
| 7 | `4a2d020` | Post-processing services: `add_to_playlist`, `add_thumbnail` (fs-free `ThumbnailData`); privatizes post-DTO `kind` (discharges a Task 6 minor) | 369 lib + 18 |
| 8 | `5cd64de` | Upload session initiation + resume query; `evaluate_resume` migrated from the Phase 0 spike | 398 lib + 18 |
| 9 | `9da2a7b` | Chunked resumable sender (1 MiB PUTs, 308 resync) + pre-send throttle ring; deletes `upload_spike.rs` after its tests pass from the new home | 414 lib + 18 (arithmetic: 416 total − 9 spike tests + 25 new = 432) |
| 10 | `b0edabc`, fix `5ffc8ae` | Queue orchestration (`UploadRunner`, stats task, events) + `UploadStats` port; fix surfaces save/schedule failures (ERR0028 capture / typed propagation) and adds the RAII session guard | 428 lib + 18, 435 after fix (453 total) |
| 11 | this report | `PHASE23_REPORT.md` (coverage, deviation record, E2E checklist, residuals) | fresh run above: 453 passed |

Counts beyond C# cases: most tasks added Rust-only edge tests with no 1:1 C#
counterpart (e.g. Task 6’s explicit-`"items": null` strengthening, Task 9’s
16 pure throttle tests for a stream that was not ported, Task 10’s queue
lifecycle tests). Those extra tests are **not** counted as ported C# cases in
the matrix below; only the C# cases named there are.

## Coverage update: the 68 deferred cases, accounted

Starting point (`PHASE1_REPORT.md` recount, arithmetic unchanged): 130 C#
executed cases = 15 ported Phase 0 + 47 ported Phase 1 + 68 deferred
(Phase 2: 18, Phase 3: 12, Phase 4: 38).

Status key: **Ported** = a Rust test pins the C# case (adaptations/deviations
noted); **Pin-pending** = implementation landed but no discriminating Rust
test pins the C# case yet (counted separately from Ported — owner:
hardening); **Superseded** = deliberately not ported as a case because the
Task 9 design replaces the mechanism (per-case correspondence in the
deviation record, but not counted as ported); **Deferred** = untouched this
plan, owning phase named.

### Phase 2 deferred group (18) — all 18 ported in this plan

| C# file / group | Cases | Status | Phase 2+3 ref |
|---|---:|---|---|
| ApiResponseNullTests.cs (4: playlists/playlist-items/videos responses without `items`; playlists response with `items` parses) | 4 | Ported | Task 6 DTO tests (`youtube/dto.rs`): missing `items` **and** explicit `"items": null` both deserialize empty for all three responses, plus wiremock list tests; one with-items parse case. Explicit-null empty is a documented strengthening over C# (BUG-17 comment in the C# file) |
| HttpHelperTests.cs (2: `ParallelAccess_ClearAndRemove_DoNotCorruptCache`; `RemoveAccessToken_NullAccount_DoesNotThrow`) | 2 | Ported (1 adapted) | Task 5 (`youtube/token_cache.rs`): 32-task concurrent clear/remove/ensure port (only `Auth` surfaces, zero HTTP, no panics). Null-account adapted: the Rust `remove(account_id: Uuid)` signature cannot be null, so the intent is pinned by `remove(unknown)` no-op tests (empty and populated cache) |
| StatusInformationCreatorTests.cs (5 golden creator cases) | 5 | Ported (1 typed deviation) | Task 2 (`youtube/error.rs`): all 5 transcribed with exact-message asserts. Case 2 (`IsApiResponseError=true` with non-HTTP inner) is the documented typed deviation: unrepresentable in the Rust enum — non-HTTP inner ⇒ `Auth` without the API-response flag/text, HTTP inner ⇒ `ApiResponse` |
| TokenResponseParserTests.cs (7: access-token parse, refresh-token retention) | 7 | Ported (documented deviations) | Task 3 (`youtube/token.rs`): all 7 transcribed (expiry via injected `Instant` instead of the C# ±10 s window). Deviations: token fields must be JSON strings (no C# dictionary stringification of scalars); `expires_in` via the brief-prescribed number→string→`i32` coercion. Full deviation/residual list: Residuals §B2 |
| **Subtotal Phase 2** | **18** | **18 ported, 0 deferred** | |

### Phase 3 deferred group (12) — 4 ported, 6 superseded by design, 2 pin-pending

| C# file / group | Cases | Status | Phase 2+3 ref |
|---|---:|---|---|
| ConstantsTests.cs (2: `ByteMegaByteFactor` = 2^20; `CurrentFileMbLeft` uses the correct factor) | 2 | **Pin-pending/hardening — NOT ported** | Task 10 (`youtube/stats.rs`): `BYTE_MEGA_BYTE_FACTOR = 1024 * 1024` (`stats.rs:13`, definition only — no test asserts its equality) and `current_file_mb_left`/`mb_of` arithmetic landed with the stats port, but the only Rust pins are at 0 and 2 MiB → 2, values a wrong factor (e.g. the old 1048567 typo) would also pass. The discriminating C# edge (1,073,740,808 bytes → 1023 MB, `VidUp.Test/ConstantsTests.cs:24-38`) is **not** pinned. Counted in the pin-pending bucket, not as ported; pin residual in Residuals §H |
| UploadStatsTests.cs (4: gate release on throw; failed-upload progress 0.15; zero/NaN guards; zero-byte file = 100%) | 4 | Ported (1 adapted) | Task 10 (`youtube/stats.rs`): all 4 adapted tests present (`update_without_initialize_is_zero_and_lock_released` adapts the throw-and-release case: the Rust update is total and the lock provably stays usable; 0.15 failed-upload case; zero-state zeros; zero-byte 100%) |
| ThrottledBufferedStreamTests.cs (6: read round-trip; read with start position; failing base stream throws instead of hanging; dispose releases file lock; dispose unblocks waiting reader; concurrent read/speed polling) | 6 | **Superseded — not ported as cases, no owning phase** | Task 9 deliberately does **not** port the producer/consumer `ThrottledBufferedStream` (task report: “producer/consumer streaming not ported; the sender reads chunks itself”). The throttle *decision/speed logic* is ported as pure functions (16 tests) and the sender is wiremock-tested, but no Rust `Stream.Read` analogue exists to pin these 6 cases against. Intent coverage and gaps are itemised in the deviation record below. Counting these as “ported” would overclaim; counting them as “deferred to Phase 4” would imply a literal stream port Phase 4 never plans to build. They are therefore retired by design, pending any future architecture change that reintroduces a buffered stream |
| **Subtotal Phase 3** | **12** | **4 ported, 6 superseded, 2 pin-pending, 0 deferred** | |

### Phase 4 deferred group (38) — all 38 still deferred to Phase 4

Untouched by this plan (no Phase 2+3 task claimed them; partial domain/service
equivalents do not count the C# ViewModel cases as ported, per the Phase 1
matrix rule):

| C# file / group | Cases | Owning phase |
|---|---:|---|
| EventAggregatorTests.cs (5) | 5 | Phase 4 (front-end foundation) |
| TemplateImageFileHandlingTests.cs (8) | 8 | Phase 4 (main screens, image display/storage side effects) |
| ThumbnailFileHandlingTests.cs (20) | 20 | Phase 4 (main screens; Task 6 candidate-scan logic + Task 7 `add_thumbnail` service are domain/service seeds only — these cases assert ViewModel-driven file copy/delete) |
| TracerTests.cs (3) | 3 | Phase 4 (app foundation/logging; no tracer exists yet — debounce callbacks still swallow errors pending one) |
| BasicTests.cs skipped pair (`FirstStart`, `ReferencesAreEqual`) | 2 | Phase 4 (app shell/view models) |
| **Subtotal Phase 4** | **38** | 5 + 8 + 20 + 3 + 2 |

### Reconciliation to 130

```text
Ported:        Phase 0 15 + Phase 1 47 + Phase 2 (this plan) 18 + Phase 3 (this plan) 4 = 84
Superseded:    Phase 3 ThrottledBufferedStream cases (Task 9 design)                    =  6
Still deferred: Phase 4                                                                 = 38
Pin-pending:   Phase 3 ConstantsTests cases (implementation landed, edge unpinned)     =  2
                                                                                      -----
Total                                                                                 = 130  ✓

Of the 68 deferred at end of Phase 1: 18 + 12 = 30 accounted in this plan
(22 ported + 6 superseded + 2 pin-pending); 38 remain for Phase 4. 30 + 38 = 68  ✓
```

Resume-evaluator note (no double count): the 8 `ResumePositionEvaluatorTests`
cases were counted as ported in Phase 0 (`upload_spike`). Task 8 migrated
`evaluate_resume` to `youtube/upload.rs` with its 8 tests passing from the new
home, and Task 9 then deleted the spike — the cases stay counted once, under
Phase 0.

## Wiremock/loopback test inventory (Phase 2+3)

What “proven” means here: every network-touching test runs against a local
mock — either a real loopback TCP listener driven by a fake browser opener
(Task 4 sign-in), or a wiremock `MockServer` on loopback injected through the
crate-internal `*_with_endpoint` seams (production endpoint strings are `pub
const`s but are never contacted by tests). Pure-logic tests (error creators,
token parser, DTO null handling, throttle formulas, stats arithmetic,
`evaluate_resume`, slug/`publishAt` formatting, `get_result`) use no network
at all. Per-module **YouTube-subset** lib test counts (188 of the 435 lib
tests; from `cargo test --lib -- --list` at this report): auth 16, credentials
5, client 3, dto 6, error 10, playlists 25, videos 9, thumbnail 10, token 16,
token_cache 13, upload 38, throttle 16, queue 13, stats 8.

### Proven without network or credentials

- **Sign-in flow mechanics (Task 4, loopback + wiremock token endpoint):**
  authorization-URL shape/order and PKCE challenge (RFC 7636 vector), bind to
  `127.0.0.1:0` and redirect-URI construction, meta-refresh HTML written
  before validation, validation order (`error` → missing code/state → state
  mismatch) with zero token-endpoint calls on rejection, favicon/query-less
  request skip, 150 ms injected timeout → `Auth` + guard release,
  pre-cancellation → `Cancelled` with the opener never called, concurrent
  same-account sign-in rejection, unknown-account rejection.
- **Token exchange wire shape (Tasks 4–5, wiremock):** code-exchange form
  field order/values including `scope=""` as *sent by our client*, PKCE
  cross-check (`pkce_challenge(verifier from body) == challenge in URL`),
  refresh retention (response token kept, else existing kept), blank/missing
  refresh token → auth error, token-endpoint non-success → `ApiResponse`,
  slot selection (default vs custom) and `accountlist.json` persistence,
  sign-out clears only the active slot + cache removal.
- **Token cache (Task 5, wiremock):** cache hit makes exactly 1 token call;
  near-expiry (30 s) just-fetched token returned as-is then refetched; strict
  60 s margin boundary as a pure helper; fetch gate serializes check→fetch→
  store (32-task concurrent port); missing/blank refresh token fails locally
  with zero HTTP; `Bearer` header sensitivity/redaction; both clients have
  `redirect::Policy::none()` (308 not followed — pinned on wiremock).
- **Query services (Task 6, wiremock):** two-page pagination with on-the-wire
  query params, missing/`null` `items` → empty, playlist-items 404 →
  `not_found` with other playlists processed, already-not-found inputs are
  now fetched and excluded (fix round) with auth/quota short-circuit and
  500 → `Err` pinned, `is_public` 50-id chunking (51 ids → 2 requests),
  quota bodies → ERR0016/0014/0019 with partial results kept, auth → ERR0015/
  0013/0018, non-quota 500 → `Err(Http)` for all three, same-token pagination
  loop guard.
- **Post-processing (Task 7, wiremock):** playlist POST JSON body with
  constant `kind`, thumbnail POST raw bytes (non-multipart) with MIME from
  extension, the C# records asymmetry (auth/quota recorded both places;
  non-quota/generic upload-only; thumbnail quota *not* special-cased), and
  precondition short-circuits issuing zero HTTP.
- **Upload session (Task 8, wiremock):** initiation DTO/headers on the wire
  (`part=snippet,status&uploadType=resumable`, `Slug` sanitization,
  `X-Upload-Content-Length/Type`, language `-`→`_`, `publishAt` 4-digit
  fraction + local offset / key omitted when unset, `Location` returned);
  quota → 1 attempt with no exhausted record; 500/auth → `[ERR0031×3,
  ERR0029]` / `[ERR0030×3, ERR0029]`; resume query 308 Range parsing, 200+id
  → Completed, 200-without-id → retry path, cancel-during-wait → `Stopped`
  with prior records only.
- **Chunked sender + queue (Tasks 9–10, wiremock):** sequential 1 MiB PUTs
  with exact `Content-Range`/`Content-Length` per chunk, partial-308 resync
  to range-end+1, finalizing empty PUT at offset==total, quota mid-send
  stops immediately, retry-with-resume-query exhaustion (ERR0021), cancel
  during throttle wait → `Stopped` with no further requests; queue-level
  initiation→3 chunks→thumbnail→playlist e2e with persisted
  `uploads.json`/`templatelist.json` and event order, quota leaving the next
  upload untouched, stop-mid-send → resume run querying Range and continuing
  at 1 MiB with no new initiation, unauthenticated ERR0017 branch, stats
  tick/progress persist under shrunk test-seam intervals, and the Task 10
  fix-round failure paths (post-send/post-init serialize sabotage →
  ERR0028 capture, template-list persist failure → typed `Err`, aborted run
  releasing the session slot and stopping the stats task).
- **Redaction (Tasks 2–5):** HTTP bodies, access tokens, client secrets and
  bearer headers are absent from `Debug`/`Display` output (pinned by tests
  feeding secret material and asserting absence + redaction markers).

### Explicitly NOT proven (no network, no credentials, by design)

- **Real Google acceptance of `scope=""`** in the code-exchange form. Our
  tests prove our client *sends* an empty `scope` in the C#-prescribed field
  order; whether Google’s token endpoint accepts it today is unproven.
- **Real resumable-session behaviour.** Session-URI lifetime/expiry, the
  real `Range` header format on 308 responses, whether Google accepts
  sequential 1 MiB chunk PUTs (incl. the finalizing empty PUT and explicit
  `Content-Range` on chunk 1), Completed-response `id` shape, and server
  behaviour after a process is killed mid-PUT are all modelled by wiremock
  assumptions, not observed.
- **Production browser-opener wiring.** `BrowserOpener` is a trait; tests use
  a fake that captures the URL and drives the loopback redirect itself. No
  platform opener (system-browser launch) exists yet — Phase 4 must supply
  one and construct `AuthService`/`TokenService` as single managed instances
  behind Tauri commands.
- **Real OAuth consent / refresh-token issuance and retention** against a
  real Google account and a real Desktop-app OAuth client, for both the
  build-time-default and custom-credentials paths; attribution of quota to
  the correct Cloud project.
- **Real Data API acceptance** of query/post/thumbnail payloads (DTO field
  names/values are wire-asserted against our mocks, which encode our reading
  of the C# code, not Google’s responses), real `quotaExceeded` bodies, TLS
  and redirect behaviour of the real endpoints.
- **End-to-end process-kill resume** (kill −9 mid-upload, relaunch, resume
  from the server-side session). The queue test proves in-process
  stop-then-rerun resume against a mock session; it does not prove a killed
  process resumes against Google.
- **MSVC build, GUI behaviour, and .NET↔Rust bidirectional file compatibility**
  (Phase 1 harness still never executed — see Residuals).

## Deviation record: chunked sender vs C# single-PUT (Task 9, consolidated)

For the permanent record, in one place (source: `task-9-report.md` and the
module docs in `youtube/upload.rs` / `youtube/throttle.rs`):

**C# mechanism.** `YoutubeVideoUploadService.UploadAsync` creates one
`ThrottledBufferedStream` over the file (starting at `BytesSent`, with a
producer/consumer buffer) and sends the whole remaining file as a **single
PUT** on the upload client. Throttling happens *during* the read inside the
stream; progress/speed are read from the stream position; on failure the
stream is recreated at the resume position obtained from a resume query, and
the retry loop repeats.

**Rust mechanism (this plan).** `send_chunks` sends **sequential 1 MiB PUTs**
(each with explicit `Content-Range: bytes {start}-{end}/{total}` and
`Content-Length`, on the infinite-timeout/no-redirect upload client). The
pre-send throttle records chunk bytes into the ring *after reading, before
the PUT*, and delays before the next chunk. A 308 resyncs the offset from
`Range` per chunk; `offset >= total` sends a finalizing empty PUT
(`bytes */{total}`, `Content-Length: 0`); 200/201 without `id` resolves via
one resume query; retry budget resets when the server-confirmed position
changes. Progress callbacks report **server-confirmed offsets**, not
mid-transfer stream positions.

**Consequences / accepted deviations** (all documented in code docs):

1. More HTTP requests (one PUT per MiB; a 308 round-trip per chunk) and
   coarser throttle granularity: up to 1 MiB can be sent before the next
   delay decision, where C# throttled continuously during reads.
2. Progress, `bytes_sent` on stop, and stats therefore track
   server-confirmed positions only; a cancelled mid-chunk PUT reports the
   last confirmed offset, where C# reported its stream position (Task 10’s
   stats/persist code is written against the server-confirmed semantics).
3. 200/201-without-`id`: one resume query and continue (no C# extra 5 s
   wait + second query).
4. A no-progress 308 counts against the retry budget instead of looping
   (C# single-PUT shape had no per-chunk equivalent); server offsets clamp
   to the file total.
5. Local file open/read failures fail fast with ERR0027 after recording
   (the engine pre-checks existence; C#’s ERR0020 for a vanished file is
   the queue’s, Task 10, not the sender’s).
6. The timeout classification (ERR0021 via reqwest `is_timeout()`) is kept
   for C# site parity but is expected to be unreachable in production
   because the upload client sets no timeout; token-fetch timeouts collapse
   to the auth path instead.
7. **Unproven against Google:** that sequential 1 MiB resumable PUTs
   (multiple-of-256 KiB except the final chunk), an explicit `Content-Range`
   on the first chunk, and a finalizing empty PUT are accepted exactly as
   our wiremock assumes. This is the single largest real-service risk in
   the chunked design and is gated by E2E step 6 below.

**Per-case correspondence for the 6 superseded
`ThrottledBufferedStreamTests` cases** (`VidUp.Test/ThrottledBufferedStreamTests.cs`;
classification above is unchanged — none of these rows counts as ported):

| C# case | Rust alternative / disposition |
|---|---|
| `ReadAllData_RoundTripsContent` (:92) | **Partial — weakened.** Sender/queue wiremock tests (`send_happy_path_three_chunks_308s_then_complete`, queue e2e) assert chunk count, ranges, and request sequence, but the uniform test payload means byte-content identity at each offset is only weakly verified (see Residuals §G). No stream round-trip exists to pin content equality |
| `Read_WithStartPosition_SkipsPrefix` (:115) | **Substantively covered at sender/queue level.** `stop_mid_send_then_resume_continues_from_server_range` (queue) stops after 1 MiB confirmed, re-runs, queries the server `Range`, and continues from that offset with no new initiation; `send_partial_chunk_resync_next_put_starts_at_range_end_plus_one` pins the same skip behaviour after a partial 308. The skip-prefix intent is covered, though not via a stream `Read` |
| `Read_WhenBaseStreamFails_ThrowsInsteadOfHanging` (:136) | **Unpinned — lost.** The design fails fast with ERR0027 on local open/read failure (deviation 5 above), but no Rust test forces a mid-read failure and pins prompt failure instead of a hang. Residual gap in §G |
| `Dispose_ReleasesFileLock` (:167) | **Obviated by design — unpinned.** There is no producer stream to dispose/replace mid-upload: the sender holds one file handle for the duration of `send_chunks` and drops it on return. No test pins lock-release timing for a replaced/finished upload, because the replaced-stream scenario itself does not exist in this design. Residual note in §G |
| `Dispose_UnblocksWaitingReader` (:190) | **Obviated by design — closest alternative exists.** No blocking reader thread exists to unblock; the nearest analogue is cancellation: `send_cancel_during_throttle_wait_stopped_no_further_requests` pins that cancelling during a throttle wait stops promptly with no further session requests. The dispose-unblocks-a-blocked-reader scenario itself has no counterpart |
| `ConcurrentReadAndSpeedPolling_DoesNotThrow` (:222) | **Obviated by design — combined scenario unpinned.** Speed is now a pure function (`speed_at`, value-tested in `throttle.rs`) polled by the queue stats task, and `concurrent_update_and_new_upload_never_deadlock` (stats) pins concurrent stats access — but there is no combined read-while-polling-the-same-stream scenario, because there is no shared stream. Residual note in §G |

The Phase 0 `upload_spike` chunked-send test was a design seed only; Task 9
deleted the spike (after the migrated `evaluate_resume` tests and the new
sender tests passed from their new homes) and its naive total-time throttle
has no counterpart beyond the ring throttle + cancel-during-throttle test.

## Owner real-E2E checklist (dedicated test account)

Run this only after Phase 4 lands the production wiring it depends on: a
platform `BrowserOpener`, Tauri commands for sign-in/sign-out and upload
start/stop, a single managed `AuthService`/`TokenService`, and the settings
screen. Until then every step below is **blocked on Phase 4 wiring**, however
green the wiremock suite is. No credential, token, or secret for any step may
ever be committed to this repository, pasted into issues, or left in logs —
client IDs/secrets live only in the build environment or the app’s settings
store, exactly as the C# README (“Signing in when building from source”)
describes for the WPF app. All testing uses a **dedicated Google account +
channel created for this purpose** (never the owner’s production channel)
and a throwaway Google Cloud project whose quota the uploads will consume.

Credentials for the two variants (never in git):

- *Build-time default variant:* set `VIDUP_YOUTUBE_CLIENT_ID` /
  `VIDUP_YOUTUBE_CLIENT_SECRET` in the build shell environment **before**
  compiling (the Rust code reads them via `option_env!` at compile time —
  changing them requires a rebuild), then build. A source build without them
  has empty default credentials and first sign-in is expected to fail with
  Google’s “Missing required parameter: client_id”, mirroring the C# README.
- *Custom-credentials variant:* in the app settings, enable **“Use custom
  YouTube API credentials”** and enter the client ID/secret there (same
  settings fields as the C# app).

Procedure — record pass/fail and evidence (date, build commit, video IDs in a
private note outside the repo) per step:

1. **Prepare the dedicated account and Cloud project (outside the repo).**
   Create/confirm the dedicated test Google account + YouTube channel and a
   Google Cloud project with YouTube Data API v3 enabled; create a
   “Desktop app” OAuth client (loopback redirect with PKCE needs no
   registered redirect URI, per the C# README); if the consent screen stays
   in “Testing” status, add the dedicated account under Test users. Prepare a
   small test video file, a thumbnail image (JPG/PNG), and a playlist on the
   test channel. *Pass:* project/client/channel exist; `git status` clean;
   no secret appears in the repo, build log, or screenshots.
2. **First sign-in (default slot, build-time credentials).** Build with the
   env-var credentials of the variant under test, launch, and sign in the
   dedicated account. *Pass:* the system browser opens the consent screen;
   after consent the loopback meta-refresh page appears; the app reports the
   account signed in; `accountlist.json` gains a refresh token in the
   **default** slot only; no token/secret in app logs. *This step is the
   `scope=""` gate:* if Google rejects the code exchange, sign-in fails here
   despite the green wiremock suite — record the exact Google error.
3. **Re-sign-in refresh retention (both slots, part 1 — default slot).**
   Sign in again with the same account and same settings. *Pass:* sign-in
   succeeds again; exactly one refresh token remains in the default slot and
   it works after an app restart (e.g. a playlist sync succeeds with no
   re-authentication); the custom slot is still empty/untouched.
4. **Custom-credentials variant.** Enable “Use custom YouTube API
   credentials”, enter a client ID/secret from a *second* throwaway Cloud
   project (or the same project’s second client), and sign in. *Pass:* the
   custom slot in `accountlist.json` gains its own refresh token; the default
   slot token from step 2 is unchanged; the browser consent shows the custom
   client; subsequent API calls use the custom project (verifiable in step 8).
5. **Re-sign-in refresh retention (both slots, part 2 — custom slot).**
   Repeat step 3 with custom credentials still enabled. *Pass:* the custom
   slot retains a working token across re-sign-in and app restart (including
   the case where Google returns no new refresh token on re-consent — the
   previously stored token must survive); the default slot remains untouched.
   Then disable custom credentials and confirm the default-slot sign-in from
   step 3 still works without re-authentication.
6. **One real upload incl. thumbnail + playlist.** Create a private (or
   unlisted) test upload from a template assigning the test playlist and a
   thumbnail file, on the dedicated channel, and run it. *Pass:* initiation
   is accepted by Google; chunk PUTs complete (this is the chunked-design
   gate from the deviation record — a 4xx on chunk shape fails here); the
   upload reaches Finished with a `videoId` persisted in `uploads.json`;
   YouTube Studio shows the expected title/description/tags/category/
   language; the assigned thumbnail is displayed; the video appears in the
   target playlist. `git status` still clean (no tokens in status records).
7. **Resume after process kill mid-upload.** Start an upload of a larger
   test file (several MiB+) and wait until at least one chunk is
   server-confirmed (progress/bytes-sent advanced). Kill the app process
   abruptly (Task Manager “End task” — no graceful stop). Relaunch and resume
   the same upload. *Pass:* no second video is created on the channel (no
   duplicate initiation); the app resumes from the server-confirmed position
   (a partial in-flight chunk may be re-sent — that is acceptable and expected);
   the upload completes as the same single video with the correct thumbnail/
   playlist state from step 6’s setup. Note the 30 s progress-persist cadence:
   judge “server-confirmed” by the resume-query position, not by a possibly
   stale `uploadprogress.json`.
8. **Quota spot-check.** In the Cloud console for *each* project used
   (build-time and custom), open YouTube Data API v3 → Quotas/Metrics and
   compare against the operations this checklist actually performed.
   *Pass:* usage is attributed to the expected project per variant (custom
   credentials → own project, per the C# README warning); usage is of the
   expected order for one sign-in flow + the uploads performed (no retry
   storm, no repeated initiations); the app surfaces a `quotaExceeded`
   response as a quota status record rather than retrying blindly (observe
   only — do **not** deliberately exhaust a quota to test this).
9. **Scheduled / private visibility sanity.** Using fresh copies of the test
   upload on the dedicated channel: (a) visibility Private; (b) visibility
   Unlisted; (c) visibility Public with `publishAt` scheduled in the future
   via a template schedule. *Pass:* Studio shows Private/Unlisted as such and
   the scheduled video as scheduled with the intended publish time (check the
   local-offset rendering of a quarter-hour time); signed-out/incognito
   viewing cannot see the private or not-yet-published scheduled video; the
   unlisted video is reachable by direct link only.
10. **Sign-out and cleanup.** Sign out under each credentials flag in turn.
    *Pass:* only the *active* slot is cleared each time (the other slot’s
    token survives, per `sign_out` semantics), the cached access token is
    dropped (next API call requires the remaining slot’s refresh token or
    fails unauthenticated), and `accountlist.json` reflects the clears.
    Delete or archive the test videos (record their IDs in the private note
    first) and confirm once more that no credential/token/secret was written
    to the repository at any point.

## Residuals rollup

Every deferred minor in the Phase 2+3 ledger is listed below, grouped by
theme with its owning later phase (or “hardening” where no phase owns it —
fix when next touched). Phase 1 residuals still open are in §J; only the
token-`Debug` item there is partially discharged by this plan (new YouTube
types redact; domain/persistence token fields still have no logging
convention before Phase 4 exposes events/logs). One ledger minor is closed
and listed as such (Task 6 `kind` privatization, done in Task 7).

### A. Typed-error classification vs C# wrapping (systematic; Tasks 2/5/6/7/8)

- Token-endpoint **Parse errors surface typed** (`YoutubeError::Parse`)
  instead of C#’s generic-catch `AuthenticationException(IsApiResponseError=
  false)` wrap. Downstream effects already observed: query services propagate
  `Err(Parse)` and lose partial results (Task 6 — wrap fetch-side Parse into
  Auth in a hardening pass); playlist/thumbnail services land those failures
  in generic upload-only records (ERR0001/ERR0009) where C# recorded an auth
  record in both places (Task 7); initiation/query classify them generic
  (ERR0032 / ERR0022 builder) (Task 8). Owner: hardening pass; must be a
  deliberate system-level decision before any strict-parity claim.
- `YoutubeError::is_quota()` is also true for `ApiResponse` bodies, while its
  status-information mapping never sets `QuotaError` — queue-stop logic must
  match the variant first / restrict to `Http` (Tasks 6/8/9 already do);
  document loudly or narrow the API. Owner: hardening.
- `Auth.inner` is a free-form pre-rendered `"{Type}: {message}"` string with
  caller-supplied type names; `Transport`/`Parse`/`Cancelled` generic
  dispatch fabricates type names (`Cancelled` would create a record C#
  never creates). Consider a structured inner + carried type names. Owner:
  hardening.
- `std::error::Error::source()` is unimplemented for both error types (inner
  `HttpStatusError` unreachable via the error chain). Owner: hardening.
- Task 2 edge branches verified by reading but not pinned by tests:
  `Some("")` source, `ApiResponse` body `None`, auth blank no-replacement,
  `IsApi=false`+HTTP-inner equivalence, `Display` body exclusion. Owner:
  hardening (pin when next touched).

### B. Auth-flow hardening (Task 4)

- Post-accept header read ignores cancellation until the deadline; the
  loopback listener is held until flow end instead of dropped once the
  redirect is accepted. Fix: `select!` on the header read; drop the listener
  after accept. Owner: hardening (before/with Phase 4 opener wiring).
- Accept-error spin loop has no backoff (deadline still bounds it);
  `pkce_challenge` hashes UTF-8 vs C# ASCII (verifiers are ASCII-only in
  practice). Owner: hardening.
- The code/state-null branch lacks a direct test (source-verified).
  Token-endpoint non-success→`ApiResponse` is now pinned on both sides:
  the refresh side (Task 5) and the code-exchange side (`auth.rs`
  sign-in branch; wiremock test `sign_in_token_endpoint_non_success_is_api_response`
  added in the final fix wave). Owner: hardening (code/state-null pin only).
- From the Task 4 report (not ledger-tagged, carried here for completeness):
  `MissingRefreshToken` is realised as `YoutubeError::Auth` with C#’s exact
  message (no dedicated variant exists); HTTP reason phrases come from
  `canonical_reason()` rather than the wire phrase (reqwest exposes none —
  status/body, the quota-relevant parts, are exact, here and in Tasks 5/6);
  cancellation is not raced during the token-response body read (100 s client
  timeout bounds it). Owner: hardening / accept-as-deviation.

### B2. Token parser (Task 3)

Ledger Task 3 deferred minors (`progress.md:49-51`; the coverage matrix row
for `TokenResponseParserTests.cs` points here instead of duplicating them):

- Token fields (`access_token`, `refresh_token`) reject non-string scalars
  where C#’s `Dictionary<string,string>` stringifies them (documented in the
  module doc; Google always sends strings). Owner: hardening.
- `expires_in` trimming uses Unicode `trim()` vs C#’s ASCII-only `TryParse`
  whitespace; an `Instant` overflow reuses the valid-`expires_in` parse
  message. Owner: hardening.
- Non-object/invalid JSON messages differ from C# exception propagation (the
  refresh-side fallback shape is brief-signature-bound); the error-message
  tests compare against same-file constants — pin the literal messages.
  Owner: hardening.

### C. Token cache & clients (Task 5)

- `build_authenticated_request` is standard-client-bound: misuse for upload
  chunks would silently inherit the 100 s timeout. Add a client-parameter
  variant or a stronger warning (Task 9 avoided the hazard by composing
  `ensure_access_token` + `bearer_header` + `upload_client()`). Owner:
  hardening before any new upload-path caller.
- `lock_cache`/`auth_with_cause` are duplicated from `auth.rs` — consolidate
  to one `pub(crate)` implementation; the concurrent-success gate dedup case
  has no test (the C# original also only covers the failure path). Owner:
  hardening.
- `TokenService`’s manual `Debug` locks the cache (no current path formats it
  under the lock); `TokenService` must be a single managed instance in
  Phase 4 wiring, or cache/gate semantics fragment. Owner: Phase 4 wiring
  (single instance), hardening (Debug).

### D. Query services (Task 6)

- Duplicate `playlist_id` inputs: last-wins semantics (incl. a later
  `already_not_found` erasing an earlier success, and the original concern
  that an id could sit in both map and `not_found`) are untested/
  undocumented — seed-time removal + pin the spec and tests. Owner: hardening.
- No cancel-path wiremock tests for the query services (`Err(Cancelled)` with
  partial results discarded is documented behaviour with no C# precedent).
  Owner: hardening.
- ~~Post DTO `kind` is `pub`~~ — **closed**: privatized in Task 7
  (`YoutubePlaylistItemPostRequestResourceId::kind` private, built via
  `new`), serialization pinned by test.

### E. Post-processing services (Task 7)

- `add_thumbnail`’s fn doc is thin on the caller’s exists→read obligation and
  read-cancellation handling (Task 10/Phase 4 callers); the `ReadFailed`
  message renders through the generic creator with the `Transport` type
  token rather than a .NET exception type name; `ThumbnailData` derives
  `Debug`, which prints all thumbnail bytes if ever formatted. Owner:
  hardening (docs/redaction) before Phase 4 logging exists.
- Precondition tables lack pins: blank-playlistId POST case and
  `ReadFailed`+blank-path short-circuit; the local-`Auth` error variant is
  untested in these two services (auth is exercised via token-endpoint 401 →
  `ApiResponse`). Owner: hardening.

### F. Upload session initiation/resume-query (Task 8)

- Token-Parse→generic classification is unpinned by wiremock tests
  (initiation ERR0032×3+ERR0029 / query builder-only) — add malformed-200
  token-response tests. Owner: hardening (same decision as §A).
- Resume query parses the session URI before fetching the token (C# order is
  the opposite; only double-failure record classification differs). Owner:
  hardening if strict parity is ever required.
- `Slug` sanitization is per-Rust-char (astral characters → one `_`) vs C#
  per-UTF-16-unit (two `_`); the file-name-absent fallback differs from
  `Path.GetFileName` — cosmetic (Studio hint only). Owner: none/hardening.
- The cancel-during-retry-wait test polls with a 2 s bound and could flake on
  slow CI — lengthen or synchronize via a seam. Owner: hardening (see §I).

### G. Chunked sender & throttle (Task 9)

- Progress callback semantics are server-confirmed offsets (not C# stream
  position); Task 10 already consumes them that way — Phase 4 consumers must
  assume the same semantics (plan-side wording to confirm). Owner: Phase 4
  (document in command/event layer).
- The no-progress-308 retry-budget path is untested and its
  regression-position accounting is asymmetric — add a mock pin and align
  counting order. Owner: hardening.
- Timeout ERR0021 classification is effectively unreachable with the
  infinite-timeout upload client (token-fetch timeouts collapse to auth);
  the rationale should live in a code comment at the classification site, not
  only in reports. Owner: hardening.
- Test-strength gaps: the uniform test payload weakens body-offset
  verification; the finalizing-PUT transition is tested only via the initial
  offset; the throttle-cancel test primes a future slot; there is no pre-open
  cancel check (cancelled + missing file yields `Failed`, not `Stopped`).
  Owner: hardening.
- Superseded-stream intent gaps (per-case table in the deviation record):
  `Read_WhenBaseStreamFails_ThrowsInsteadOfHanging` is unpinned-lost (no test
  forces a mid-read failure and pins prompt ERR0027 instead of a hang);
  `ReadAllData_RoundTripsContent` content identity is only weakly verified
  (uniform payload); `Dispose_ReleasesFileLock` and the combined
  `ConcurrentReadAndSpeedPolling_DoesNotThrow` scenario are obviated by the
  no-stream design but unpinned in combined form; `Dispose_UnblocksWaitingReader`’s
  nearest analogue is the cancel-during-throttle test. Owner: hardening
  (test pins only — no stream port is implied).

### H. Queue orchestration (Task 10)

- **ConstantsTests pin-pending (2 cases, not ported):** `BYTE_MEGA_BYTE_FACTOR`
  (`youtube/stats.rs:13`) has no equality-asserting test, and
  `current_file_mb_left` is tested only at 0 and 2 MiB → 2 — values the old
  wrong factor would also pass. Add discriminating pins: the factor equals
  1024 × 1024, and the C# edge 1,073,740,808 bytes remaining → `current_file_mb_left`
  = 1023 (`VidUp.Test/ConstantsTests.cs:24-38`). Owner: hardening.
- Completed-resume save failure and runtime `ScheduleFailed` have no
  dedicated tests (propagation is code-inspected only). Owner: hardening.
- `SessionGuard::set_stats_handle` overwriting an existing handle would
  detach it without abort (unreachable with the current single registration);
  `Drop` abort cannot await, so one in-flight stats tick event is
  theoretically possible after abort. Owner: hardening.
- The stats tick can overwrite graph `bytes_sent` with a stale context value
  at session end — add a monotonic guard. Owner: hardening.
- Per-upload account/credentials are snapshotted at upload start (C# re-read
  per request): a re-auth or credential switch mid-session applies from the
  next upload — Phase 4 must block settings edits during a session or
  document this. Owner: Phase 4.
- Test gaps: thumbnail→playlist ordering is not proven by path-filtered mocks;
  a real-schedule `update_schedules` + `templatelist.json` contents are
  unverified; `AlreadyRunning`, the ERR0020 vanished-file branch, and
  init-stop paths are untested; the runner’s `Path::exists()` is true for
  directories, unlike C# `File.Exists`. Owner: hardening (tests), Phase 4
  (file-selection surface).
- Deferred minors from the original Task 10 implementation that the fix round
  deliberately left untouched (stats monotonic guard, snapshot timing, the
  test gaps above) are the items in this section.

### I. Persistence (Task 1) + suite flakiness

- The Task 1 stress test consumes ~2 GB of temp I/O (~3 s) per run — tune
  size/iterations only if CI suffers. Owner: CI setup.
- Task 1 doc wording overstates panic semantics (a panicking winner’s own
  save is still lost on unwind) — narrow the comment later. Owner: hardening.
- First-write-backup synchronization is per-`ContentStore`-instance;
  cross-instance/process safety still relies on the marker file (same scope
  as before). Owner: none (single-store wiring), revisit if multi-instance
  ever appears.
- **Timing flake (open, evidence in “Fresh verification run”):** one
  controller run at Task 10 showed 3 lib failures (names not captured) among
  timing-sensitive tests in queue/throttle/debounce; all other runs since
  (including this report’s) are fully green. Owner: hardening — capture names
  on the next occurrence (unfiltered output / `--nocapture` rerun), then
  lengthen bounds or synchronize via seams (cf. §F cancel-wait bound).

### J. Phase 1 residuals still open (pointers; canonical text in `PHASE1_REPORT.md`)

- **Harness territory (still the largest open risk):** .NET↔Rust bidirectional
  compatibility remains implemented-but-never-executed. First CI execution
  (with .NET SDK 10.0.100+, temp copies only, canonical `dotnet run --project
  VidUp.JsonHarness/VidUp.JsonHarness.csproj --no-build` form) and the Rust
  sample generator for non-empty dict shapes (populated `weeklyDayTimes`,
  monthly-relative KV-list) are both still deferred — owner: CI gate setup /
  Phase 7β. Also still open from that theme: settings `[]` vs C# `null`
  normalization; unknown `StatusInformationType` flag bits rejected; UTF-8
  BOM rejected by `serde_json`; non-integer category drops the whole record;
  raw-GUID strictness outside the loader path; culture strings kept verbatim
  with no CultureInfo-list generation/validation; duplicate-JSON-key and
  lowercase `key`/`value` alias pinning.
- **Domain/persistence hardening (Phase 1 §B–C, unchanged except the two
  items marked closed):** ~~`ScheduleTime` pub fields constructible
  invalidly~~ — **closed**: fields are private with `hour()`/`minute()`/
  `second()` getters and all constructions go through validated
  `from_hms` (`9904bc3`); duplicated enum-member tables;
  numeric-string asymmetry; int-key parse errors; missing-key/truncate test
  pins; unchecked subtractions; frequency-0 and lifted-null coverage;
  setter-family duplication; ~~`normalize_after_load` idempotence guard~~
  — **closed**: guarded entry plus double-call test (`9904bc3`, re-verified
  in the final fix wave);
  `publish_at`/`visibility` not stamping `last_modified`; placeholder-edge
  tests; `.`/`..` path comparison; `add_files` acknowledgement semantics;
  `is_blank` triplication; `uploadprogress` `.bak` residue; `with_graph_mut`
  deadlock documentation; fixture-helper/flag-assertion polish; Task 9
  harness caveats (among them `ImageFilePathForRendering` assertions, owned
  by Phase 4). None of these were touched by Phase 2+3; owners remain as
  recorded in `PHASE1_REPORT.md` §§B–C (mostly unassigned/hardening, Phase 4
  where stated there).
- **Token `Debug` redaction — partially discharged:** the new YouTube types
  (`AccessToken`, `HttpStatusError`, `TokenService`, `CredentialSnapshot`,
  bearer headers) redact per Task 2–5 conventions. Domain/persistence types
  carrying tokens still derive `Debug` with no settled logging convention —
  must be settled before Phase 4 adds logging/Tauri events. Owner: Phase 4.

### K. Environment & verification residuals (Phase 0 inheritance, still open)

- **MSVC re-verify:** all Rust verification (Phases 0–3) used the
  GNU+MinGW procedure (`TOOLCHAIN.md`); the default MSVC toolchain cannot
  link on this machine. MSVC build + size/memory re-measurement remain
  outstanding before any productization decision. Owner: pre-distribution gate.
- **powercfg admin check:** `powercfg /requests` needs elevation, so
  `ExecutionStateGuard` sleep inhibition is code-evidenced but not
  OS-verified. Owner: Phase 6 exit condition.
- **Harness first CI execution incl. sample generation:** see §J. Owner: CI
  gate setup / Phase 7β.
- GNU linker `.rsrc merge failure` warning recurs on every build; tests pass
  regardless. Owner: none while GNU remains verification-only.
- Effective memory footprint with WebView2 sharing: still unmeasured beyond
  the Phase 0 spike’s qualified numbers. Owner: unassigned.

### L. Carried to Phase 4+ by design (not hardening)

- **Tauri command wiring for sign-in and the production browser opener**
  (`BrowserOpener` impl, `AuthService` construction, single managed
  `TokenService`), plus blocking/documenting settings edits during a session
  (§H) — the gate for the entire E2E checklist above.
- **Playlist auto-add timer orchestration:** the queue’s same-session
  thumbnail→playlist post-processing exists (Task 10), but the periodic
  timer that (re)attaches finished videos to playlists outside an upload
  session (C# app-level timer behaviour) is Phase 4 work.
- The 38 Phase 4 C# cases (EventAggregator, template-image/thumbnail file
  handling incl. rendering fallback, Tracer, BasicTests pair) and the
  main-screen/shell work that owns them.
- Phase 5 schedule editor (consumes Task 3/4 pure functions; no C# test file
  of its own), Phase 6 OS integration (watcher/hooks/powercfg exit
  condition), Phase 7β/8 distribution gates (incl. the harness’s first
  real-data execution).

## Conclusion

Phase 2+3 delivers the full YouTube service layer in Rust — OAuth sign-in
with loopback redirect and PKCE, token cache with refresh, playlist/video
queries, playlist/thumbnail post-processing, resumable-session
initiation/query, a chunked 1 MiB sender with a pre-send throttle, and queue
orchestration with stats/events — with every behaviour pinned against local
mocks and no credential or network required. Of 130 recounted C# cases, 84
are now ported, 6 retired by the chunked-sender design, 38 await Phase 4, and
2 (`ConstantsTests`) are pin-pending/hardening — implementation landed, no
discriminating test yet.
The two largest open risks are unchanged in kind and stated plainly: **no
byte of this layer has yet been accepted by real Google** (the E2E checklist
— gated on Phase 4 wiring — is the proof, starting with `scope=""` and the
1 MiB chunk shape), and **no .NET process has yet read a Rust-written file**
(the Phase 1 harness still awaits its first CI execution).
