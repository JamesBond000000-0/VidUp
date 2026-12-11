# Handoff — VidUp Tauri port (next session start here)

Date: 2026-12-11. Previous session is near its token limit; this file + the SDD
ledger are the recovery map. Read this first, then the ledger, then resume.

## Where things are

- Worktree: `C:\Users\match\.local\share\opencode\worktree\f17c7b\tauri-phase0`
  on branch `feat/tauri-phase0-spike` (PR #4 open against
  `feat/self-contained-installer`). Main checkout (do not confuse):
  `C:\Users\match\Downloads\VidUP`.
- Phase 0 (spike), Phase 1 (domain+persistence), Phase 2+3 (YouTube+upload
  engine) are COMPLETE, reviewed, and pushed to PR #4 (head was `652a0ae`
  before Phase 4 plan commits `b2a874d`, `f7a5316`).
- Phase 4 (frontend & command layer) is IN PROGRESS: plan approved.
  **Task 1 is COMPLETE and review-clean** (commits `1461aa4` +
  fix `7a8d03e`; opener capability scoped to http/https only).
  Tests at handoff: 444 lib + 18 integration green (GNU procedure).
  Runtime launch is still unverified (no MSVC linker on this machine).
  **First action next session:** read the Phase 4 ledger
  (`.superpowers/sdd/2026-12-10-vidup-tauri-phase4-frontend/progress.md`),
  confirm `git status` clean, then dispatch Task 2 from its brief
  (generate with the SDD `task-brief` script, N=2).

## Plans and ledgers

- Design (binding): `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md`
- Phase 4 plan (current): `docs/superpowers/plans/2026-12-10-vidup-tauri-phase4-frontend.md` (10 tasks)
- Phase 2+3 plan: `docs/superpowers/plans/2026-12-10-vidup-tauri-phase2-3-youtube-upload.md`
- Phase 1 plan: `docs/superpowers/plans/2026-12-10-vidup-tauri-phase1-domain-persistence.md`
- Phase 0 plan: `docs/superpowers/plans/2026-12-10-vidup-tauri-phase0-spike-foundation.md`
- SDD ledgers (git-ignored, on-disk in this worktree):
  `.superpowers/sdd/<plan-stem>/progress.md` — Phase 4 one is current.
  All rulings and deferred minors live there; final-review triage must read them.
- Reports: `tauri-app/SPIKE_REPORT.md`, `tauri-app/PHASE1_REPORT.md`,
  `tauri-app/PHASE23_REPORT.md` (coverage/residuals are canonical there).

## How execution works (do not reinvent)

- Superpowers SDD: fresh implementer subagent per task + task review after
  each + whole-branch final review + finishing skill at the end.
- Subagent model (user-specified): `opencode/muse-ember-1.1-free#max` for
  implementers AND reviewers. Always specify it explicitly.
- Additional MAX-variant candidates (user-added 2026-12-11, all free;
  alpha/beta status — trial on implementation tasks first, keep Ember
  for reviews/final review unless the user directs otherwise):
  `opencode/seaglass-alpha-free#max`, `opencode/tidepool-alpha-free#max`,
  `opencode/subq-savant-1.4-free#max`. Previously listed free options
  `opencode/deepseek-v4.1-flash-free#max` and
  `opencode/mimo-v2.6-flash-free` (no variants) remain available too.
- SDD helper scripts (Git Bash, not WSL bash):
  `C:\Program Files\Git\bin\bash.exe` with script paths under
  `C:\Users\match\.cache\opencode\npm\git-superpowers-0958a5557860\1796843637553\node_modules\superpowers\skills\subagent-driven-development\scripts\`
  (`sdd-workspace`, `task-brief`, `review-package`).
- Briefs/reports/review packages go in the plan workspace dir above.
  Never dispatch implementers in parallel; never let implementers spawn
  subagents; ledger every ruling as `Ruling: ... — cost if wrong: ...`.

## Environment quirks (hard-won)

- No MSVC linker, no .NET SDK on this machine. Rust verification ONLY via
  `tauri-app/TOOLCHAIN.md` (GNU+MinGW: PATH prepend
  `C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin`,
  `RUSTFLAGS="-C link-args=-Wl,--exclude-all-symbols"` shell-only,
  `rustup run stable-x86_64-pc-windows-gnu cargo test`). If MinGW dir is
  missing, re-expand `winlibs.zip` sitting next to it.
- `gh` is NOT installed. GitHub API works with env var `GITHUB_TOKEN`
  (present; never print it). Push = plain `git push`.
- UI polish skills from jakubkrehel/skills are installed globally at
  `~/.agents/skills/` (better-* series). Load them in frontend tasks per
  the Phase 4 plan. Do NOT use `upskill`/`viewport-audit` (high-risk audit).
- Last verified state: 457 Rust tests green (439 lib + 18 integration)
  at `652a0ae`; Phase 4 Task 1 may have added more — trust the ledger.

## Decisions you must not silently reverse

All recorded in the plans' Global Constraints; headlines:
- Window state hand-saved to `settings.json` (NOT window-state plugin).
- Chunked 1MiB PUT (not C# single PUT); typed errors (no C# wrap quirk);
  loopback accepts until query-bearing request; session URI persisted immediately.
- Timestamps are `NaiveDateTime` wall-clock; cultures preserved verbatim;
  enums dual-read (name or numeric), written as names.
- Secrets never cross to frontend/logs/events; client_secret is write-only in DTOs.
- Phase 6 owns: PostUploadAction execution, automation hooks, file watcher,
  taskbar progress. Phase 5 owns: schedule editor + remaining dialogs.

## Immediate resume checklist

1. `git status` + `git log --oneline -8` in the worktree (expect clean,
   HEAD at the Task 1 fix commit or later).
2. Read the Phase 4 ledger `progress.md` fully (rulings + deferred minors).
3. Dispatch Task 2 (dto.rs + initial-state/settings commands) per plan;
   carry the ledger's Task 1 deferreds into its dispatch context
   (tracer re-init on settings change, greet removal is Task 6,
   wire-naming unification for LoadOutcomeSummary).
4. Keep the user updated per task; push to PR #4 only at phase completion
   (or when the user asks). Do not push to the base branch.
