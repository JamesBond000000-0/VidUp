# VidUp Tauri Phase 6d Folder Watching Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** テンプレート自動化フォルダの監視と自動取込を実装する: notify ベースの監視マネージャ（再同期付き）、逐次コンシューマ（書込完了リトライ）、内部取込＋自動セッション開始、取込通知イベント。

**Architecture:** 単一 `RecommendedWatcher` の背後に購読エントリ集合（フォルダ＋再帰＋テンプレート別フィルタ）を維持する `WatcherManager` を置き、テンプレート変更コマンドの成功後にグラフスナップショットから再同期する。イベントはコールバックから無制限キューへ入り、逐次コンシューマが書込完了を待ってから managed 状態経由で内部取込を呼ぶ。ドメインマッチング（`lists.rs`）とエンジンは変更しない。

**Tech Stack:** Rust (Tauri v2 / tokio / notify クレート新規追加) / React 19 + TypeScript（購読配線のみ）

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase6d-folder-watching-design.md`（binding）

## Global Constraints

- 既存 .NET コードは変更しない。ドメインマッチング（`domain/lists.rs`）とエンジン（`youtube/queue.rs`）は変更しない。
- 新規依存は `notify` クレートのみ許可する（親設計で選定済み）。features は既定で足りる範囲に限定する。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`。ld.exe/dlltool の有無はセッション毎に確認し、揃わなければ一時シムをシェル側に置く。リポジトリへは持ち込まない）。
- テストは一時ディレクトリのみを使い、リトライ間隔は注入して高速化する。本番の30秒×10回を待たせない。
- 秘密情報はイベントに含めない（`upload:added` は GUID のみ）。保存契機の表は不変（取込は既存 `add_files` の同期保存に従う）。

## Review Focus

1. **再同期の取りこぼし**: テンプレート編集後に旧フォルダが監視され続けたり、新フォルダが未監視のままだったりしないこと（差分テストで固定）。
2. **二重取り込み**: Create＋Rename-To の二重発火や複数購読マッチで同一ファイルが二重に取り込まれないこと。
3. **書込中ファイルの暴走**: 書き込み中のファイルを即座に取り込んで失敗ループにならないこと（リトライ上限と見送りの固定）。
4. **フォールバックアカウントの誤用**: テンプレート未マッチ時に意図しないアカウントへ付くことなく、記録が残ること。
5. **終了時の残留**: 終了後にコンシューマ/監視スレッドが残らないこと（CloseRequested の停止順序をテストと手動で確認）。

## File Structure

Rust:
- `tauri-app/src-tauri/src/watcher.rs`（新規）— エントリ導出・一致判定の純粋関数、マネージャ（バックエンド seam）、イベント種別マッピング
- `tauri-app/src-tauri/src/commands.rs` — 消費ループ、内部取込配線、自動開始（内部経路切り出し）、再同期フック、`upload:added` 発行
- `tauri-app/src-tauri/src/dto.rs` — `UploadAddedView`
- `tauri-app/src-tauri/src/lib.rs` — `pub mod watcher`、`AppState.watcher` フィールド、setup 構築、CloseRequested への停止組み込み
- `tauri-app/src-tauri/Cargo.toml` — `notify` 追加

Frontend:
- `tauri-app/src/api.ts` — `upload:added` イベント定数と購読ヘルパ
- `tauri-app/src/types.ts` — `UploadAddedView` ミラー
- `tauri-app/src/App.tsx` — 購読して初期状態を再読する

---

### Task 1: 監視マネージャと一致判定

**Files:**
- Create: `tauri-app/src-tauri/src/watcher.rs`
- Modify: `tauri-app/src-tauri/Cargo.toml`（`notify` 追加）、`tauri-app/src-tauri/src/lib.rs`（`pub mod watcher;` のみ）

