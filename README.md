# VidUp
A template based Youtube uploader

VidUp eases the process of uploading an publishing videos on YouTube, 
especially if you upload videos belonging to a series on a regular basis.
It helps you with adding standard texts, tags and thumbnails to your 
videos, with scheduling videos for publication automatically, with adding
videos to playlists after publication etc. by the use of project templates.
During uploads it prevents standby etc. and shuts down the system after
all uploads finished e.g.

You can find more information here:
https://www.vidup.info/
https://twitter.com/DrexelsVidUp
https://letsplayforum.de/thread/178125-drexel-s-vidup-ein-templatebasierter-youtube-uploader/ (German language sorry!)

## Tauri port (current development)

The Windows/WPF application is being ported to **Tauri v2** (Rust backend +
React/TypeScript frontend). The port is feature-complete through
Phase 7 (domain & persistence, YouTube/upload engine, frontend screens,
schedule editor, OS integration: folder watching, post-upload actions,
automation hooks, taskbar progress, sleep inhibition, auto-playlist timer,
and the distribution CI). Highlights:

- Same data directory (`Documents\VidUp`) and JSON file formats as the
  WPF version — existing data can be opened directly, and the JSON
  interchange with the .NET implementation is verified by an automated
  compatibility harness in CI.
- Template-based uploads (chunked resumable uploads with per-template
  titles, descriptions, tags, thumbnails, categories, languages,
  publish scheduling and playlists), bulk operations from the drawer,
  and the full schedule editor.
- Folder watching with automatic intake, per-template execute-after
  automation hooks, post-upload actions (sleep / hibernate / shutdown /
  close / taskbar notification) with optional postponement until a
  configured process exits, standby prevention during uploads, and a
  12-hour auto-playlist timer.
- Distribution builds run on GitHub Actions (Windows/MSVC): `tauri-v*`
  tags produce NSIS installers as GitHub Release assets (prereleases for
  beta tags). See `BETA_CHECKLIST.md` for the beta verification procedure.
  Per-phase coverage records live in `tauri-app/PHASE*_REPORT.md`.

### Building from source (Tauri)

Prerequisites: Rust (stable, MSVC toolchain on Windows), Node.js LTS.

```powershell
cd tauri-app
npm ci
npm run tauri dev     # development launch
npm run tauri build   # release installer (NSIS)
```

Rust tests:

```powershell
cd tauri-app/src-tauri
cargo test
```

> Note: on machines without the MSVC toolchain, `tauri-app/TOOLCHAIN.md`
> documents the GNU/MinGW verification-only procedure used during
> development; release builds are produced by CI.

## Fork, build, and sign in with your own credentials

If you want to build the Tauri app yourself (for example on a fork),
you have two ways to provide YouTube API credentials:

- **Embedded at build time (recommended for your own builds):** set the
  `VIDUP_YOUTUBE_CLIENT_ID` and `VIDUP_YOUTUBE_CLIENT_SECRET` environment
  variables before building. The values are compiled into the binary
  (the same mechanism CI uses, fed from GitHub Secrets). Never commit
  these values to a repository.
- **At runtime:** build without them and enter your client ID/secret in
  the app's Settings ("Use custom YouTube API credentials"), as described
  in the next section. No rebuild is needed to change credentials this way.

Local build with embedded credentials (PowerShell):

```powershell
$env:VIDUP_YOUTUBE_CLIENT_ID = "<your client id>"
$env:VIDUP_YOUTUBE_CLIENT_SECRET = "<your client secret>"
cd tauri-app
npm ci
npm run tauri build   # produces the NSIS installer under src-tauri/target/release/bundle/nsis/
```

Building from a fork with GitHub Actions instead:

1. In your fork, go to **Settings → Secrets and variables → Actions →
   Repository secrets** and create `VIDUP_YOUTUBE_CLIENT_ID` and
   `VIDUP_YOUTUBE_CLIENT_SECRET` with your values from the next section.
2. Go to the **Actions** tab → **Tauri Release** workflow → **Run workflow**
   (artifact only), or push a `tauri-v*` tag to also publish a Release.
   The workflow warns (but does not fail) when the secrets are unset, in
   which case the build falls back to custom-credentials-only.

In both cases the embedded secret ends up inside the built executable —
that is inherent to desktop OAuth clients (the current WPF build does the
same), so only build for yourself and keep the secret private.

## Signing in when building from source

The source code ships with an empty YouTube API client ID and client secret
(`VidUp.Youtube/Credentials.cs` for the WPF build; the Tauri build reads
the `VIDUP_YOUTUBE_CLIENT_ID` / `VIDUP_YOUTUBE_CLIENT_SECRET` build-time
environment variables, which CI injects from GitHub Secrets). Only the
official release binaries contain the author's credentials, so a build from
source cannot sign in with the default credentials: Google rejects the
sign-in with the error **"Missing required parameter: client_id"**.

To sign in with a source build, use your own Google API credentials:

1. Go to the [Google Cloud Console](https://console.cloud.google.com/) and
   create a project (or select an existing one).
2. Enable the **YouTube Data API v3** for the project
   ("APIs & Services" → "Library").
3. Configure the **OAuth consent screen** ("APIs & Services" → "OAuth consent
   screen"). If the app stays in "Testing" publishing status, add your own
   Google account under "Test users".
4. Go to "APIs & Services" → "Credentials" → "Create credentials" →
   **"OAuth client ID"**, choose **"Desktop app"** as the application type
   and create the client. Note the **client ID** and **client secret**.
5. In VidUp, open the settings and enable
   **"Use custom YouTube API credentials"**, then enter the client ID and
   client secret from step 4.
6. Sign in again. The browser-based sign-in should now work.

Notes:

- VidUp signs in via a loopback redirect (localhost) with PKCE, which the
  "Desktop app" client type allows by default; no redirect URI needs to be
  registered.
- Keep your client secret private, and keep in mind that uploads count
  against the quota of your own Google Cloud project.
