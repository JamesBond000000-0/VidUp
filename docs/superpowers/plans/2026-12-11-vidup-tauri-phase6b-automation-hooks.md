# VidUp Tauri Phase 6b Automation Hooks Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** テンプレート自動化フック（each/template/all）を C# parity で実装する: ペイロード JSON 書き出しと外部プロセス起動（フェイク seam 背後）、単一飛行＋間隔制御、セッション終了済み追跡、起動時クリーンアップ。

**Architecture:** 実行基盤は新規 `automation.rs`（スポーン seam trait＋本番 `Command` 実装＋`AutomationExecutor`）。発火はコマンド層の装飾 sink が傍受し、最終フックは `run_upload_session_with` 内のセッション終了コールバックから claim 保持中に発火する。ランナーエンジン（`youtube/queue.rs`）は変更しない。

**Tech Stack:** Rust (Tauri v2 / std) / 既存 `ContentStore::write_upload_result` / C# 原典（`UploadRibbonViewModel.cs` フック群）

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase6b-automation-hooks-design.md`（binding）

## Global Constraints

- プロセス起動は `ProcessSpawner` seam の背後に隔離する。自動テストでは必ずフェイクスポーナーを使い、実プロセスを起動しない。実プロセス確認は手動チェックで一時ディレクトリの無害なマーカーに限る。
- フックの失敗（空白パス・書き込み失敗・スポーン失敗）は tracer 記録のみで、セッションやアップロードに決して伝播させない。スポーンは fire-and-forget（wait しない）。
- 新規依存なし（std のみ）。`unsafe` の追加なし。エンジン（`youtube/queue.rs`）は変更しない。
- ペイロード形式は C# と一致させる: `templateName` の有無（template フックのみ）、ステータスは `UplStatus` 列挙名（PascalCase）、ファイル名 `automationinfo_uploadfinished_{mid}_{yyyy-MM-dd_HH-mm-ss-fff}_{guid8}.json`、mid は `each`/`template`/`all`。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`、winlibs-restore 優先）。frontend の変更は本計画には無い（設定 UI は完成済み）。

## Review Focus

1. **セッション境界のリスト汚染**: 前セッションの終了済み記録が次セッションのペイロードに混入しないこと（開始時クリアをテストで固定）。
2. **間隔ミューテックスの解放**: スポーン失敗時もロックが解放され、後続フックが詰まらないこと（BUG-19 級の再発防止）。
3. **templateName の有無**: each/all で誤って `templateName` が入り、template で欠落していないこと（ペイロード内容をアサートで固定）。
4. **snapshot-miss の欠落**: 傍受時点でスナップショットから消えているアップロードは記録されず、最終ペイロードから欠落する（設計の明記済み逸脱。発生時は tracer で可視化すること）。
5. **実パスでの誤起動防止**: テストが本番スポーナーや実設定のパスに触れていないこと（構成で保証し、レポートに明記）。

## File Structure

Rust:
- `tauri-app/src-tauri/src/automation.rs`（新規）— `ProcessSpawner` trait＋本番実装、`AutomationExecutor`（単一飛行・間隔・ペイロード書き出し・ファイル名生成）、`FinishedRecord`、`delete_automation_info_files`
- `tauri-app/src-tauri/src/commands.rs` — 装飾 sink（`AutomationHookSink`）、共有セッション状態、最終フック関数、`run_upload_session_with` への終了コールバック追加
- `tauri-app/src-tauri/src/lib.rs` — `pub mod automation`、`AppState.automation_executor`、setup での構築（sink 差し替え＋起動時クリーンアップ）

---

### Task 1: 実行基盤（スポーナー seam＋実行器）

**Files:**
- Create: `tauri-app/src-tauri/src/automation.rs`
- Modify: `tauri-app/src-tauri/src/lib.rs`（`pub mod automation;` のみ）

