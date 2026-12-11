# VidUp Tauri Phase 6c 設計 — 後処理アクション（PostUploadAction）実行

日付: 2026-12-12
位置づけ: Phase 6 分割（6a セッション連携 → 6b 自動化フック → **6c 後処理アクション** → フォルダ監視）の第3弾。親設計 `2026-12-10-vidup-tauri-port-design.md` §8 Phase 6。

## 1. 意図と現状

アップロードセッション完了後、ユーザーが選んだ後処理（何もしない／タスクバー通知／VidUp を閉じる／スリープ／休止／シャットダウン）を実行するのが `PostUploadAction` である。ポストポーン（指定プロセスが終了するまで最大5分間隔で待機）付き。C# では `MainWindowViewModel.doPostUploadTasks` が担う。

Tauri 側の受け口は完成している: ステータスバーのアクション選択・ポストポーン・プロセス名（永続化済み）は UI と設定に配線され、タスクバー進捗 API（6a）も用意された。残るのはサーバ側セッション状態と実行系のみである。電源系操作は安全のため、実行はすべて注入可能な seam の背後に置き、自動テストでは必ずフェイクを使う。

## 2. アプローチ（採用した進め方）

- **A: OS 実行を seam に隔離して本実装まで完了**（採用）— `os_windows.rs` に本番実装を置くが、テストは記録フェイクのみ。手動確認は FlashTaskbar と Close 以外の実発火を行わない。
- **B: 実行なしで状態配線のみ** — 中途半端な状態を残すため不採用。
- **C: 外部ツール（shutdown.exe 等）経由** — C# は `ExitWindowsEx` P/Invoke であり、`shutdown.exe` は使わない。parity のため P/Invoke 方式を取る。

## 3. 範囲

### 3.1 含めるもの

1. **サーバ側セッション状態**: `AppState` に後処理アクション選択（既定 `None`）とポストポーンフラグ（既定 C# と同じく…設定読み取り時に確認する。UI 既定値に合わせてミラーする）を保持するコマンド `set_post_upload_action` / `set_postpone_post_upload_action`。後者は false 化時に保留中の後処理をキャンセルする（C# parity）。
2. **実行タスク**: セッション完了後（session-finished 発行後）に、ゲート条件（`action != None && data_sent && !upload_stopped`）を満たせば分離タスクを起動する。ポストポーン待機（5分間隔ポーリング、キャンセル可能）を経て、アクションを再読して実行する。
3. **実行 seam**: `PostUploadOsExecutor` trait（sleep / hibernate / shutdown / process_exists）。本番実装は `os_windows.rs`（`unsafe` は既存の同ファイルに限定。新規 windows feature のみ追加）。テストは記録フェイク。
4. **frontend 配線**: ステータスバーの選択・ポストポーンの変更を新コマンドへ送り、サーバ側の適用値を表示に使う（プロセス名の永続化は既存のまま）。

### 3.2 含めないもの

- フォルダ監視（次計画）、自動化フックの変更（6b 完了済み）。
- 後処理キャンセルのための追加 UI（保留中のキャンセルは C# と同じく「次セッション開始」またはポストポーン OFF で行う。専用ボタンは設けない）。

## 4. 設計決定

### 4.1 トリガーとゲート

- 起点は共有セッション実行の完了直後。保留スロットへの登録は `run_upload_session_with` 内（session-finished 発行直後・**claim ガード解放前**）に行い、その後で分離タスクを起動する。ゲート `action != None && data_sent && !upload_stopped` を満たさない場合は登録も起動もしない。すでに保留タスクがある場合は二重起動しない（C# のロック＋既存 CTS ガード相当。保留スロットを `Mutex<Option<CancellationToken>>` で持ち、占有時は起動しない）。claim 保持中に登録することで、claim が解放されてから新規セッションが割り込む無防備な窓を閉じる。
- 新規セッション開始（`start_uploads` の claim 成功直後）に保留スロットのトークンをキャンセルしてスロットを空ける（C# parity。claim を取れた者だけがキャンセルする順序に固定する）。ポストポーン OFF コマンドもキャンセルする。ON コマンドは何も再開しない（C# parity）。
- **発火直前の再検証**: ポストポーン待機を終えたタスクは、実行器を呼ぶ直前に「トークンがキャンセルされていない」かつ「セッション claim が空いている」を再確認し、どちらかが成立しない場合は実行せず終了する（C# のループ後 `Idle` 再確認相当）。確認と実行の間の残余の競合窓は C# でも存在する同等のものとして受容する。

### 4.2 ポストポーン

