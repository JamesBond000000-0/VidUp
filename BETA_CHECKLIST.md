# VidUp (Tauri) Beta Checklist — Owner Procedure

This checklist is for the owner-run beta of the Tauri build of VidUp.
It covers: preparing GitHub Secrets, building the beta installer with
GitHub Actions, installing it side-by-side with the current WPF
build, testing it against a **copy** of your real data, proving that
rolling back to the WPF build works, and the elevated
`powercfg /requests` check left over from Phase 6a.

Tick each box as you go and fill in the record table in step 9 at the
end. **Never write down, paste, or commit any secret value, password,
token, or OAuth client secret** — not in this file, not in a ticket,
not in a chat. Where a step asks which case happened, record only
the case letter (A or B in §4.3), never the values.

Safety rules for the whole beta:

- **Never run the WPF build and the Tauri beta at the same time
  against the same data folder.** Close one fully before launching
  the other.
- **Never let the beta write to your only copy of the data.** The
  beta's first test run (steps 4–6) uses a copy folder
  (`Documents\VidUp-beta`). Your original `Documents\VidUp` stays
  untouched until the folder-name swap in the rollback proof
  (step 7), and even then the original contents are only renamed,
  never deleted.
- **Never run two VidUp processes at once.** There is no process
  single-instance guard, so a second instance — including a second
  beta instance launched from the elevated shell in step 5, where
  the Step 4 `VIDUP_FOLDER_SUFFIX` variable does not carry over —
  could open the wrong data folder or race whole-file saves with
  the first. Close VidUp fully before launching another instance,
  and never launch a second copy while one is already running.

The installer is unsigned (same as the current .NET installer), so
Windows SmartScreen will warn. That warning is expected; step 3
covers it.

## 1. Preconditions

### 1.1 Push the branch

- [ ] Close both VidUp builds if either is open.
- [ ] Push the current branch so CI can build exactly what you
      tested. From the repo root in PowerShell:

  ```powershell
  git push origin feat/tauri-phase0-spike
  ```

  (Replace the branch name if you are on a different branch.)
  Do not tag yet — the tag comes in step 2.

### 1.2 Register the GitHub Secrets (owner only)

The CI build embeds the YouTube OAuth client ID/secret at build
time, read from two GitHub Actions secrets:

- `VIDUP_YOUTUBE_CLIENT_ID`
- `VIDUP_YOUTUBE_CLIENT_SECRET`

- [ ] On GitHub, open the repo: **Settings → Secrets and variables →
      Actions → New repository secret**, and create both secrets —
      or deliberately skip creating them for a case B run (see the
      "If you deliberately leave them empty/unset" bullet below);
      tick whichever path you took.
- [ ] **Which values?** If you want to prove that existing users stay
      signed in (§4.3, case A), use the **same OAuth client as
      the production WPF build**. Take the values from wherever you
      privately keep that client's credentials (your password
      manager / secure note). They must never be typed into this
      file, the repo, a commit message, an issue, or a chat.
- [ ] If you deliberately leave them empty/unset, the build still
      succeeds but is built without embedded OAuth credentials
      (custom-credentials-only behaviour) and the workflow prints a
      warning saying so. That is §4.3 case B.
- [ ] Record which case you chose — **A** (same client as the WPF
      production build) or **B** (empty/different) — in the record
      table (step 9). Record the letter only, never the values.
- [ ] Confirm the secret names are spelled exactly as above
      (all caps, underscores). A typo counts as "unset".

### 1.3 Make a copy of your data — do this before any beta launch

- [ ] With both builds closed, open Explorer and go to your
      Documents folder.
- [ ] Copy the whole folder `Documents\VidUp` to a new folder
      `Documents\VidUp-beta` (right-click → Copy, then Paste, then
      rename the pasted copy to `VidUp-beta`).
- [ ] You now have two folders:
  - `Documents\VidUp` — your original data. The beta must not write
    to it during steps 4–6.
  - `Documents\VidUp-beta` — the test copy. This is the only folder
    the beta will use in this checklist (until the rename swap in
    step 7).
- [ ] Do not delete or rename the original during the beta. Keep
      both folders until you sign off in step 8.

## 2. Build the beta installer (GitHub Actions)

- [ ] Create a beta tag following the `tauri-v*` pattern. Suggested
      tag: **`tauri-v1.17.1-beta.1`** (or another beta name you
      choose in the same pattern). The `-beta.1` part matters: any
      tag containing a `-` is published as a GitHub **prerelease**.
      A tag without `-` would publish as a full release — do not do
      that for a beta.
