# VidUp Tauri Phase 6a 設計 — セッション連携（タスクバー進捗・スリープ抑止・タイマー）

日付: 2026-12-11
位置づけ: `2026-12-10-vidup-tauri-port-design.md` §8 Phase 6 のうち、既存セッション経路に接続する3系統を先行させるもの。後処理アクション実行と自動化フックは Phase 6b、フォルダ監視は Phase 6c としてそれぞれ独立計画とする（オーナー選択: 分割方式B）。

## 1. 意図と現状

Phase 6 の7系統はいずれもデータ側の受け口（設定フィールド、統計イベント、手動実行コマンド）は完成しているが、OS への実行経路が無い。6a はそのうち「既存のセッション/設定経路に接続するだけ」で、新規依存も危険な OS 操作も伴わない3系統を閉じる:

1. **タスクバー進捗表示** — 統計スナップショット（`total_progress_percentage`）は毎2秒イベントとして既に流れているが、Windows タスクバーには一切出ていない。
2. **スリープ抑止の配線** — `ExecutionStateGuard`（`os_windows.rs`）は Phase 0 で同梱済みだが本番経路から一度も呼ばれていない（取得戻り値も捨てている）。アップロード中に OS がスリープすると resumable が切れる。
3. **自動プレイリストタイマー（12時間）** — 手動実行 `run_auto_set_playlists` と設定は完成済みで、残るのは時間に基づく自動発火と `auto-setting-playlists-changed` イベント発行のみ（現在は INF0018 プレースホルダ文言）。

## 2. アプローチ（採用した進め方）

- **A: Phase 6 を1計画で全部** — 境界は設計書通りだが、危険操作（シャットダウン/プロセス起動）と新規依存（notify）が検証計画全体に絡む。
- **B（採用）: 3小フェーズに分割** — 6a=セッション連携（本設計）、6b=後処理＋フック（フェイク seam 前提）、6c=フォルダ監視。各々独立計画・push 可能で、危険な OS 操作を後段に分離できる。
- **C: 安全基盤先行** — 実行 seam の基盤だけを先に作る。6a の3系統は seam を必要としないため過剰投資になる。

## 3. 範囲

### 3.1 含めるもの（Phase 6a）

1. **タスクバー進捗（Rust 駆動）**: `TauriUploadEventSink` / セッション sink が `UploadStatsUpdated` で `Normal`＋進捗率、`session-started` で `Normal@0`、`session-finished` でリセット、を `ITaskbarList3` 経由（Tauri `Window::set_progress_bar`）で設定する。JS 側 capability は不要（Rust 側呼び出しは capability 非ゲート）。進捗率は clamp して 0..100 の整数化する（NaN ガードは統計側で完了済み）。
2. **スリープ抑止の配線**: 専用スレッド所有者（`SleepInhibitionHandle`）が `ExecutionStateGuard` を同一スレッドで acquire し、セッション終了時に同スレッドで release する。取得失敗時は戻り値を確認して tracer に記録する（C# parity: 失敗してもアップロードは続行）。
3. **自動プレイリストタイマー**: setup 起動のスケジューラタスク。12時間間隔、起動時は `last_auto_add_to_playlist` からの残り時間で計算（期限超過なら即時実行）、トグル変更（`update_settings` 経由）と手動実行完了で再計算、`auto-setting-playlists-changed` イベント（running/next/最終結果）を発行。DTO に `running: bool` を追加し、フロントのプレースホルダハンドラを実ハンドラに更新する。

### 3.2 含めないもの（明示的な非目標）

- 後処理アクション実行（None 以外の実働）と自動化フック実行 — **Phase 6b**。ただしタスクバーは 6b の FlashTaskbar（`Paused@100`＋10秒テイル）が再利用できる API 形で用意するに留め、6a では発行しない。
- フォルダ監視 — **Phase 6c**。
- `powercfg /requests` による OS レベルの実証 — 昇格シェルが必要な手動ゲートとしてレポートに記録するのみ（Phase 0 スパイクからの残件。自動化しない）。

