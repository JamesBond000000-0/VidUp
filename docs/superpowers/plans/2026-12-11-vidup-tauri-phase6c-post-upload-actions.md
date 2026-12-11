# VidUp Tauri Phase 6c Post-Upload Actions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** セッション完了後の後処理アクション（FlashTaskbar / Close / Sleep / Hibernate / Shutdown）とポストポーン待機を、フェイク seam 背後の実行器とともに実装する。

**Architecture:** サーバ側セッション状態（AppState: アクション選択・ポストポーンフラグ・保留スロット・世代カウンタ）を新コマンドで操作し、実行は `run_upload_session_with` 内のセッション終了コールバック（claim 保持中）から分離タスクとして起動する。OS 実行は `PostUploadOsExecutor` trait に隔離し、本番実装のみが `os_windows.rs` で Win32 を呼ぶ。自動テストは記録フェイクのみで、実電源操作・実プロセス起動は一切行わない。

**Tech Stack:** Rust (Tauri v2 / tokio / windows crate) / React 19 + TypeScript（配線のみ）

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase6c-post-upload-actions-design.md`（binding）

## Global Constraints

- 既存 .NET コードは変更しない。`unsafe` は `os_windows.rs` に限定する。新規クレート依存なし（`windows` クレートの feature 追加のみ: `Win32_Security` / `Win32_System_Threading` / `Win32_UI_WindowsAndMessaging`）。
- 実電源操作（スリープ・休止・シャットダウン）と実プロセス起動は自動テストで一切実行しない。手動確認でも電源系アクションは発火させない（FlashTaskbar と配線確認に限る）。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`、winlibs-restore 優先）。frontend は `npm run build`（tsc strict）＋境界付き手動起動チェック。
- セッション状態（アクション選択・ポストポーン）は設定ファイルへ永続化しない（プロセス名のみ既存どおり永続）。
- 実行ゲートは C# parity: `action != None && data_sent && !upload_stopped`、保留中は新規セッション開始／ポストポーン OFF でキャンセル、待機後のアクションは再読する。

## Review Focus

1. **発火直前の競合**: claim が取られた状態で電源アクションが実行器に届かないこと（claim 保持中登録＋発火直前再検証の非対称が崩れていないこと）。
2. **二重保留の抑止**: 保留タスクが存在する間に次セッションが完了しても二重に後処理が起動しないこと。
3. **Close の順序**: フラッシュ前に exit しないこと（保存漏れ防止をテストで固定）。
4. **電源系の誤発火**: テストや手動確認で実スリープ／シャットダウンが走らないこと（フェイク seam の構成保証）。
5. **FlashTaskbar テイルの世代**: 10秒テイル終了時のリセットが新セッションの進捗表示を消さないこと。

## File Structure

Rust:
- `tauri-app/src-tauri/src/os_windows.rs` — `PostUploadOsExecutor` trait＋本番実装（suspend / shutdown / process_exists）、名前正規化の純粋ヘルパ
- `tauri-app/src-tauri/src/commands.rs` — セッション状態、2コマンド、保留登録・実行タスク（ポストポーンループ＋分岐）、セッション終了コールバックへの組み込み
- `tauri-app/src-tauri/src/dto.rs` — `PostUploadAction` の wire 表現（frontend union と一致させる）
- `tauri-app/src-tauri/src/lib.rs` — `AppState` フィールド、handler 登録
- `tauri-app/src-tauri/Cargo.toml` — windows feature 追加

Frontend:
- `tauri-app/src/types.ts` / `src/api.ts` — コマンドラッパーと型の追随（既存 union 型は流用）
- `tauri-app/src/App.tsx` — アクション選択・ポストポーン変更のサーバ反映

---

### Task 1: OS 実行 seam と本番実装

**Files:**
- Modify: `tauri-app/src-tauri/src/os_windows.rs`
- Modify: `tauri-app/src-tauri/Cargo.toml`（windows feature 追加）