**Interfaces:**
- Produces（`automation.rs`）:
  - `trait ProcessSpawner: Send + Sync { fn spawn(&self, exe: &Path, arg: &Path, cwd: &Path) -> Result<(), String> }`
  - `struct CommandSpawner` — 本番実装。`Command::new(exe).current_dir(cwd).arg(arg).spawn()` し、`wait` せず `Ok(())`（子ハンドルは drop）。失敗は `Err(String)`
  - `struct AutomationExecutor { spawner: Arc<dyn ProcessSpawner>, flight_lock: Mutex<()>, last_execution: Mutex<Option<Instant>> }`
    - `new(spawner: Arc<dyn ProcessSpawner>) -> Self`
    - `execute(&self, store: &ContentStore, tracer: &Tracer, exe_path: &str, mid_text: &str, template_name: Option<&str>, uploaded_files: &[(String,String)]) -> Result<(), String>`
      - 空白パスの場合は `Ok(())` で無操作（呼び出し側ゲートの二重防御）
      - 単一飛行ロック保持下: 設定 `automation_delay_in_seconds` をライブ読みし、前回起動からの残り間隔を待つ（初回は待たない、0 以下は即時）
      - ペイロードファイル名を生成し `store.write_upload_result(file_name, &info)` で書き出す（`template_name: None` はフィールド省略＝既存 DTO の skip_serializing_if）
      - 直前で `last_execution = now` を刻み、`spawner.spawn(exe, json_path, cwd)` を呼ぶ（cwd は exe の親、無ければ保存フォルダ）
      - 失敗は `Err(String)` を返し、ロックは全経路で解放される（スコープガード）
    - `fire_and_forget(...)` — `execute` を専用スレッドで呼ぶ薄いラッパー（失敗は tracer 記録済みの前提で戻り値を捨てる。スレッド生成失敗時も tracer 記録のみ）
  - `delete_automation_info_files(dir: &Path)` — `automationinfo_uploadfinished_*.json` に一致するファイルを削除する best-effort クリーンアップ（個別失敗は無視。呼び出し側が tracer で起動を止めない）
  - ファイル名の guid8 は C# `UploadRibbonViewModel.cs:650` の式を転写する（出典コメント付き、間隔書式は `yyyy-MM-dd_HH-mm-ss-fff` 相当を chrono で組む）

- [ ] **Step 1: Write failing tests** — フェイクスポーナー（記録型）で: (a) 実行成功でスポーン記録 `{exe, arg=jsonパス, cwd=親}` とペイロードファイルが存在し内容が期待どおり（templateName 有無の両ケース、ステータス文字列）、(b) 空白パスは無操作（ファイルもスポーンも無し）、(c) 間隔: 2回の連続実行で2回目が間隔分待たれること（テスト用に短い間隔を注入できる seam を最小限追加してよい。実設定の秒単位を待たないこと）、(d) スポーン失敗でもロックが解放され次回実行できること、(e) クリーンアップが対象パターンのみ削除すること。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 上記 Interfaces のとおり。間隔の注入 seam は `#[cfg(test)]` ではなく通常コンストラクタ引数なしの内部フィールドとし、本番は設定読み、テストは差し替え可能にする（設計の裁量内としてレポートに明記）。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): add automation hook executor with spawner seam`

### Task 2: フック発火配線（装飾 sink＋最終フック）

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`（装飾 sink、共有状態、最終フック、終了コールバック配線）
- Modify: `tauri-app/src-tauri/src/lib.rs`（`AppState.automation_executor`、setup 配線、起動時クリーンアップ呼び出し）

