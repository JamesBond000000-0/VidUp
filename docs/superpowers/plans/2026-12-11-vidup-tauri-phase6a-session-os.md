# VidUp Tauri Phase 6a Session OS Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Phase 6 のうち既存セッション経路に接続する3系統を完成させる: Rust 駆動タスクバー進捗、スリープ抑止の配線、自動プレイリストタイマー（12時間）とそのイベント発行。

**Architecture:** タスクバー進捗はコマンド層の sink から `Window::set_progress_bar` を直接駆動し（capability 変更なし）、リセットはセッション spawn スコープの RAII ガードで行う。スリープ抑止は専用スレッド所有者が同スレッドで `ExecutionStateGuard` を acquire/release し、セッションタスクの全経路で解放される。タイマーは setup 起動のスケジューラタスクが `Notify`（トグル変更・手動完了）で再計算し、イベントは共有内部実行関数の内側から発行する（claim 成功後に開始、完了時に結果）。初期表示は `get_initial_state` のシードフィールドで保証する。

**Tech Stack:** Rust (Tauri v2 / tokio) / React 19 + TypeScript / Windows API (`windows` crate、既存 feature のみ + 必要なら追加)

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase6a-session-os-design.md`（binding）

## Global Constraints

- 既存 .NET コードは変更しない。`unsafe` は `os_windows.rs` に限定する。キルスイッチ系の OS 操作（後処理アクション実行・外部フック）は Phase 6b であり、本計画では実装しない。
- 新規依存は導入しない（tokio time / tokio-util / windows crate は既存。capability ファイルも変更しない — タスクバーは Rust 駆動のため不要）。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`、winlibs-restore 優先、`RUSTFLAGS` はシェル限定）。スリープ抑止の OS レベル実証（昇格 `powercfg /requests`）は自動化せず手動ゲートとして記録する。
- frontend タスクは better-* スキル群を load して適用する。新しいテスト基盤は導入しない。
- 秘密情報はイベント/DTO に含めない。タイマー時刻計算は壁時計 `NaiveDateTime`。
- 保存契機の表は不変。タイマー実行自体は既存 `run_auto_set_playlists` の内部処理（スタンプ＋即時保存）に従う。

## Review Focus

1. **タスクバー進捗の stuck**: セッションが panic/Err で終わったときもバーが残り続けないこと（RAII リセット）。
2. **スリープ所有者のリーク/ハング**: セッション終了時にスレッドが確実に終わり、join で固まらないこと（全経路テスト）。
3. **タイマーの密再発火**: claim 失敗やスタンプ前 Err のときに再試行ループで YouTube API を叩き続けないこと。
4. **起動直後の表示齟齬**: リスナー登録前に発行されたイベントを取りこぼしても、初期表示（有効/次回/実行中）が正しいこと（シードフィールド）。
5. **手動実行との二重実行**: 手動とタイマーが重なっても二重に API を呼ばず、次回予定が新しいスタンプから正しく再計算されること。

## File Structure

Rust:
- `tauri-app/src-tauri/src/commands.rs` — タスクバー sink 配線と進捗写像、RAII ガード、タイマー純粋関数、共有実行関数へのエミッタ threading、トグル/手動完了時の Notify、DTO 追加に伴う `get_initial_state` シード
- `tauri-app/src-tauri/src/dto.rs` — `AutoSettingPlaylistsChangedView` / `AutoSetTimerView`、`InitialState.auto_set_timer`
- `tauri-app/src-tauri/src/os_windows.rs` — `SleepInhibitionHandle`（専用スレッド所有者）、`acquire()` の戻り値確認
- `tauri-app/src-tauri/src/lib.rs` — `AppState` へのタイマー `Notify`/`CancellationToken`、setup でのスケジューラ spawn と CloseRequested へのキャンセル組み込み

Frontend:
- `tauri-app/src/types.ts` — 上記 DTO のミラーと `InitialState.auto_set_timer`
- `tauri-app/src/App.tsx` — イベントハンドラの実接続（running フラグ）、初期表示のシード適用
- `tauri-app/src/components/StatusBar.tsx` — 実行中表示の配線（既存インジケータの流儀で）

---