**Interfaces:**
- Produces:
  - `trait PostUploadOsExecutor: Send + Sync { fn suspend(&self, hibernate: bool) -> Result<(), String>; fn shutdown(&self) -> Result<(), String>; fn process_exists(&self, process_name: &str) -> bool }`
  - `struct OsPostUploadExecutor` — 本番実装（`unsafe` はこのファイル内に限定）:
    - `suspend`: Powrprof `SetSuspendState(hibernate, false, false)`。戻り値 0 なら最終エラー込みで `Err`
    - `shutdown`: `SeShutdownPrivilege` を有効化して `ExitWindowsEx(0x1, 0)`（フラグ追加なし）。権限取得・呼び出しの失敗は `Err`（最終エラー込み）
    - `process_exists`: ToolHelp スナップショットで列挙し、名前一致は下記ヘルパで判定。スナップショット取得失敗時は `false` ではなく呼び出し側が待機継続できる形に寄せるため、失敗時は tracer 記録可能な `Err` ではなく `true` を返す（誤って即実行しない側に倒す。根拠をコメントに明記）
  - `pub fn strip_process_name(setting: &str) -> String` — 設定文字列から basename を取り、末尾の拡張子を1つ除去する純粋関数（`GetFileNameWithoutExtension` 相当）
  - `pub fn process_name_matches(exe_file_name: &str, target_name: &str) -> bool` — exeファイル名から拡張子を1つ除去し、大文字小文字非区別で一致判定する純粋関数

- [ ] **Step 1: Write failing tests** — 純粋関数: `strip_process_name`（パス付き・拡張子なし・多重拡張子 `foo.bar.exe`→`foo.bar`・空白）、`process_name_matches`（一致・大小文字差・拡張子差・部分一致でないこと）。実 OS 関数はテストから直接呼ばない（`suspend`/`shutdown` は本番実装のコード存在とコンパイルのみで検証し、テストでは呼ばない）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — trait＋本番実装＋純粋ヘルパ。Cargo.toml の windows feature に上記3つを追加する。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): add post-upload OS executor seam`

### Task 2: セッション状態とコマンド＋frontend 配線

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`、`dto.rs`（`PostUploadAction` 型）、`lib.rs`（`AppState` フィールド＋登録）
- Modify: `tauri-app/src/types.ts`、`tauri-app/src/api.ts`、`tauri-app/src/App.tsx`

**Interfaces:**
- Consumes: Task 1 の trait（型のみ。本タスクでは実行しない）。
- Produces:
  - `PostUploadAction`（Rust enum、serde 表現は frontend union `types.ts` の既存文字列と完全一致させる — 実装時に型定義を確認すること）: `None` / `FlashTaskbar` / `Close` / `SleepMode` / `Hibernate` / `Shutdown`
  - `AppState` 追加フィールド: `post_upload_action: Mutex<PostUploadAction>`（初期値 `None`）、`postpone_post_upload_action: AtomicBool`（初期値は UI の現行既定と同一値。実装時に `App.tsx` の初期値を正とする）、`pending_post_upload: Mutex<Option<CancellationToken>>`、`session_generation: AtomicU64`
  - コマンド `set_post_upload_action(action) -> PostUploadAction`（適用値を返す）、`set_postpone_post_upload_action(enabled: bool) -> bool`（false のとき保留スロットをキャンセルして空ける。true は予約も再開もしない）
  - frontend: ステータスバーの選択・ポストポーン操作で上記コマンドを呼び、戻り値でローカル表示を追随させる（失敗時は既存トースト＋表示を巻き戻す。プロセス名の永続化は既存経路のまま）

- [ ] **Step 1: Write failing tests** — (a) 2コマンドの往復（設定→取得相当の返却値、初期値が UI 既定と一致）、(b) ポストポーン OFF で保留中トークンがキャンセルされスロットが空くこと（事前にテスト用トークンをスロットへ差し込む）、(c) ON では保留中トークンに触らないこと。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 状態・コマンド・登録・frontend 配線。
- [ ] **Step 4: Run to verify pass**（cargo 全体＋`npm run build`）。
- [ ] **Step 5: Commit** — `feat(tauri): add post-upload action session state and commands`

