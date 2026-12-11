# Tauri build toolchain (this machine)

## Why

This machine has **no Visual Studio Build Tools / Windows SDK**, so the
default MSVC toolchain cannot link: plain `cargo test` fails with
`error: linker 'link.exe' not found`.

Controller ruling for the Tauri Phase 0 spike: use the **GNU toolchain +
portable MinGW** procedure below (verification-only). Do **not** install
Visual Studio Build Tools for this spike. The default toolchain stays
`stable-x86_64-pc-windows-msvc`; nothing here changes it.

## One-time setup (already done on this machine; redo only if missing)

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
```

Portable MinGW-W64 (WinLibs gcc 16.2.0, UCRT) lives at:

```
C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin
```

If that folder is gone, re-download and re-expand it there:

```
https://github.com/brechtsanders/winlibs_mingw/releases/download/16.2.0posix-23.1.3-14.0.0-ucrt-r3/winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64ucrt-14.0.0-r3.zip
```

## Per-session commands (PowerShell, copy-paste)

Run from `tauri-app/`:

```powershell
$env:PATH = "C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin;" + $env:PATH

# verification-only linker flag (see "Why the flag" below); never commit it to config files
$env:RUSTFLAGS = "-C link-args=-Wl,--exclude-all-symbols"

npm install        # first time only
npm run build      # frontend type-check + build
```

Run Rust tests from `tauri-app/src-tauri/` (same session):

```powershell
rustup run stable-x86_64-pc-windows-gnu cargo test
```

Expected: `running 0 tests` / `test result: ok. 0 passed` (until later
tasks add real tests).

## Why the flag

The scaffold's `crate-type` includes `cdylib`. Under GNU `ld`, Rust's
auto-export generates >65,535 exports for the large Tauri dependency
graph and linking fails with `export ordinal too large: 90951`.
`--exclude-all-symbols` disables that auto-export for verification
builds. It is **verification-only**: it must stay in the shell
environment (`$env:RUSTFLAGS`) and must never be written into
`Cargo.toml`, `.cargo/config.toml`, or any other committed config.

## Known limitations

- Plain `cargo test` (default MSVC toolchain) still fails on this
  machine with `link.exe not found`. Use the procedure above.
- Task 7's release build (`npm run tauri build`) may need a separate
  ruling: the GNU path above is verified for `cargo test` (debug),
  not for the release bundle.
- Do not change the rustup default toolchain, and do not add the
  RUSTFLAGS flag (or any toolchain override) to committed files.