## 4. 設計決定

### 4.1 タスクバー進捗

- **Rust 駆動**を採用する（JS 駆動に対する決定根拠: WebView リロードでも進捗が残る、capability 変更が不要、session-finished の即時リセットと 6b の Paused テイルをサーバ側で一貫制御できる）。
- 状態写像は C# に倣う: アップロード中 `Normal`（進捗率は統計スナップショットのクランプ値）、それ以外はリセット。リセット先は C# の `Normal@0`（空バー表示）ではなく Tauri の `None`（バー非表示）を選ぶ（空バーを常駐させない方が Windows の慣習に合う。意図的逸脱として明記）。
- `Indeterminate` / `Error` は使わない（C# も発行しない）。
- 設定操作は best-effort とし、失敗してもセッションを失敗させない（tracer 記録のみ。sink の panic 隔離方針と一貫）。
- リセットは sink メソッド直書きでなく、セッション spawn にスコープした RAII ガードの drop で行う（`run_upload_session_with` の panic 経路でも確実に `None` へ戻す。ガード内では失敗を無視する）。通常経路の到達確認は sink 側の進捗設定で行い、reset の責務はガードに一本化する。

### 4.2 スリープ抑止

- `SetThreadExecutionState` はスレッド親和性があるため、`!Send` なガードをそのままセッションタスクに持たせられない。専用 `std::thread` が acquire し、終了シグナル（channel/condvar）までブロックして同スレッドで drop する所有者を作り、`start_uploads` の spawn 内で起動し、`run_upload_session_with` の全経路（Ok/Err/panic-unwind）で確実に停止させる（RAII: ハンドルの drop でシグナル＋join）。
- `acquire()` の戻り値（0=失敗）を確認し、失敗時は tracer に記録する（C# parity）。ガードのフラグは既存の `ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED` をそのまま使う。
- テストでは実 OS 呼び出し自体は既存ガードテストがカバー済みのため、所有者のテストはスレッドライフサイクル（起動→取得中→停止→スレッド終了・ハングなし）のみに絞る。過去の Phase 0 検証と同じく、実際のスリープ抑止効果の OS レベル実証は昇格シェルでの手動ゲートとして残す。

### 4.3 自動プレイリストタイマー

- 間隔は C# 通り固定12時間（設定項目にしない）。
- スケジューラは setup 後に spawn され、`AppState` の `Notify`（トグル変更・手動実行完了で signal）＋ `CancellationToken`（終了時）で駆動される。残り時間の計算は純粋関数 `next_auto_set_run_at(last_stamp, now, enabled) -> Option<NaiveDateTime>` として切り出し、単体テストで固定する（期限切れ即時実行・残り時間・無効時は None）。
- 発火時は既存 `run_auto_set_playlists_with_endpoints` の内部実行関数を再利用する（`AutoSetRunGuard` による競合排除はそのまま）。競合・失敗時の再スケジュール規約は次のとおり固定する（密な再発火ループを防ぐ）:
  - **claim 失敗時**（手動実行中など）: スケジューラは完了 Notify を待ってから、新しいスタンプで再計算する（即時再計算で過去期限を再発火させない）。
  - **実行がスタンプ前に Err**（設定保存失敗など）: 試行終了時刻＋12時間で再スケジュールする（C# は例外時に再武装しないが、本設計では意図的に再試行可能にする逸脱として明記。スタンプは書かない）。
