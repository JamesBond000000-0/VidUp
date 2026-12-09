# VidUp Tauri Phase 0 Spike & Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tauri（Rust+React/TS）の最小アプリを土台に、既存JSON互換読み込み・15分丸め・速度制限付きresumable送信（モック）・Windowsスリープ抑止・初回バックアップを検証し、メモリ/サイズを現行版と実測比較して設計ドキュメント§8 Phase 0ゲートの継続可否を判断する。

**Architecture:** 既存.NETツリーは変更せず、ルート直下 `tauri-app/` に新規Tauri v2アプリを作る。Rust側は `src-tauri/src/` にモジュール単位でコードを置き、検証済みコードは後続フェーズへ昇格させる。本計画は設計§8のPhase 0とPhase 1の基盤のみを対象とし、Phase 2以降は§「後続プラン」としてゲート後に別計画を書く。

**Tech Stack:** Tauri v2、Rust（cargo）、React+TypeScript（create-tauri-appテンプレート）、chrono、serde/serde_json、reqwest（rustls）、tokio（テスト）、windowsクレート、wiremock/tempfile（dev-dependenciesのみ）

**Spec:** `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md`

## Global Constraints

- 既存.NETコード（VidUp.*）は本計画では変更しない。フィクスチャは読み取り専用で参照する。
- 新規コードは `tauri-app/` 配下のみに置く。
- 保存先・ファイル名は現行互換を維持する: `ドキュメント\VidUp` 配下の `settings.json` / `accountlist.json` / `playlistlist.json` / `templatelist.json` / `uploads.json` / `uploadlist.json` / `uploadprogress.json`。
- Rust中核はセーフコードを原則とし、unsafeは `os_windows` モジュールのWin32境界のみ（設計§6.6）。
- トークン類（refreshToken等）をフロントエンド・ログ・イベントペイロードに置かない。
- OAuthは公式版と同一クライアントをCI secret経由で埋め込む方針（設計§1.3）。本計画のスパイクでは実OAuthを行わず、モックHTTPとフィクスチャのみを使う。実アカウントE2Eは後続プランで専用テスト環境により実施し、リリース条件とする（設計§7）。
- インストーラ識別子は暫定 `info.vidup.tauri` とし、最終値は設計§11でオーナー決定する。
- AGPL-3.0-or-laterを維持する。新規依存は `cargo add` / `npm install` で追加し、版はロックファイルに記録する。

## Review Focus

仕様が示唆するが通常のハッピーパス・テストに載りにくい入力・故障モードと、その担保タスク。

1. **壊れたJSON（途中切断されたuploads.json）**: パニックせずエラーとして検出できること。担保はTask 3のテスト `truncated_uploads_fixture_is_error_not_panic`（`.bak`復旧は後続プラン）。
2. **DateTimeのオフセット保持**: フィクスチャの `+02:00` 付き日時と、15分丸め時のタイムゾーン（C#のKind相当）が保たれること。担保はTask 2 / Task 3。
3. **308応答でRangeヘッダなし/不正な場合**: 失敗ではなく先頭から再開すること。担保はTask 5の `evaluate_resume` テスト群。
4. **200/201応答だが動画IDがない場合**: 完了と誤認せずFailedにすること（二重アップロード防止）。担保はTask 5。
5. **初回バックアップの二重実行と、バックアップ対象ファイルが存在しないフォルダ**: バックアップを二度作らず、対象が無ければフォルダも作らないこと。担保はTask 4。

## File Structure

本計画で作成するファイルと責務。