- [ ] Push the tag. From the repo root in PowerShell:

  ```powershell
  git tag tauri-v1.17.1-beta.1
  git push origin tauri-v1.17.1-beta.1
  ```

  (Use your chosen tag name in both lines. The version number
  inside the app/installer stays `1.17.1`; the tag suffix only
  marks the release channel.)
- [ ] On GitHub, open the **Actions** tab and open the
      **Tauri Release** workflow run for your tag. Wait for it to
      finish. It must be **green**, with every step passing, in
      this order:
  - [ ] Rust tests pass (`cargo test`, MSVC, on the CI runner)
  - [ ] .NET JSON harness step passes (every fixture folder is
        loaded by the current .NET code, rewritten, and reloaded)
  - [ ] Frontend build passes (part of the Tauri build step)
  - [ ] Tauri installer build passes (NSIS installer produced)
  - [ ] Installer uploaded as a workflow artifact
  - [ ] GitHub Release created for the tag (marked prerelease)
- [ ] If any step is red, stop here. Record the failing step name
      in the record table and do not install anything from that run.
- [ ] Download the installer: from the **Release** page for the
      tag (prerelease asset), or from the workflow run's artifacts
      (`VidUp-Tauri-1.17.1`). Record the exact installer filename
      and download date in the record table.

  Optional smoke test before tagging: the same workflow can be run
  manually (**Actions → Tauri Release → Run workflow**). A manual
  run produces only a downloadable artifact and never creates a
  release. Use that first if you want to see a green MSVC build
  before spending a tag.

## 3. Install side-by-side