**Interfaces:**
- Produces（`watcher.rs`）:
  - `struct WatchEntry { folder: PathBuf, recursive: bool, subscribers: Vec<WatchSubscriber> }`、`struct WatchSubscriber { template_guid: Uuid, file_filter: String }`（folder は absolutize 正規化済みキー）
  - `desired_watch_entries(templates: &[Template], exists: impl Fn(&Path) -> bool) -> Vec<WatchEntry>` — ゲート（`enable_automation && automation_settings.add_new_files_automatically`）、逸脱フォルダ非空白なら非再帰で（存在する場合のみ）、そうでなければ FolderBased かつルート存在時のみ再帰。同一フォルダは購読者統合（recursive の OR は、混在時は再帰側へ寄せる）
  - `entry_matches(entry: &WatchEntry, path: &Path) -> bool` — 再帰エントリは配下全体、非再帰は直下のみ。ファイル名フィルタは購読者ごとに別途評価する
  - `file_filter_matches(filter: &str, file_name: &str) -> bool` — カンマ分割・trim・小文字化、空なら全一致、`*`/`?` ワイルドカード（大文字小文字非区別）
  - `intake_paths(event: &notify::Event) -> Vec<PathBuf>` — `Create(File)` と `Modify(Name(RenameMode::To/ Any))` の宛先のみを対象化し、それ以外（フォルダ作成・Modify.data 等）は無視する純粋マッピング
  - `trait WatchBackend: Send { fn watch(&mut self, path: &Path, recursive: bool) -> Result<(), String>; fn unwatch(&mut self, path: &Path) -> Result<(), String> }` と本番 `NotifyBackend`（`RecommendedWatcher`、コールバックは受信キューへ）
  - `WatcherManager`（内部 `Mutex` 状態＋バックエンド）: `new(queue_sender)`, `resync(&self, templates, exists) -> Result<(), String>`（差分のみ watch/unwatch し、エントリ表を更新）、`matching_subscribers(&self, path: &Path) -> Vec<Uuid>`（含有＋フィルタ一致の購読テンプレート GUID 群）、`stop(&self)`（バックエンド破棄。冪等）