- `tauri-app/` — create-tauri-app生成のTauri v2アプリ一式（scaffold、ビルド設定）。Task 1。
- `tauri-app/src-tauri/tauri.conf.json` — アプリ識別子・製品名・ウィンドウ設定。Task 1で暫定値を設定。
- `tauri-app/src-tauri/src/domain/mod.rs` — ドメインモジュールの公開面。Task 2で作成。
- `tauri-app/src-tauri/src/domain/quarter_hour.rs` — 15分丸め純粋関数（C# `QuarterHourCalculator` の移植）。Task 2。
- `tauri-app/src-tauri/src/json_compat.rs` — フィクスチャ互換読み込み用の最小serdeモデルと、初回書き戻し前バックアップ。Task 3（読み込み）、Task 4（バックアップ）。
- `tauri-app/src-tauri/src/upload_spike.rs` — resumable再開判定（`ResumePositionEvaluator`移植）と速度制限付きチャンク送信（スパイク）。Task 5。ゲート判定後に昇格/破棄を決める（Task 8）。
- `tauri-app/src-tauri/src/os_windows.rs` — スリープ抑止ガード（唯一のunsafe境界）。Task 6。
- `tauri-app/src-tauri/src/lib.rs` / `main.rs` — モジュール登録。Task 1で生成、以降のタスクでモジュール行を追加。
- `tauri-app/SPIKE_REPORT.md` — 実測値とゲート判定。Task 7で作成、Task 8で判定を記入。

既存コードの参照先（移植元、読み取り専用）。

- `VidUp.Utils/QuarterHourCalculator.cs`（`GetRoundedToNextQuarterHour`、`TruncateToMinute`）
- `VidUp.Test/QuarterHourCalculatorTests.cs`、`VidUp.Test/ResumePositionEvaluatorTests.cs`（ゴールデン期待値）
- `VidUp.Youtube/VideoUploadService/ResumePositionEvaluator.cs`（`Evaluate(HttpStatusCode, string rangeHeader, string content, long fileLength, out long bytesSent, out string videoId)`）
- `VidUp.Test/TestConfigs/BasicTests_AddUploadWithoutTemplateMatch/`（accountlist/templatelistフィクスチャ）
- `VidUp.Test/TestConfigs/BrokenJson_TruncatedUploads/uploads.json`（切断フィクスチャ）

---

### Task 1: Tauriアプリのscaffoldとビルド確認

**Files:**
- Create: `tauri-app/` 一式（create-tauri-app生成物）
- Modify: `tauri-app/src-tauri/tauri.conf.json`（identifierとproductName）

**Interfaces:**
- Produces: ビルド可能なTauri v2アプリ。後続タスクは `tauri-app/src-tauri/src/lib.rs` にモジュールを追加する。

- [ ] **Step 1: 前提ツールを記録する**

```bash
rustc --version
cargo --version
node --version
npm --version
```

Expected: 各バージョンが出力される。記録をTask 7のレポートに転記する。

- [ ] **Step 2: テンプレートからアプリを生成する**

```bash
npm create tauri-app@latest tauri-app -- --template react-ts --manager npm -y
```

生成後に `tauri-app/package.json`、`tauri-app/src-tauri/Cargo.toml`、`tauri-app/src-tauri/tauri.conf.json` が存在することを確認する。対話形式で生成できない環境では、同一テンプレート（react-ts / npm）を選んで生成する。

- [ ] **Step 3: identiferと製品名の暫定値を設定する**

`tauri-app/src-tauri/tauri.conf.json` の `identifier` を `info.vidup.tauri`、`productName` を `VidUp Tauri Spike` に設定する（設計§11により最終値は後続プランで決定）。

- [ ] **Step 4: ビルドが通ることを確認する**

```bash
cd tauri-app
npm install
npm run build
cd src-tauri
cargo test
```

Expected: フロントの型検査・ビルドが成功し、`cargo test` が「0 tests」で成功する。

- [ ] **Step 5: Commit**

```bash
git add tauri-app
git commit -m "feat(tauri): scaffold Tauri spike app"
```

### Task 2: 15分丸めドメインモジュール

**Files:**
- Create: `tauri-app/src-tauri/src/domain/mod.rs`
- Create: `tauri-app/src-tauri/src/domain/quarter_hour.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`（`pub mod domain;` を追加）

**Interfaces:**
- Consumes: `chrono`（`cargo add chrono` で追加）
- Produces:
  - `pub fn rounded_to_next_quarter_hour<Tz: chrono::TimeZone>(dt: chrono::DateTime<Tz>) -> chrono::DateTime<Tz> where Tz::Offset: std::fmt::Display`
  - `pub fn truncate_to_minute<Tz: chrono::TimeZone>(dt: chrono::DateTime<Tz>) -> chrono::DateTime<Tz> where Tz::Offset: std::fmt::Display`
  - 移植元: C# `QuarterHourCalculator.GetRoundedToNextQuarterHour` / `TruncateToMinute`（秒を落として15分境界へ切り上げ、二重処理時はそのまま。正確な意味は既存テストで固定する）