### Task 1: タスクバー進捗（Rust 駆動）

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`（sink 群、`run_upload_session_with` 呼び出し側 spawn、`taskbar_progress_percent` 純粋関数とテスト）

**Interfaces:**
- Produces:
  - `taskbar_progress_percent(pct: f32) -> u32` — NaN/範囲外も 0..=100 にクランプした整数パーセント
  - `TauriUploadEventSink` の `UploadStatsUpdated` 処理で `Normal`＋進捗を設定。`TauriSessionEventSink` の session-started で `Normal@0` を設定
  - `TaskbarResetGuard`（RAII）: セッション spawn 内で生成され、drop で `None`（バー非表示）へ戻す（clamp/設定失敗は無視し、panic させない）。リセット責務はこのガードに一本化し、session-finished sink はリセットしない
  - ウィンドウ取得は既存の `"main"` ラベル経路（`get_webview_window("main")` 相当。取得失敗時は無操作）

- [ ] **Step 1: Write failing tests** — `taskbar_progress_percent`: 0.0→0、0.5→50、1.0→100、負数→0、>1→100、NaN→0。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 純粋関数＋sink 配線＋RAII ガード（`start_uploads` の spawn クロージャ内で `run_upload_session_with` 呼び出しをガードのスコープに入れる。panic-unwind でも drop が走る位置に置く）。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。手動確認: dev 起動でアップロード開始→Windows タスクバーに進捗バーが出て、完了で消えることを目視記録する（スクリーンショットはデスクトップ領域のため撮れない場合は、その旨とコード経路の確認内容を記録）。
- [ ] **Step 5: Commit** — `feat(tauri): drive Windows taskbar progress from upload stats`

### Task 2: スリープ抑止の配線

**Files:**
- Modify: `tauri-app/src-tauri/src/os_windows.rs`（`acquire()` 戻り値確認、`SleepInhibitionHandle`、テスト）
- Modify: `tauri-app/src-tauri/src/commands.rs`（`start_uploads` spawn への所有者組み込み）

**Interfaces:**
- Produces:
  - `ExecutionStateGuard::acquire(&mut self) -> bool`（既存テスト呼び出しは追随修正。成功時のみ held=true）
  - `SleepInhibitionHandle`:
    - `start(tracer: Arc<Tracer>) -> Self` — 専用 `std::thread` がガードを acquire し（失敗時は tracer に記録）、停止シグナルまでブロックする。取得成否を `AtomicBool` で公開する
    - `acquired(&self) -> bool`
    - `stop(self)` および `Drop` — シグナルを送ってスレッドを終了させる（join は即応答する設計とし、join の失敗は無視。スレッドのライフサイクルにハング経路を持たせない）
  - `start_uploads` の spawn 内で所有者を起動し、`run_upload_session_with` の戻り後（全経路）に drop で解放する（セッション claim ガードと同スコープ）

- [ ] **Step 1: Write failing tests** — 所有者ライフサイクル: start→`acquired` が時間内（ポーリング＋タイムアウト付き）に true、stop 後スレッド終了（join 完了を時間内で確認）、二重 stop/drop でもハング・panic なし。既存ガードテストは新署名に追随させる。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — 所有者と戻り値確認（失敗時 tracer 記録）。`commands.rs` の spawn クロージャへ組み込み、tracer は `state.tracer` のクローンを渡す。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): hold sleep inhibition during upload sessions`

### Task 3: 自動プレイリストタイマー基盤

**Files:**
- Modify: `tauri-app/src-tauri/src/dto.rs`（`AutoSettingPlaylistsChangedView`、`AutoSetTimerView`、`InitialState.auto_set_timer`）
- Modify: `tauri-app/src-tauri/src/commands.rs`（純粋関数、内部実行関数へのエミッタ threading、INF0018 実時刻化、トグル/手動完了 Notify、シード導出）
- Modify: `tauri-app/src-tauri/src/lib.rs`（`AppState` フィールド、スケジューラ spawn）
- Modify: `tauri-app/src/types.ts`、`tauri-app/src/App.tsx`、`tauri-app/src/components/StatusBar.tsx`（ミラー、ハンドラ実接続、シード適用）