- [ ] Run the downloaded installer. Windows SmartScreen will
      probably warn that the app is unsigned ("Windows protected
      your PC"). This is expected for this beta. Click
      **More info → Run anyway** and continue. Record whether the
      warning appeared.
- [ ] Install with the defaults. The Tauri build installs
      **per-user** (current user only), in a different folder from
      the WPF build. The WPF build in `C:\Program Files\VidUp` is
      not touched, removed, or upgraded. (Both programs are called
      `VidUp.exe`; they live in different folders. Remember which
      folder holds the Tauri one — right-click the Tauri Start-menu
      shortcut → **Open file location** shows it.)
- [ ] Confirm a `VidUp` entry appears in the Start menu for the
      Tauri build, and that the existing WPF entry is still there.
- [ ] Do not launch the WPF build during steps 4–6.

## 4. First launch — against the copy only

- [ ] Make sure the WPF build is closed.
- [ ] Launch the Tauri beta so it uses the **copy**. The app picks
      its data folder as `Documents\VidUp<suffix>`, where the
      suffix comes from the `VIDUP_FOLDER_SUFFIX` environment
      variable. In PowerShell:

  ```powershell
  $env:VIDUP_FOLDER_SUFFIX = "-beta"
  & "<path to the installed Tauri VidUp.exe>"
  ```

  Replace `<path to the installed Tauri VidUp.exe>` with the Tauri
  exe location from step 3. (The per-user install folder is
  normally under `%LOCALAPPDATA%\VidUp\`; confirm the real path
  from the shortcut target if that folder is not there.) This
  makes the beta use `Documents\VidUp-beta` — your copy — and
  leaves `Documents\VidUp` untouched. You must use this
  `-beta` launch every time in steps 4–6; launching from the Start
  menu without the suffix would point the beta at your original
  folder.
- [ ] The window title should read **VidUp 1.17.1**.
- [ ] The upload list loads, and the accounts/templates/uploads
      shown match your original data (same counts you see in the
      WPF build). Record the counts you saw.

### 4.1 Basic flows

- [ ] **Template opens:** open a template from the list; its
      details/settings screen loads without error. Close it without
      saving changes you don't want.
- [ ] **Monthly schedule spot-check (carried gap):** in a
      template's publish-schedule editor, switch monthly to
      date-based mode, change one day's time slot, save, reopen the
      editor, and confirm the slot you set is still there. (This
      path was covered by automated assertions but never driven
      live in Phase 5b; note here whether it worked for you.)
- [ ] **Settings persist:** change one harmless setting, wait a few
      seconds (saves are debounced, so give it ~5 seconds), then
      close the beta completely. Relaunch it with the same
      `$env:VIDUP_FOLDER_SUFFIX = "-beta"` command from the same
      PowerShell session (or a fresh one with the variable set
      again) and confirm the setting is still as you left it.
      Revert the harmless change afterwards if you don't want to
      keep it.

### 4.2 First-write backup of the copy (verify before trusting writes)

The app is designed to back up an existing data folder the first
time it writes to it: before the first write, it copies the known
data files (`settings.json`, `accountlist.json`,
`playlistlist.json`, `templatelist.json`, `uploads.json`,
`uploadlist.json`, `uploadprogress.json` — whichever are present)
to a timestamped sibling folder `<folder>.backup-<stamp>`, and
leaves a `.vidup-tauri-backup-done` marker inside the data folder
so it only does this once.

The harmless setting change in step 4.1 already triggered a first
write. Now verify, in Explorer under Documents:

- [ ] A folder like `VidUp-beta.backup-20261212-143000` (your
      date/time will differ) appeared **next to** `VidUp-beta`.
- [ ] Inside `VidUp-beta` there is a marker file named
      `.vidup-tauri-backup-done`.
- [ ] The backup folder contains copies of the data files, and at
      least one spot-checked file's contents match the test copy
      as it was before you changed the setting (i.e. the backup
      holds pre-write content, not post-change content).
- [ ] Record the backup folder's exact name in the record table.

If no backup folder appeared, make one more harmless settings
change, wait a few seconds, and check again before doing anything
else. Do not proceed on trust — this backup is half of the safety
story (your manual copy in step 1.3 is the other half).

### 4.3 Token continuity (which case happened?)

Look at the existing account you brought over in the copy:

- **Case A — same OAuth client registered in step 1.2:** the
  existing account should show as authenticated **without signing
  in again**, and its playlist list should load. That proves the
  existing refresh token still works with the beta build.
  - [ ] Case A result recorded (pass / fail + what you saw).
- **Case B — secrets empty or a different client:** being asked to
  sign in again (or to enter custom credentials) is the expected
  behaviour, not an app failure. But continuity is then **unproven**
  — record case B clearly, because the formal release decision
  (step 8) needs a case A run before anyone claims existing users
  stay signed in.
  - [ ] Case B result recorded (pass / fail + what you saw).

Either way: never paste tokens, passwords, or client secrets into
the record table or anywhere else.

### 4.4 Real-Google create-playlist smoke (carried limitation — try it here)

Playlist creation on YouTube is new in the Tauri build and has so
far only been tested against fake servers, never a real Google
account.

- [ ] With a **test** Google account signed in (in the beta copy),
      create a new playlist from the playlist screen's create
      dialog. Leave the visibility at the default (private) and
      give it an obvious test name, e.g. `VidUp beta test`.
- [ ] Confirm the success path: no error shown, the dialog closes,
      and the new playlist appears in the app's playlist list.
- [ ] (Optional cleanup) Delete that test playlist later from
      youtube.com — deleting it is done on YouTube, not in VidUp.
- [ ] Record the outcome. If you cannot or do not run this smoke
      test, record that — it stays a known limitation (step 8),
      it does not silently count as passed.

## 5. Elevated `powercfg /requests` check (Phase 6a residual gate)

Sleep inhibition during uploads has only been proven at the code
level so far. The exact procedure below is the one written in
`tauri-app/PHASE6A_REPORT.md` §Residuals D; run it with the beta
installed. You need an **elevated** (Administrator) PowerShell.

- [ ] Open **PowerShell as Administrator** (Start → right-click
      Windows PowerShell → Run as administrator; confirm the window
      title says "Administrator"). Leave the beta running in its
      own window.
- [ ] Baseline — in the elevated shell:

  ```powershell
  powercfg /requests
  ```

  Note the `SYSTEM:` section (often `[PROCESS] …` lines or "None").
- [ ] Hold sleep inhibition via the product path (preferred):
      **Use the already-running beta instance — do not launch
      another copy.** If you closed it, launch exactly one instance
      with `$env:VIDUP_FOLDER_SUFFIX = "-beta"` set in the elevated
      shell first, by exe path, never from the Start menu. (The
      Step 4 variable was set in a different, non-elevated shell
      and is not present here; without re-setting it in this
      elevated shell a fresh launch would open your original
      `Documents\VidUp` instead of the copy, and with the beta
      already running a second process would race it — there is no
      single-instance guard; see the safety rules at the top.)
      Then start an upload session that stays running — a
      real signed-in account with a file actually uploading (the
      guard lives for the whole session). Use a test file you
      don't mind uploading, on a test account, with visibility
      **private** — do not publish a real file publicly just to
      hold the guard. (Alternative spike path, from
      `tauri-app/src-tauri/` with the TOOLCHAIN.md GNU environment:
      `rustup run stable-x86_64-pc-windows-gnu cargo run --example power_check`
      — holds the guard on its main thread for 120 s; stdout prints
      "guard acquired, holding…".)
- [ ] While holding, in the elevated shell:

  ```powershell
  powercfg /requests
  ```

  **Pass criterion:** the holding process appears under `SYSTEM:`
  (or `AWAYMODE:` where shown) as a `SetThreadExecutionState`
  requirement — i.e. the OS itself lists the inhibition, not just
  our own bookkeeping. On some Windows versions the away-mode
  requirement lists under `SYSTEM:` as well; capture the full
  output either way.
- [ ] Stop the session (or let the example's 120 s expire / kill
      it), then:

  ```powershell
  powercfg /requests
  ```

  **Pass criterion:** the entry is gone (inhibition released).
- [ ] Paste all three outputs (baseline / holding / after) into
      your beta record. They contain no secrets. Until this is
      done, sleep inhibition stays "code-evidenced, not
      OS-verified".

## 6. Carried-limitation spot checks (record what you saw)

These are known-unverified areas carried from earlier phases.
Attempt what you reasonably can, record the outcome honestly, and
do not upgrade a "looked fine" into a proof. None of these is
expected to be silently closed by this beta alone (see step 8).

- [ ] **Flash / taskbar behaviour:** if you run a session whose
      post-upload action is the taskbar flash action, watch the
      taskbar button at the end of the session and record what you
      saw. In earlier phases the flash dispatch and any non-zero
      taskbar progress were never visually observed live; note
      whether you observed them now.
- [ ] **Watched-folder delete/recreate recovery:** do this only
      with a **newly created disposable test folder** — never with
      a folder from your copied real templates, whose watched
      paths point at your real intake folders. **Never delete a
      folder that holds real videos**: deleting your real watched
      folder would destroy queued source videos.
  - [ ] Create a new **empty** folder just for this check (e.g.
        `Documents\VidUp-beta-watch-test`), created now and holding
        nothing.
  - [ ] In the beta copy only (the `-beta` data), make a test
        template (duplicate an existing one if convenient) and set
        its watched/intake folder to that new empty test folder,
        with automatic intake enabled; save. Your original folder
        and original data are untouched.
  - [ ] While the beta is running, delete that disposable test
        folder (it is empty), recreate it empty at the same path,
        copy (don't move) a small matching test video file into
        it, and record whether the file is picked up without
        restarting the beta. (Phase 6d proved intake and
        template-edit resync live, but not this delete/recreate
        recovery.)
- [ ] **Screen-reader walk:** no phase has done a screen-reader
      pass yet (only structural checks). If you use a screen
      reader, a short walk of the main screens (upload list,
      template editor, settings) is welcome — record the screen
      reader used and anything unclear. If you don't use one, tick
      "not attempted" — it remains carried.

## 7. Rollback proof — uninstall Tauri, WPF reads the beta-written data

This proves the way back: if the beta misbehaves, removing it must
leave the WPF build working, including on data the beta has
written.

- [ ] Close the Tauri beta completely (and make sure no VidUp
      process is running).
- [ ] Uninstall **only the Tauri build** installed in step 3.
      Windows Settings → Apps may list two "VidUp" entries (WPF and
      Tauri). Uninstall only the per-user Tauri one from step 3 —
      check the install date/details, and if you are unsure which
      is which, instead run `uninstall.exe` from inside the Tauri
      install folder (the folder you found in step 3, next to the
      Tauri `VidUp.exe`). Do **not** uninstall the WPF entry in
      `C:\Program Files\VidUp`.
- [ ] Confirm the WPF build is still installed (its Start-menu
      entry / `C:\Program Files\VidUp\VidUp.exe` still exists).
- [ ] Precondition check before swapping: open
      `C:\Program Files\VidUp\appsettings.json` in a text editor
      and confirm `"FolderSuffix"` is `""` (empty), as in the
      production install. The WPF build reads its data folder as
      `Documents\VidUp<suffix>` using that value, so the swap
      below only points it at the beta-written data when the
      suffix is empty. If it is not empty (a customized install),
      stop — do not swap; record the value's presence (not any
      secret — this file has none) and seek advice before
      proceeding, or the WPF build will silently open a different
      folder than intended.
- [ ] Now point the WPF build at the **same data the beta wrote**,
      by swapping folder names in Explorer (both apps closed):
  - [ ] Rename `Documents\VidUp` → `Documents\VidUp-before-beta`
  - [ ] Rename `Documents\VidUp-beta` → `Documents\VidUp`
  - [ ] Launch the **WPF** build from its normal shortcut. It
        should load the beta-written data (same accounts,
        templates, uploads as in step 4) with no data reset or
        crash. Record what you saw.
  - [ ] Close the WPF build completely.
  - [ ] **Restore the folder names** (do not skip this):
        rename `Documents\VidUp` → `Documents\VidUp-beta`, then
        rename `Documents\VidUp-before-beta` → `Documents\VidUp`.
  - [ ] Confirm both folders are back to their step-1.3 names.
        If anything above failed, restore the names first and
        record the failure — the original folder contents were
        never modified by the beta, only renamed.
- [ ] Rollback outcome recorded (pass / fail + what you saw).

## 8. Sign-off criteria

**To proceed to the formal-release decision**, every item below
must be ticked in the record (step 9), or explicitly accepted by
the owner as a carried limitation for that decision:

- [ ] CI run for the beta tag is green, including the Rust test
      step and the .NET JSON harness step (step 2).
- [ ] Installer installed side-by-side without touching the WPF
      build; SmartScreen behaviour observed and recorded (step 3).
- [ ] Beta launched against the **copy** only; upload list loads,
      a template opens, settings persist across a relaunch
      (steps 4–4.1).
- [ ] First-write backup verified: timestamped backup folder with
      pre-write contents plus the `.vidup-tauri-backup-done`
      marker in the test copy (step 4.2).
- [ ] Token continuity recorded as **case A pass** (existing
      account authenticated without re-sign-in). A case B run
      proves the fallback behaviour but does **not** prove
      continuity — the continuity claim stays blocked until a
      case A run passes (step 4.3).
- [ ] Real-Google create-playlist smoke recorded (step 4.4), or
      explicitly carried as a known limitation.
- [ ] Elevated `powercfg /requests`: all three outputs recorded,
      holding process listed under `SYSTEM:`/`AWAYMODE:` while an
      upload session runs, and gone after it stops (step 5).
- [ ] Rollback proof passed: Tauri uninstalled, WPF still present,
      WPF loads the beta-written data, folder names restored
      (step 7).
- [ ] Safety rules kept throughout: the two builds were never run
      simultaneously against the same data folder, and the
      original `Documents\VidUp` contents are intact (steps 1, 4,
      7).

**Known limitations carried into the formal decision** (recorded
in `tauri-app/PHASE7_8_REPORT.md`; this beta may improve some of
them, but ticking a box above does not silently close them):

- Screen-reader walk not done in any phase (step 6).
- Real-Google create-playlist E2E (step 4.4) — fake-server tests
  only until the smoke test above is run.
- Taskbar flash live observation (step 6) — dispatch is
  unit-evidenced with fakes only.
- Watched-folder delete/recreate recovery check (step 6, from the
  Phase 6d residuals).
- Lightness re-measurement (size/memory vs the current .NET
  installer under MSVC) — still outstanding.
- 22 pin-pending image/`FirstStart` command-level test gaps and
  other earlier-phase residuals — see the report's residuals
  consolidation; implementations exist, some discriminating tests
  are still owed.

The formal (Phase 8) release decision also remains blocked until
the report's cross-cutting gates — MSVC-linked release build and
.NET harness first execution (closed by a green step-2 run),
real-Google E2E and token continuity (steps 4.3–4.4), screen-reader
walk, lightness re-measurement, elevated `powercfg` (step 5) —
are either evidenced by this beta or explicitly accepted.

## 9. Record table (fill in during/after the beta)

| Field | Record |
|---|---|
| Date(s) of beta run | |
| Tester | |
| Beta tag used | |
| Installer filename downloaded | |
| CI workflow run (link or run number) | |
| CI result (green/red, failing step if any) | |
| GitHub Secrets case (A = same OAuth client as WPF production, B = empty/different) — letter only, **never values** | |
| SmartScreen warning seen on install? (Y/N) | |
| Data counts seen in beta (accounts/templates/uploads) | |
| First-write backup folder name (e.g. `VidUp-beta.backup-…`) | |
| Backup marker present? Contents spot-checked? (Y/N) | |
| Token continuity result (case + pass/fail) | |
| Create-playlist smoke result (passed / not run) | |
| `powercfg /requests` result (3 outputs recorded? pass/fail) | |
| Monthly date-based slot spot-check result | |
| Flash/taskbar observation result | |
| Watched-folder delete/recreate result | |
| Screen-reader walk (attempted? reader used?) | |
| Rollback proof result + folder names restored? (Y/N) | |
| Original `Documents\VidUp` intact? (Y/N) | |
| Issues found (plain description, no secrets/tokens) | |
| Sign-off (all step-8 criteria met or accepted?) | |