- [ ] **Step 1: 失敗するテストを書く**

`quarter_hour.rs` の `#[cfg(test)]` に、既存 `QuarterHourCalculatorTests` の期待値をそのまま書く。

```rust
#[test]
fn on_quarter_hour_with_seconds_rounds_up_to_next_quarter_hour() {
    use chrono::TimeZone;
    let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 37).unwrap();
    assert_eq!(rounded_to_next_quarter_hour(input), chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 30, 0).unwrap());
}

#[test]
fn exactly_on_quarter_hour_stays() {
    use chrono::TimeZone;
    let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 0).unwrap();
    assert_eq!(rounded_to_next_quarter_hour(input), input);
}

#[test]
fn off_quarter_hour_rounds_up_with_zeroed_seconds() {
    use chrono::TimeZone;
    let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 16, 37).unwrap();
    assert_eq!(rounded_to_next_quarter_hour(input), chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 30, 0).unwrap());
}

#[test]
fn last_quarter_of_day_rolls_to_next_day() {
    use chrono::TimeZone;
    let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 23, 46, 0).unwrap();
    assert_eq!(rounded_to_next_quarter_hour(input), chrono::Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap());
}

#[test]
fn timezone_offset_is_preserved() {
    use chrono::TimeZone;
    let tokyo = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
    let input = tokyo.with_ymd_and_hms(2026, 1, 1, 10, 15, 37).unwrap();
    let result = rounded_to_next_quarter_hour(input);
    assert_eq!(result.offset().local_minus_utc(), 9 * 3600);
    assert_eq!(result, tokyo.with_ymd_and_hms(2026, 1, 1, 10, 30, 0).unwrap());
}

#[test]
fn truncate_to_minute_drops_seconds_and_preserves_offset() {
    use chrono::TimeZone;
    let input = chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 59).unwrap();
    assert_eq!(truncate_to_minute(input), chrono::Utc.with_ymd_and_hms(2026, 1, 1, 10, 15, 0).unwrap());
}
```

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cd tauri-app/src-tauri && cargo test quarter_hour`
Expected: FAIL（関数未定義）

- [ ] **Step 3: 関数を実装する**

`VidUp.Utils/QuarterHourCalculator.cs` の `GetRoundedToNextQuarterHour` と `TruncateToMinute` をchronoで再現する。秒・ナノ秒を落とし、15分未満を切り上げ対象として判定する。戻り値は入力と同一タイムゾーンの `DateTime<Tz>` とする。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cd tauri-app/src-tauri && cargo test quarter_hour`
Expected: PASS（6 tests）

- [ ] **Step 5: Commit**

```bash
git add tauri-app/src-tauri
git commit -m "feat(tauri): port quarter-hour rounding with golden tests"
```

### Task 3: 既存JSONフィクスチャの互換読み込み（スパイク）

**Files:**
- Create: `tauri-app/src-tauri/src/json_compat.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`（`pub mod json_compat;` を追加）
- Modify: `tauri-app/src-tauri/Cargo.toml`（`serde` / `serde_json` を追加）

**Interfaces:**
- Consumes: `../../VidUp.Test/TestConfigs/BasicTests_AddUploadWithoutTemplateMatch/accountlist.json` と `templatelist.json`、`../../VidUp.Test/TestConfigs/BrokenJson_TruncatedUploads/uploads.json`（すべて読み取り専用）
- Produces:

```rust
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountListFile {
    pub youtube_accounts: Vec<YoutubeAccountEntry>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeAccountEntry {
    pub guid: String,
    pub name: String,
    pub refresh_token: Option<String>,
    pub refresh_token_custom_api_credentials: Option<String>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateListFile {
    pub templates: Vec<TemplateEntry>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateEntry {
    pub guid: String,
    pub created: chrono::DateTime<chrono::FixedOffset>,
    pub name: String,
    pub visibility: String,
    pub playlist: Option<String>,
    pub youtube_account: Option<String>,
}

pub fn load_account_list(path: &std::path::Path) -> Result<AccountListFile, Box<dyn std::error::Error>>;
pub fn load_template_list(path: &std::path::Path) -> Result<TemplateListFile, Box<dyn std::error::Error>>;
```