**Interfaces:**
- Consumes: Task 1 の `AutomationExecutor`／`ProcessSpawner`（本番は `CommandSpawner`）、既存 `ContentStore::write_upload_result` は Task 1 経由のみ。
- Produces:
  - `FinishedRecord { guid: Uuid, file_path: String, status_name: String, template_guid: Option<Uuid>, template_name: Option<String>, enable_automation: bool, execute_after_each_path: String, execute_after_template_path: String, execute_after_all_path: String }` — 傍受時キャプチャ（設計 §4.2。スナップショットに無いアップロードは記録せず tracer に可視化）
  - `AutomationSessionState { finished: Mutex<Vec<FinishedRecord>> }`（`Arc` で upload sink と session sink・終了コールバックが共有）
  - `AutomationHookSink`（`UploadEventSink` 装飾）: `UploadFinished` 傍受でスナップショット取得→レコード追記→each 発火（条件付き）→template 条件（同テンプレート全件が ReadyForUpload でない）を満たせば template 発火。発火は `fire_and_forget`。内側 sink への転送は元のまま
  - `TauriSessionEventSink` への session-started フック: 状態リストをクリアする
  - セッション終了コールバック: `run_upload_session_with` に `Option<&dyn Fn(&SessionEndContext)>` 相当の引数を追加し、session-finished 発行直後・claim 解放前に呼ぶ。`SessionEndContext { result: UploaderResult, upload_stopped: bool }`。最終フック関数 `fire_final_automation_hooks(state, executor, context)` が (a) ゲート `result != NothingDone && !upload_stopped`、(b) abort-template（終了済みレコードのあるテンプレートのうち、現在のスナップショットで ReadyForUpload が残るもの）、(c) all（終了済みレコードのテンプレートから実行パスを重複除去して1回ずつ）を発火する。呼び出し側（`start_uploads` spawn）は本番クロージャを渡し、既存テストは no-op を渡す

- [ ] **Step 1: Write failing tests** — テンプストア＋フェイク実行器（記録型スポーナー共有）で: (a) each が完了ごとに1回、ペイロード1件で発火する、(b) template は同テンプレートの最後のアップロード完了時のみ発火し、他テンプレートの完了では発火しない、(c) `enable_automation=false` では何も発火しない、(d) session-started でリストがクリアされ前セッションの記録が次に混入しない、(e) 最終フック: all が重複除去されつつ1回、ゲート条件（NothingDone/停止時）で発火しない、(f) abort-template が条件を満たすテンプレートにのみ発火する、(g) スナップショット欠落時は記録されず tracer 記録が残ること（少なくとも無操作で落ちないこと）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 装飾 sink と共有状態、終了コールバック、`AppState` フィールド、setup 配線（sink 差し替え・クリーンアップ呼び出し）。既存セッション/IPC テストの呼び出し側は no-op コールバックで追随させる。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): fire automation hooks on upload completion`

### Task 3: 手動検証と Phase 6b レポート

**Files:**
- Create: `tauri-app/PHASE6B_REPORT.md`

**Interfaces:**
- Produces: 対応表（each/template/all＋クリーンアップの C#→実装→証拠）、実機確認の記録（マーカースクリプトでのペイロード生成・起動・間隔観測・再起動時クリーンアップ）、再実行 totals、残件集約（次計画の後処理アクションの範囲、台帳 deferred の最終 triage 入力）。

- [ ] **Step 1: 手動起動チェック** — 一時 suffix の dev 起動で、テンプレートの自動化パスに一時ディレクトリの無害なマーカースクリプトを設定し、アップロード完了（認証失敗の Failed でもフックは発火する）でペイロード JSON とマーカー出力が生成されることを確認する。間隔設定（例2秒）で2件目の発火が遅れることも確認する。再起動で残存ペイロードが削除されることを確認する。記録する（プロセス停止・一時ディレクトリ削除・実データ無接触）。
- [ ] **Step 2: Write the report** — 全主張をトレース可能にする。
- [ ] **Step 3: Re-run verification** — GNU cargo test 全体＋アサーションスクリプト（5b からの維持分）＋`npm run build` を実行し記録する。
- [ ] **Step 4: Commit** — `docs(tauri): record Phase 6b automation hooks coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 6c 後処理アクション**: PostUploadAction 実行（Sleep/Hibernate/Shutdown/Close/FlashTaskbar）＋ポストポーン。電源系操作はフェイク seam 必須。
2. **Phase 6d フォルダ監視**: `notify` 導入、逐次コンシューマ、リトライ、テンプレート変更時の再同期方針。
3. **Phase 7 β / Phase 8 配布**: 実データβテスト、NSIS 配布、NOTICE、CI での .NET ハーネス実行と MSVC 再検証。