- 待機は「プロセスが存在する間、5分 sleep（キャンセル可能）」を繰り返す。プロセス名は設定の `postpone_post_upload_action_process_name` から拡張子を1つ取り除いた名前で照合する（C# `GetFileNameWithoutExtension` parity。ディレクトリは無視し、大文字小文字を区別しない — .NET `GetProcessesByName` と同義）。
- ポーリング間隔はテスト注入可能にする（本番 5分。テストはミリ秒単位に差し替える）。キャンセルされた場合は何も実行せず終了する（10秒テイルも行わない — C# parity）。
- 待ちの間、アクション選択は再読する（ユーザーが待機中に選択を変更したら新しい選択を実行。C# parity）。ポストポーン ON/OFF 自体は待機ループ中には再読しない（C# もループ内では再読しない）。

### 4.3 アクション実行

- `SleepMode` → `SetSuspendState(false, false, false)`、`Hibernate` → `SetSuspendState(true, false, false)`（Powrprof、権限昇格不要）。失敗は tracer 記録のみ。
- `Shutdown` → トークン権限（`SeShutdownPrivilege`）を有効化して `ExitWindowsEx(0x1, 0)`（`EWX_FORCE` 等のフラグは付けない — C# parity）。失敗は tracer 記録のみ（戻り値と最終エラー確認）。
- `Close` → 保存フラッシュ（既存 `flush_pending_saves`）を実行してから `AppHandle::exit(0)`。
- `FlashTaskbar` → タスクバー進捗を `Paused@100` に設定する（C# の `Notification` 状態の写像。6a で決めたとおり注意喚起 API は使わない）。10秒テイル（キャンセル不可）後に `None` へ戻す。テイル終了時のリセットは、設定時点のセッション世代（claim の単調カウンタ）と現在世代が一致する場合のみ行い、新セッションの進捗表示を消さない。
- 10秒テイルは FlashTaskbar 以外のアクションでも C# 通りに行う（状態リセット相当で、実質無操作になる場合は何もしない）。

### 4.4 seam と安全性

- trait はコマンド層（`commands.rs` か新規ピュアモジュール）に置き、本番実装だけが `os_windows.rs` の各関数を呼ぶ。自動テストは記録フェイクを注入し、実 OS 呼び出し（スリープ・シャットダウン・実プロセス起動）は一切行わない。手動確認でも電源系アクションの実発火は行わない（FlashTaskbar と選択状態の往復のみ確認）。
- `windows` クレートの feature は `Win32_Security` / `Win32_System_Threading` / `Win32_UI_WindowsAndMessaging` を追加する（新規依存ではなく同一クレートの feature 追加）。
- プロセス存在確認は ToolHelp スナップショット（`szExeFile` は basename＋拡張子）で、比較は拡張子を1つ除去して大文字小文字非区別で行う。スナップショット取得失敗時は「存在しない」とみなさず tracer 記録のうえ終了扱いにはしない — 待機を継続する側に倒す（誤って即実行しないため）。

## 5. 制約（Phase 6a/b から継承）

- `unsafe` は `os_windows.rs` のみに限定する。新規依存は導入しない（windows feature 追加のみ）。
- Rust 検証は GNU+MinGW 手順のみ。実機での電源系確認は行わない。
- セッション状態（アクション選択・ポストポーン）は設定ファイルへ永続化しない（C# parity。プロセス名のみ既存どおり永続）。

## 6. タスク分解の目安（計画への入力）

1. **実行 seam と OS 本番実装**：trait＋`os_windows.rs` の3関数（suspend / shutdown / process-exists）＋フェイクでの単体テスト。
2. **セッション状態とコマンド**：`AppState` フィールド、2コマンド、frontend 配線（選択・ポストポーンの反映）。
3. **実行タスク**：ゲート・ポストポーンループ・アクション分岐（Close のフラッシュ順序・FlashTaskbar の10秒テイル含む）＋フェイクでの単体テスト。
4. **検証とレポート**：手動確認（選択の往復、FlashTaskbar の表示のみ。電源系は発火させない）、`PHASE6C_REPORT.md`。

## 7. リスク

- `ExitWindowsEx` の権限有効化が失敗する環境（権限不足）ではシャットダウンが黙って起きない。C# は tracer 記録のみで、Tauri 版もそれに倣う（失敗を成功と誤認しない記録を残す）。
- ポストポーン待機中にアプリを閉じた場合、分離タスクはプロセス終了と共に消える（C# も同様）。終了処理への追加は行わない。
- 新規セッション開始と保留タスクの競合は claim とキャンセルスロットで直列化する（6a の claim-failure 規律と同型）。

## 8. 残る判断（計画時に確定させる小さな点）

なし（builder-check の指摘は §4.1 の登録タイミングと発火直前再検証に反映済み。ポストポーン初期値は UI 現行既定に合わせ、Close はフラッシュ→exit、FlashTaskbar テイルのリセットは世代一致時のみ、と確定済み）。