フィクスチャパスは `concat!(env!("CARGO_MANIFEST_DIR"), "/../../VidUp.Test/TestConfigs")` を基点に組み立てるヘルパーをテスト内に用意する。

- [ ] **Step 1: 失敗するテストを書く**

```rust
#[test]
fn loads_account_fixture_with_exact_guid() {
    let path = fixture_dir("BasicTests_AddUploadWithoutTemplateMatch").join("accountlist.json");
    let file = load_account_list(&path).unwrap();
    assert_eq!(file.youtube_accounts.len(), 1);
    assert_eq!(file.youtube_accounts[0].guid, "8aa4ba25-5c5e-4206-86f1-9de211b34bd0");
    assert_eq!(file.youtube_accounts[0].name, "DefaultAccount");
    assert_eq!(file.youtube_accounts[0].refresh_token, None);
}

#[test]
fn loads_template_fixture_refs_and_offset() {
    let path = fixture_dir("BasicTests_AddUploadWithoutTemplateMatch").join("templatelist.json");
    let file = load_template_list(&path).unwrap();
    assert_eq!(file.templates.len(), 1);
    let template = &file.templates[0];
    assert_eq!(template.guid, "61ed37cf-2e7c-4f98-8348-9b469a76fc66");
    assert_eq!(template.name, "First Template");
    assert_eq!(template.visibility, "Private");
    assert_eq!(template.playlist.as_deref(), Some("FirstPlaylistId"));
    assert_eq!(template.youtube_account.as_deref(), Some("8aa4ba25-5c5e-4206-86f1-9de211b34bd0"));
    assert_eq!(template.created.offset().local_minus_utc(), 2 * 3600);
}

#[test]
fn template_roundtrip_keeps_id_string_refs() {
    let path = fixture_dir("BasicTests_AddUploadWithoutTemplateMatch").join("templatelist.json");
    let original: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let file = load_template_list(&path).unwrap();
    let written: serde_json::Value = serde_json::to_value(&file).unwrap();
    // フィクスチャの必須キー（guid/playlists参照）が欠落していないこと
    assert_eq!(written["templates"][0]["playlist"], original["templates"][0]["playlist"]);
    assert_eq!(written["templates"][0]["youtubeAccount"], original["templates"][0]["youtubeAccount"]);
}

#[test]
fn truncated_uploads_fixture_is_error_not_panic() {
    let path = fixture_dir("BrokenJson_TruncatedUploads").join("uploads.json");
    let result: Result<serde_json::Value, _> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap());
    assert!(result.is_err());
}
```

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cd tauri-app/src-tauri && cargo test json_compat`
Expected: FAIL（型・関数未定義）

- [ ] **Step 3: 最小モデルとローダを実装する**

上記Interfacesの型と関数を実装する。未知フィールドはserde既定（無視）でよい。ここでは全フィールドの網羅は目的ではなく、ID文字列参照・列挙文字列・オフセット付き日時が壊れないことの確認を目的とする。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cd tauri-app/src-tauri && cargo test json_compat`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add tauri-app/src-tauri
git commit -m "feat(tauri): verify existing JSON fixtures load in Rust"
```

### Task 4: 初回書き戻し前バックアップ

**Files:**
- Modify: `tauri-app/src-tauri/src/json_compat.rs`（バックアップ関数を追加）
- Modify: `tauri-app/src-tauri/Cargo.toml`（dev-dependenciesに `tempfile` を追加）

**Interfaces:**
- Produces:

```rust
pub const KNOWN_DATA_FILES: [&str; 7] = [
    "settings.json",
    "accountlist.json",
    "playlistlist.json",
    "templatelist.json",
    "uploads.json",
    "uploadlist.json",
    "uploadprogress.json",
];