**Interfaces:**
- Produces:
  - `next_auto_set_run_at(last_stamp: NaiveDateTime, now: NaiveDateTime, enabled: bool) -> Option<NaiveDateTime>` — 無効時は None。有効時は `last_stamp + 12h`（計算の下限は発生しない純粋な加算結果を返し、呼び出し側が「過去なら即時」と解釈する。`DateTime.MinValue` 相当の古いスタンプでも overflow しないこと）
  - DTO: `AutoSettingPlaylistsChangedView { success: bool, running: bool, message: String }`／`AutoSetTimerView { enabled: bool, running: bool, next_run_at: Option<String>, message: String }`。`InitialState` に `auto_set_timer: AutoSetTimerView` を追加（`get_initial_state_impl` が設定スナップショットと実行中フラグから導出。`message` は §4.3 の文言規則に従う）
  - 内部実行関数はエミッタ `&dyn Fn(AutoSettingPlaylistsChangedView)` を受け取り、claim 成功後に開始イベント、完了時に結果イベントを発行する。手動コマンドも同じエミッタ経路で発行する（C# parity）。既存 wiremock テストは no-op エミッタを渡す
  - INF0018 系の文言は実スケジュール時刻へ置換する（有効時: 完了時刻＋12時間の `"Next auto set playlists: {日時}."`、無効時: C# の無効文言を転写）
  - スケジューラ: `AppState` に `auto_set_notify: Arc<Notify>` と `auto_set_cancel: CancellationToken` を持たせ、setup 後に spawn するループ（計算→sleep/select→発火→再計算）。claim 失敗時は完了 Notify を待ってから再計算し、スタンプ前 Err 時は試行終了＋12時間で再武装する（設計 §4.3 の規約）
  - `update_settings_impl` 成功パスで `auto_set_playlists` の実効値が変わった場合に Notify する。手動実行コマンドの成功完了時も Notify する

- [ ] **Step 1: Write failing tests** — (a) `next_auto_set_run_at`: 無効→None、期限内→残り時刻、期限切れ→過去時刻（即時扱い）、MinValue スタンプで overflow しない。(b) シード導出: 無効時は message が無効文言・next None、有効時は next_run_at が計算どおり、実行中は running=true。(c) イベント DTO のシリアライズ（snake_case、secret 無し）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — DTO 群、純粋関数、エミッタ threading、スケジューラ、トグル/手動完了 Notify、フロント実接続（`running` で実行中表示、`success` は色分けのみ。初期表示はシードから）。
- [ ] **Step 4: Run to verify pass** — cargo 対象＋全体、`npm run build` green。手動確認: トグル ON で次回予定表示→（期限切れスタンプを一時ディレクトリの設定ファイルで作り）即時実行され完了イベントで表示が更新されること、トグル OFF で次回表示が消えること。記録する。
- [ ] **Step 5: Commit** — `feat(tauri): add auto-playlist timer with state events`

### Task 4: 終了処理と Phase 6a レポート

**Files:**
- Modify: `tauri-app/src-tauri/src/lib.rs`（CloseRequested へのタイマーキャンセル組み込み）
- Create: `tauri-app/PHASE6A_REPORT.md`

**Interfaces:**
- Produces: 終了時キャンセル（順序: タイマー停止→既存の保存フラッシュ）。`PHASE6A_REPORT.md`（対応表・検証 totals 再実行値・手動ゲート記録: 昇格 `powercfg /requests` の手順と未実施であること・残件集約＝6b/6c の範囲と台帳 deferred の最終 triage 入力）。

- [ ] **Step 1: Implement** — CloseRequested ハンドラで `auto_set_cancel` をキャンセルしてから既存フラッシュを実行する。
- [ ] **Step 2: Write the report** — 全主張をタスクレポートとテスト名にトレースする。
- [ ] **Step 3: Re-run verification** — GNU cargo test 全体＋アサーション（他フェーズから維持があれば）＋`npm run build` を実行し記録する。手動確認: 終了時にタイマーが残存プロセスなく終わること。
- [ ] **Step 4: Commit** — `docs(tauri): record Phase 6a session OS coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 6b 後処理アクション＋自動化フック**: PostUploadAction 実行（ポストポーン付き）、テンプレート別フック実行。プロセス実行はフェイク seam 必須。
2. **Phase 6c フォルダ監視**: `notify` 導入、逐次コンシューマ、リトライ、テンプレート変更時の再同期方針の決定。
3. **Phase 7 β / Phase 8 配布**: 実データβテスト、NSIS 配布、NOTICE、CI での .NET ハーネス実行と MSVC 再検証。