- [ ] **Step 1: Write failing tests** — フェイクバックエンド（記録型）で: (a) 導出のゲート（自動化OFF・取込OFF・FileNameBased で逸脱なし・存在しないフォルダは除外）、(b) 逸脱フォルダの非再帰とルートの再帰、同一フォルダ統合、(c) 再同期差分（追加/削除/変更なしの冪等、購読者のみ変わる場合は watch を触らない）、(d) 一致判定（ファイル名フィルタのカンマ・大小文字・`*`/`?`・空、再帰/直下の含有境界）、(e) イベントマッピング（Create_File / Rename-To のみ対象化、フォルダ・Modify.data は無視）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 上記 Interfaces の純粋部分とマネージャ、notify バックエンド（コールバックは無制限キューへ try_send 相当の非ブロッキング送信。エラーイベントは再同期トリガ用フラグ/キューへも通知する）。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): add folder watcher manager with resync`

### Task 2: 消費ループと配線

**Files:**
- Modify: `tauri-app/src-tauri/src/watcher.rs`（必要ならキュー公開 API の微調整のみ）
- Modify: `tauri-app/src-tauri/src/commands.rs`（消費ループ、内部取込、自動開始の内部経路切り出し、再同期フック、`upload:added` 発行）
- Modify: `tauri-app/src-tauri/src/lib.rs`（`AppState.watcher`、setup 構築とコンシューマ起動、CloseRequested への停止組み込み）
- Modify: `tauri-app/src-tauri/src/dto.rs`（`UploadAddedView { guids: Vec<Uuid> }`）
- Modify: `tauri-app/src/api.ts`、`tauri-app/src/types.ts`、`tauri-app/src/App.tsx`（購読と再読）

**Interfaces:**
- Consumes: Task 1 の `WatcherManager` 全 API、`add_files_impl`（既存）とその結果型、セッション開始の既存内部経路（必要な最小の切り出しを含む）。
- Produces:
  - コンシューマタスク: キューからパスを受信→`matching_subscribers` が空なら破棄→処理中集合で重複排除→書込完了待ち（開けるまで間隔を挟んで最大10回。間隔はテスト注入可能フィールドとし本番30秒。消失したら見送り、10回失敗は tracer 記録して見送り）→フォールバック解決（最初のアカウント。無ければ見送り＋記録）→内部取込（`consider_automation_dir=true`、対象パスは absolutize 済み形式のまま）→取込成功時に `upload:added` 発行→`start_auto_upload` が真なら内部セッション開始（`resume_uploads` は managed 状態値。already-running はトレースして見送り）
  - 再同期フック: `create_template` / `update_template` / `copy_template` / `delete_template` の成功後にマネージャ再同期を呼ぶ共通ヘルパ（失敗は tracer のみでコマンド結果を変えない）。マネージャ不在（テスト用 `AppState`）時は無操作
  - 停止はタスクキャンセル＋マネージャ停止。CloseRequested では既存フロー順序（タイマー停止→watcher 停止→フラッシュ）の位置に置く

- [ ] **Step 1: Write failing tests** — (a) リトライ: ロック中ファイルが途中解放されれば取り込まれる（opener の注入 seam で短縮間隔）、上限到達で見送り、消失で見送り、(b) 重複排除: 同一パス連続イベントは1回だけ取り込まれる、(c) アカウント無しでは見送られる、(d) 自動開始: `start_auto_upload` が真のとき内部開始が1回呼ばれ、claim 中はトレースのみで失敗しない（既存セッション開始テストの流儀で seam を使う）、(e) 再同期フック: テンプレート変更後にマネージャへ再同期が届くこと（フェイクバックエンド越し）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 上記 Interfaces のとおり。コマンド本体の挙動は変えない（切り出しは内部関数の抽出のみとし、既存テストで固定する）。
- [ ] **Step 4: Run to verify pass**（cargo 全体＋`npm run build`）。
- [ ] **Step 5: Commit** — `feat(tauri): consume watched folder events into uploads`

### Task 3: 手動検証と Phase 6d レポート

**Files:**
- Create: `tauri-app/PHASE6D_REPORT.md`

**Interfaces:**
- Produces: 対応表（監視導出・一致・リトライ・取込・自動開始・再同期・終了）、再実行 totals、手動確認の記録（直接投入／サブフォルダ／フィルタ除外／リネーム移動／編集後の再同期／終了時の残留なし）、残件集約（Phase 7β/8 ゲート、台帳 deferred の最終 triage 入力）。

- [ ] **Step 1: 手動起動チェック** — 一時 suffix の dev 起動で FolderBased テンプレート（自動化ON・フィルタ `*.mp4`）を作成し、CDP/ファイル操作で: 直接投入した `.mp4` が一覧に現れる、`.txt` は現れない、サブフォルダ投入も現れる、リネーム移動も取り込まれる、テンプレートのルートを変更すると新フォルダが再起動なしで監視されること、終了時にプロセスが残らないこと。記録する（自動開始はフェイク認証ではセッションが始まらないため、取込＋イベント反映までを実証範囲とし、自動開始はユニット証拠とする旨を正直に記す）。
- [ ] **Step 2: Write the report** — 全主張をトレース可能にする。
- [ ] **Step 3: Re-run verification** — GNU cargo test 全体＋アサーションスクリプト＋`npm run build`。
- [ ] **Step 4: Commit** — `docs(tauri): record Phase 6d folder watching coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 7 β**: GitHub プレリリース配布、実データコピーでの検証（同一 OAuth によるトークン継続、初回書き戻し前バックアップ、旧版ロールバック）、実 Google アカウント E2E。
2. **Phase 8 正式配布**: NSIS、同意ページ、CI（.NET ハーネス実行含む）、NOTICE、パリティ監査、GitHub Release。
3. **YouTube 上へのプレイリスト作成**（採用する場合）: C# 前例のない新規機能。service POST・DTO・コマンド・エラーコードの設計から別途決める。