pub fn ensure_first_write_backup(dir: &std::path::Path, stamp: &str) -> std::io::Result<Option<std::path::PathBuf>>;
```

仕様: `dir/.vidup-tauri-backup-done` が存在すれば `Ok(None)`。存在しなければ、`dir` に実在する既知ファイルのみを同階層の `<dirname>.backup-<stamp>` フォルダへコピーし（対象が1つも無い場合はフォルダを作らない）、成功後にマーカーを作成してバックアップ先を返す。対象が無い場合は `Ok(None)` とマーカー作成のみを行う。

- [ ] **Step 1: 失敗するテストを書く**

```rust
#[test]
fn first_call_copies_existing_known_files_and_marks_done() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("VidUp");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(data.join("accountlist.json"), "{}").unwrap();
    std::fs::write(data.join("unknown.txt"), "keep-out").unwrap();

    let backup = ensure_first_write_backup(&data, "20261210-120000").unwrap().unwrap();
    assert!(backup.ends_with("VidUp.backup-20261210-120000"));
    assert_eq!(std::fs::read_to_string(backup.join("accountlist.json")).unwrap(), "{}");
    assert!(!backup.join("unknown.txt").exists());

    assert!(ensure_first_write_backup(&data, "20261210-120001").unwrap().is_none());
}

#[test]
fn no_known_files_creates_no_backup_dir_but_marks_done() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("VidUp");
    std::fs::create_dir(&data).unwrap();

    assert!(ensure_first_write_backup(&data, "20261210-120000").unwrap().is_none());
    assert!(!dir.path().join("VidUp.backup-20261210-120000").exists());
    assert!(data.join(".vidup-tauri-backup-done").exists());
}
```

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cd tauri-app/src-tauri && cargo test ensure_first_write_backup`
Expected: FAIL（関数未定義）

- [ ] **Step 3: 関数を実装する**

Interfacesの仕様どおりに実装する。コピーは `std::fs::copy`、マーカーは空ファイルの作成。親フォルダの取得に失敗するパス（ルート等）はエラーとして返す。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cd tauri-app/src-tauri && cargo test ensure_first_write_backup`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add tauri-app/src-tauri
git commit -m "feat(tauri): add first-write backup of existing data folder"
```

### Task 5: resumable再開判定と速度制限付き送信（モック検証）

**Files:**
- Create: `tauri-app/src-tauri/src/upload_spike.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`（`pub mod upload_spike;` を追加）
- Modify: `tauri-app/src-tauri/Cargo.toml`（`reqwest` を追加、dev-dependenciesに `wiremock` と `tokio` の `macros`/`rt` を追加）

**Interfaces:**
- Consumes: 移植元 `VidUp.Youtube/VideoUploadService/ResumePositionEvaluator.cs` の `Evaluate` と既存テスト `ResumePositionEvaluatorTests`
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeCheckResult {
    Failed,
    Resume,
    Completed,
    Stopped, // 呼び出し側キャンセル専用。evaluate_resume は返さない
}

pub fn evaluate_resume(
    status: u16,
    range_header: Option<&str>,
    content: Option<&str>,
    file_length: u64,
) -> (ResumeCheckResult, u64, Option<String>);

pub struct SpikeUploadOutcome {
    pub video_id: String,
    pub bytes_sent: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum SpikeUploadError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unexpected status: {0}")]
    FailedStatus(u16),
    #[error("upload incomplete at end of file")]
    Incomplete,
}

pub async fn send_file_chunked(
    client: &reqwest::Client,
    session_uri: &str,
    path: &std::path::Path,
    bytes_per_sec: u64,
    chunk_size: usize,
) -> Result<SpikeUploadOutcome, SpikeUploadError>;
```

`send_file_chunked` の仕様（スパイク範囲）: セッション開始（POST）は含めない。ファイルを `chunk_size` で読み、`Content-Range: bytes <start>-<end>/<total>` 付きで順にPUTする。応答308は継続、200/201は `{"id": ...}` を解析して完了、それ以外は `FailedStatus`。最終チャンクでも308なら `Incomplete`。スロットルは累計送信バイト÷`bytes_per_sec` が経過時間に追いつくようチャンク間に `tokio::time::sleep` を入れる（`bytes_per_sec == 0` は無制限として扱う）。

- [ ] **Step 1: 再開判定のゴールデンテストを書く**

既存 `ResumePositionEvaluatorTests` の期待値をそのまま転記する。

```rust
#[test]
fn redirect308_with_range_resumes_after_last_received_byte() {
    let (result, bytes_sent, video_id) = evaluate_resume(308, Some("bytes=0-999"), None, 5000);
    assert_eq!(result, ResumeCheckResult::Resume);
    assert_eq!(bytes_sent, 1000);
    assert_eq!(video_id, None);
}