### Task 3: 実行タスク（ゲート・ポストポーン・分岐）

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`（実行タスク本体、セッション終了コールバックへの組み込み、フラッシュ順序）

**Interfaces:**
- Consumes: Task 1 の `PostUploadOsExecutor`、Task 2 の状態フィールドとフラッシュ関数（`flush_pending_saves`）。
- Produces:
  - `launch_post_upload_action(state..., session_end_context)` — ゲート評価（アクション非 None・data_sent・!stopped・保留スロット空き）を通ったときのみ保留トークンをスロットへ登録し、分離タスクを起動する。登録はセッション終了コールバック内（claim 保持中）から行われる前提で、スロット占有時は起動しない
  - 実行タスク本体: (1) ポストポーン有効かつプロセス名設定が非空白なら、`strip_process_name` した名前で `process_exists` を5分間隔（キャンセル可能 select）でポーリング（間隔はテスト注入可能なフィールド/引数とし、本番は5分）、キャンセル時は無実行で終了、(2) アクションを再読し、発火直前再検証（トークン未キャンセルかつセッション claim が空き）を通ったときだけ分岐実行、(3) 分岐: Sleep/Hibernate/Shutdown は executor 呼び出し（失敗は tracer 記録のみ）、Close は `flush_pending_saves` 後に `AppHandle::exit(0)`、FlashTaskbar は `Paused@100` 設定→10秒テイル（キャンセル不可）→世代一致時のみタスクバー reset、(4) 終了時にスロットを空ける（自トークンの場合のみ）
  - `start_uploads` の claim 成功直後に、保留スロットのキャンセルと世代カウンタのインクリメントを行う

- [ ] **Step 1: Write failing tests** — フェイク executor（記録型＋_exists スクリプト列）で: (a) ゲート（アクション None / stopped / data_sent でない）は一切実行しない、(b) ポストポーン: 存在→存在→不存在で待機後に実行される（短縮間隔を使用）、(c) 待機中キャンセルで実行されない、(d) 発火直前に claim が占有されていると実行されない（競合ピンの競合条件を再現する）、(e) Close はフラッシュ後に exit する順序（フェイク越しに順序を記録）、(f) FlashTaskbar は Paused@100 を設定し、世代が変わっていたらテイル後リセットしない、(g) 二重起動抑止（スロット占有時は2つ目が起動しない）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 上記 Interfaces のとおり。タスクバー設定は 6a の既存ヘルパ経路を再利用する。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): execute post-upload actions after sessions`

### Task 4: 手動検証と Phase 6c レポート

**Files:**
- Create: `tauri-app/PHASE6C_REPORT.md`

**Interfaces:**
- Produces: 対応表（アクション別・ポストポーン・ゲート）、再実行 totals、手動確認の記録（配線往復と FlashTaskbar の表示のみ。電源系は発火させない）、残件集約（フォルダ監視の次計画への申し送り、台帳 deferred の最終 triage 入力）。

- [ ] **Step 1: 手動起動チェック** — (a) アクション選択とポストポーン切替がサーバ状態へ反映されること（IPC 読み戻し）、(b) FlashTaskbar はデータ送信を伴うセッションが無い環境では発火しないため、ゲートで抑止されることの確認に留め、発火自体はフェイクテストの証拠とする（正直に記録）、(c) 終了時に保留タスクが残存プロセスなく終わること。
- [ ] **Step 2: Write the report** — 全主張をトレース可能にする。
- [ ] **Step 3: Re-run verification** — GNU cargo test 全体＋アサーションスクリプト＋`npm run build`。
- [ ] **Step 4: Commit** — `docs(tauri): record Phase 6c post-upload actions coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 6d フォルダ監視**: `notify` 導入、逐次コンシューマ、リトライ、テンプレート変更時の再同期方針（`add_files` の `consider_automation_dir` を true で呼ぶ内部経路を含む）。
2. **Phase 7 β / Phase 8 配布**: 実データβテスト、NSIS 配布、NOTICE、CI での .NET ハーネス実行と MSVC 再検証。