- イベント発行（C# の publish 文言に倣う）: 開始時 `(success=true, running=true, "Auto setting playlists is running...")`、実行完了時 `(success=実行成否, running=false, ジョイン済み INF/ERR メッセージ)`、再スケジュール時 `(success=true, running=false, "Next auto setting playlists: {日時}.")`。DTO は Rust `dto.rs` に `AutoSettingPlaylistsChangedView { success: bool, running: bool, message: String }` を新設し `types.ts` にミラー、`App.tsx` のプレースホルダハンドラを実行中フラグへ実接続する（`success` は色分け用で実行中とは別物、という従来コメントの注意を実装に反映）。
- 既存 INF0018 プレースホルダ文言（「タイマーは後のフェーズ」）は実スケジュール時刻表示に置き換える（無効時は C# の INF0019 相当の無効文言。C# の該当コードから転写）。
- トグル変更の検知は `update_settings_impl` の成功パスで行う（実際に値が変わった場合のみ signal）。手動実行コマンドの成功完了時も signal し、スケジューラが新しいスタンプから再計算する（手動→タイマーの二重実行を防ぐ）。
- **イベント発行は共有内部実行関数の内側**で行う（エミッタを引数で渡す。claim 成功後に開始イベント、手動実行でも発行する — C# は両トリガとも同一関数内で publish するため parity）。ラッパー側で発行すると claim 失敗時の点滅が起きるため採用しない。既存 wiremock テストは no-op エミッタを渡す。
- **起動時の未登録イベント欠落対策**: スケジューラが setup 直後に発行したイベントはフロントのリスナー登録前に落ちるため、`get_initial_state` の応答に `auto_set_timer: AutoSetTimerView { enabled, running, next_run_at: Option<String>, message }` を追加し（設定＋実行中フラグから純粋に導出）、フロントは初期表示をここからシードする。DTO は §4.3 のイベント DTO とは別形（シード専用）として `dto.rs`/`types.ts` にミラーする。

### 4.4 終了処理

- 既存の `CloseRequested` フローに、タイマーキャンセルを追加する（順序: タイマー停止→既存の保存フラッシュ）。スリープ抑止の所有者はセッションスコープのため、終了時はセッションタスク側の RAII 回収に委ねる（アプリ終了でスレッドごと消えるため追加処理は不要）。

## 5. 制約（Phase 1–5a から継承）

- `unsafe` は `os_windows.rs` に限定する（リポジトリ規約どおり唯一の unsafe サイト）。
- 新規依存は導入しない（tokio time・tokio-util は既存）。capability は変更しない（Rust 駆動タスクバーのため）。
- Rust 検証は GNU+MinGW 手順のみ。スリープ抑止の OS 実効確認（昇格 `powercfg /requests`）は自動化せず手動ゲートとして記録する。
- タイマーの時刻計算は壁時計 `NaiveDateTime`（プロジェクト規約）。

## 6. タスク分解の目安（計画への入力）

1. **タスクバー進捗**：sink への `set_progress_bar` 配線＋クランプ/リセットの純粋テスト（状態写像）＋手動確認。
2. **スリープ抑止所有者**：`SleepInhibitionHandle`（専用スレッド＋戻り値確認＋tracer）＋セッション spawn への組み込み＋ライフサイクルテスト。
3. **タイマー基盤**：`next_auto_set_run_at` 純粋関数＋DTO/イベント＋スケジューラタスク＋トグル/手動実行シグナル＋フロントハンドラ実接続。
4. **終了処理とレポート**：CloseRequested へのタイマーキャンセル組み込み、昇格 `powercfg` 手順の記録、`PHASE6A_REPORT.md`。

## 7. リスク

- セッションタスクの panic 経路でスリープ所有者の join がブロックされると終了が固まる。所有者はシグナル受信で即座に drop する設計とし、join には触れない（drop でスレッドを detach 的に扱うか、join しても即応答する設計に固定する）。
- タイマーの即時実行が setup 直後に走ると、起動直後の重い処理（reserialize 等）と競合する。spawn はブロッキングしない形にし、実行自体はバックグラウンドにする。
- 手動実行とタイマーの競合は既存 `AutoSetRunGuard` が防ぐが、タイマー側が負けた場合の再スケジュール計算をテストで固定する。

## 8. 残る判断（計画時に確定させる小さな点）

なし（builder-check の指摘4件は §4.1/§4.3 に反映済み: リセットの RAII 化、claim 失敗・Err 時の再スケジュール規約、発行位置と手動実行も発行、起動時シーディング。スリープ所有者の channel/condvar 選択とタイマーの「次回予定」発行タイミングの細部は実装裁量に含める）。