#[test]
fn redirect308_without_range_resumes_from_beginning() {
    let (result, bytes_sent, _) = evaluate_resume(308, None, None, 5000);
    assert_eq!(result, ResumeCheckResult::Resume);
    assert_eq!(bytes_sent, 0);
}

#[test]
fn redirect308_with_malformed_range_resumes_from_beginning() {
    let (result, bytes_sent, _) = evaluate_resume(308, Some("garbage"), None, 5000);
    assert_eq!(result, ResumeCheckResult::Resume);
    assert_eq!(bytes_sent, 0);
}

#[test]
fn ok200_with_video_resource_is_completed() {
    let (result, bytes_sent, video_id) = evaluate_resume(200, None, Some("{\"id\": \"abc123\"}"), 5000);
    assert_eq!(result, ResumeCheckResult::Completed);
    assert_eq!(bytes_sent, 5000);
    assert_eq!(video_id.as_deref(), Some("abc123"));
}

#[test]
fn created201_with_video_resource_is_completed() {
    let (result, _, video_id) = evaluate_resume(201, None, Some("{\"id\": \"xyz789\"}"), 5000);
    assert_eq!(result, ResumeCheckResult::Completed);
    assert_eq!(video_id.as_deref(), Some("xyz789"));
}

#[test]
fn ok200_without_video_id_is_failed() {
    let (result, _, video_id) = evaluate_resume(200, None, Some("{}"), 5000);
    assert_eq!(result, ResumeCheckResult::Failed);
    assert_eq!(video_id, None);
}

#[test]
fn ok200_with_malformed_content_is_failed() {
    let (result, _, _) = evaluate_resume(200, None, Some("not json"), 5000);
    assert_eq!(result, ResumeCheckResult::Failed);
}

#[test]
fn error_status_is_failed() {
    let (result, _, _) = evaluate_resume(404, None, Some("session gone"), 5000);
    assert_eq!(result, ResumeCheckResult::Failed);
}
```

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cd tauri-app/src-tauri && cargo test evaluate_resume`
Expected: FAIL（関数未定義）

- [ ] **Step 3: `evaluate_resume` を実装する**

`ResumePositionEvaluator.Evaluate` の分岐を忠実に再現する（200/201はJSONの `id` が非空ならCompleted、308は `Range` の末尾バイト+1をbytesSentとし不正時は0、他はFailed）。

- [ ] **Step 4: モックサーバでの送信テストを書く**

```rust
#[tokio::test]
async fn chunked_send_throttles_and_completes() {
    use wiremock::matchers::{header, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let server = MockServer::start().await;
    let total: usize = 3 * 1024 * 1024;
    Mock::given(method("PUT"))
        .and(header("Content-Range", "bytes 0-1048575/3145728"))
        .respond_with(ResponseTemplate::new(308))
        .mount(&server).await;
    Mock::given(method("PUT"))
        .and(header("Content-Range", "bytes 1048576-2097151/3145728"))
        .respond_with(ResponseTemplate::new(308))
        .mount(&server).await;
    Mock::given(method("PUT"))
        .and(header("Content-Range", "bytes 2097152-3145727/3145728"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": "abc123"})))
        .mount(&server).await;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dummy.bin");
    std::fs::write(&path, vec![7u8; total]).unwrap();

    let start = std::time::Instant::now();
    let outcome = send_file_chunked(&reqwest::Client::new(), &server.uri(), &path, 1024 * 1024, 1024 * 1024).await.unwrap();
    let elapsed = start.elapsed();

    assert_eq!(outcome.video_id, "abc123");
    assert_eq!(outcome.bytes_sent, total as u64);
    // 1MiB/s × 3MiBでは2秒以上のスロットルが効く（下限のみを検証しフレークを避ける）
    assert!(elapsed >= std::time::Duration::from_millis(1800), "elapsed: {:?}", elapsed);
}
```

- [ ] **Step 5: テストが失敗することを確認する**

Run: `cd tauri-app/src-tauri && cargo test chunked_send_throttles_and_completes`
Expected: FAIL（`send_file_chunked` 未定義）

- [ ] **Step 6: `send_file_chunked` を実装する**

Interfacesの仕様どおりに実装する。PUTの本文はチャンクのバイト列、ヘッダに `Content-Range` を付ける。スロットルは送信開始時刻を起点に累計バイトから目標経過時間を計算し、不足分を `sleep` する。

- [ ] **Step 7: 全テストが通ることを確認する**

Run: `cd tauri-app/src-tauri && cargo test`
Expected: PASS（Task 2〜5の全テスト）

- [ ] **Step 8: Commit**

```bash
git add tauri-app/src-tauri
git commit -m "feat(tauri): spike resumable upload against mock server"
```

### Task 6: Windowsスリープ抑止ガード

**Files:**
- Create: `tauri-app/src-tauri/src/os_windows.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`（`pub mod os_windows;` を追加）
- Modify: `tauri-app/src-tauri/Cargo.toml`（`windows` クレートをWindowsターゲット向け機能付きで追加）

**Interfaces:**
- Produces:

```rust
pub struct ExecutionStateGuard {
    held: bool,
}

impl ExecutionStateGuard {
    pub fn acquire() -> Self;
    pub fn release(&mut self);
}
impl Drop for ExecutionStateGuard { /* releaseする */ }
```

仕様: `acquire` は `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAY_MODE_REQUIRED)` を呼ぶ（移植元 `VidUp.UI/DllImport/PowerSavingHelper.cs` のフラグと同一）。`release` は `ES_CONTINUOUS` のみで呼び、複数回呼んでも2回目は無効。unsafe はこのファイル内だけに閉じ、非Windowsでは同一APIの no-op スタブにする。

- [ ] **Step 1: テストを書く**

```rust
#[test]
fn acquire_and_drop_do_not_panic_and_release_is_idempotent() {
    let mut guard = ExecutionStateGuard::acquire();
    guard.release();
    guard.release();
    drop(guard);
}
```

- [ ] **Step 2: テストが失敗することを確認する**

Run: `cd tauri-app/src-tauri && cargo test os_windows`
Expected: FAIL（型未定義）

- [ ] **Step 3: ガードを実装する**

`windows` クレートの `Win32::System::Power::SetThreadExecutionState` を使用する。追加したクレート版の正確なパスは `cargo add windows` 後のドキュメントで確認し、`Cargo.lock` に記録する。`#[cfg(windows)]` の実実装と `#[cfg(not(windows))]` のスタブを同一APIで用意する。

- [ ] **Step 4: テストが通ることを確認する**

Run: `cd tauri-app/src-tauri && cargo test os_windows`
Expected: PASS（Windows）。スリープ抑止の OS への効果自体は自動テストでは主張せず、Task 7の手動確認項目とする。

- [ ] **Step 5: Commit**

```bash
git add tauri-app/src-tauri
git commit -m "feat(tauri): add isolated Windows execution-state guard"
```

### Task 7: 実測と比較、SPIKE_REPORT作成

**Files:**
- Create: `tauri-app/SPIKE_REPORT.md`

**Interfaces:**
- Produces: `SPIKE_REPORT.md` に「ツール版数」「Tauri側の数値」「現行版の数値」「所見」を記録する。数値は同一マシン・同一条件で測る。

- [ ] **Step 1: Tauri側のサイズを実測する**

```bash
cd tauri-app
npm run tauri build
Get-ChildItem -Recurse src-tauri/target/release/bundle -File | Select-Object FullName, Length
```

インストーラ（NSIS）とexeのサイズを記録する。

- [ ] **Step 2: Tauri側のメモリと起動時間を実測する**

アプリを起動し、10秒待ってから取得する（製品名を `VidUp Tauri Spike` としているためプロセス名は生成物で確認する）。

```powershell
Get-Process | Where-Object { $_.ProcessName -like "*vidup*" } | Select-Object ProcessName, Id, @{Name="WorkingSetMB";Expression={[math]::Round($_.WorkingSet64/1MB,1)}}, @{Name="PrivateMB";Expression={[math]::Round($_.PrivateMemorySize64/1MB,1)}}
```

起動時間は `Measure-Command { Start-Process ... }` ではなく、起動からウィンドウ表示までの目安として手動で3回計測し中央値を記録する。

- [ ] **Step 3: 現行版の同条件数値を測る**

既存の配布手順でビルドした現行VidUp（self-contained、win-x64）を同一マシンで起動し、同じ手順でメモリを記録する。インストーラサイズは `.github/workflows/release-installer.yml` の手順で生成した現行インストーラのファイルサイズを使う。

- [ ] **Step 4: スリープ抑止の手動確認を行う**

Tauri側のガードを有効化した状態で、`powercfg /requests`（管理者PowerShell）に出力に当該プロセスが現れることを確認し、結果をレポートに記録する。

- [ ] **Step 5: SPIKE_REPORT.md を作成してCommitする**

```bash
git add tauri-app/SPIKE_REPORT.md
git commit -m "docs(tauri): record spike measurements"
```

レポートの必須項目: ツール版数、インストーラ/exeサイズ（Tauri版と現行版）、アイドル時メモリ（WorkingSet/Private、Tauri版と現行版）、起動時間の中央値、`powercfg /requests` の確認結果、Task 2〜6 のテスト結果一覧。

### Task 8: ゲート判定とコードの処遇決定

**Files:**
- Modify: `tauri-app/SPIKE_REPORT.md`（判定セクションを追記）

**Interfaces:**
- Produces: 継続可否の判定と、各スパイクモジュールの処遇（昇格／破棄／再設計）。

- [ ] **Step 1: ゲート判定を記入する**

設計§8 Phase 0の合格条件で判定し、レポート末尾に記入する。

- JSONフィクスチャがRustで読み込めたか（Task 3）
- モックでの速度制限付きresumable送信とスロットル実効性が成立したか（Task 5）
- スリープ抑止が成立したか（Task 6/7）
- 軽さ: インストーラとメモリで現行版を下回る見込みがあるか（Task 7の数値）
- 判定: **続行**（後続プラン作成へ）／**差し戻し**（設計§4.2方式Bまたは§4.3方式Cを再検討）のいずれかと理由

- [ ] **Step 2: モジュールの処遇を記入する**

- `domain/quarter_hour.rs`: 昇格（ゴールデンテスト付きのためPhase 1の基盤として残す）
- `json_compat.rs` の最小モデル: Phase 1プランで完全モデルへ拡張する種として残す
- `ensure_first_write_backup`: 昇格
- `upload_spike.rs`: 送信ループの形状がPhase 3の設計に使える場合は再設計の素地として残す。使えない場合は破棄と明記する
- `os_windows::ExecutionStateGuard`: 昇格

- [ ] **Step 3: Commit**

```bash
git add tauri-app/SPIKE_REPORT.md
git commit -m "docs(tauri): record phase 0 gate decision"
```

---

## 後続プラン（本計画の範囲外、ゲート後に個別に作成する）

設計§8のフェーズに沿い、各プランは単独でテスト可能な成果を出す。

1. **Phase 1 フルドメイン＋永続化プラン**: Schedule一式（`Schedule.cs` と `PublishAtScheduleViewModel` の変換ロジック）の移植、完全JSONモデル、`.bak`復旧とデバウンス保存、126テストのゴールデン移植、.NET相互互換ハーネス。
2. **Phase 2 YouTube基盤プラン**: OAuth（PKCE+loopback）、トークンキャッシュ、照会系、サムネイル、プレイリスト追加。専用テスト環境での実E2Eを出口条件に含む。
3. **Phase 3 アップロードエンジンプラン**: キュー統括、本格送信、進捗イベント、統計と永続化、クォータ停止。実E2Eを出口条件に含む。
4. **Phase 4 フロント主要画面プラン**: シェル、アップロード一覧/カード、テンプレート編集、プレイリスト、設定。ファイル選択・D&D・画像表示。
5. **Phase 5 スケジュールエディタ＋ダイアログプラン**: 最難関UIと残ダイアログ群。
6. **Phase 6 OS連携プラン**: フォルダ監視、外部実行フック、アップロード後アクション一式。
7. **Phase 7/8 β・配布プラン**: 実データコピーβ、ロールバック訓練、NSIS配布、NOTICE、パリティ監査。
