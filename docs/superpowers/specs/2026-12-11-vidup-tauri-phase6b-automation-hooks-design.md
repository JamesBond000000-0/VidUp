# VidUp Tauri Phase 6b 設計 — 自動化フック（execute-after）

日付: 2026-12-11
位置づけ: Phase 6 分割（6a セッション連携 → **6b 自動化フック** → 後処理アクション → フォルダ監視）の第2弾。後処理アクション（PostUploadAction 実行）とフォルダ監視はそれぞれ次計画とし、本設計の範囲外。

## 1. 意図と現状

テンプレートの自動化設定（`AutomationSettings`）には3つの実行後フックパスがある: アップロード完了ごと（each）、テンプレート完了ごと（template）、セッション全完了後（all）。C# では `UploadRibbonViewModel` がセッション終了済みアップロードを追跡し、JSON ペイロードファイル（`automationinfo_uploadfinished_{mid}_{timestamp}_{guid8}.json`）を書き出して、設定された実行ファイルをそのパスを引数に起動する（fire-and-forget、実行間隔は `automation_delay_in_seconds` で最小間隔を制御）。

Tauri 側は受け口がすべて揃っている（ドメインフィールド、DTO、ペイロード書き込み `ContentStore::write_upload_result`、テンプレート編集画面でのパス設定）にもかかわらず、実行系が一切無い。本フェーズはこの実行系を、プロセス起動をフェイク seam の背後に隔離して実装する。

## 2. アプローチ（採用した進め方）

- **A: 6b を1計画（フック＋後処理アクション）** — 危険な OS 操作（シャットダウン等）とフックの検証が絡み合う。
- **B（採用）: フック先行で独立計画化** — ペイロード生成とプロセス起動（記録専用のフェイクで検証可能）を先に閉じ、後処理アクション（電源操作・ポストポーン）は次計画で扱う。
- **C: 後処理アクション先行** — フックより先に電源系フックを入れることになり、安全でない順序。

## 3. 範囲

### 3.1 含めるもの

1. **実行基盤**（新規モジュール `automation.rs`）: スポーン seam trait（本番は `std::process::Command`、テストは記録フェイク）、単一飛行＋最小間隔制御、ペイロードファイル書き出し（既存 `write_upload_result`）、起動時クリーンアップ。
2. **フック発火**: each（アップロードごと）／template（テンプレートの全アップロードが ReadyForUpload でなくなった時点）／all（セッション終了時、重複パス除去）＋セッション中断時の template フック（abort-path）。
3. **配線**: 装飾 sink（アップロードイベントの傍受＋セッション終了済みリスト保持）＋セッション終了コールバック（claim 保持中に最終フック）、`AppState` への実行器保持、setup での構築と起動時クリーンアップ。

### 3.2 含めないもの

- PostUploadAction の実行（ポストポーン含む）— 次計画。セッション終了時の順序だけ C# に倣い、フックは session-finished イベント発行の後に行う。
- フォルダ監視 — 次々計画。
- フック実行の結果待ち・出力取得（C# も fire-and-forget。同期実行にしない）。
- frontend の変更（自動化設定の編集 UI は Phase 4 で完成済み）。

## 4. 設計決定

### 4.1 実行器（`AutomationExecutor`）

- `ProcessSpawner` trait（`spawn(exe, arg, cwd) -> Result<(), String>`）の背後に隔離する。本番実装は `std::process::Command::new(exe).current_dir(cwd).arg(json_path).spawn()` とし、**決して待合（wait）しない**。引数は単一引数として渡す（C# の無引用連結に対する意図的な安全化として明記。スペースを含むパスでも正しく動く）。
- 実行は単一飛行（直列化ミューテックス）＋最小間隔（設定 `automation_delay_in_seconds` を実行時にライブ読み。0 以下は即時）で制御する。間隔待ちはミューテックス保持下で行い、前回起動直前からの経過で残り時間を待つ（C# `serializeandExecute` と同型）。`last_execution` は初回は無効（待たない）。
- ペイロードファイル名は C# と同型 `automationinfo_uploadfinished_{mid}_{yyyy-MM-dd_HH-mm-ss-fff}_{guid8}.json`（mid は `each`/`template`/`all`、guid8 の導出式は C# を転写）。書き出しは既存 `ContentStore::write_upload_result`（単一コンポーネント検証・アトミック書き込み）を使う。cwd は実行ファイルの親フォルダ、取得できなければ保存フォルダ（C# parity）。
- 失敗（空白パス、書き込み失敗、スポーン失敗）は tracer 記録のみで、セッションやアップロードには決して伝播させない。空白パスは呼び出し側でゲートする（実行器も防御的に無操作）。
- 実行は同期コア（`execute(...)`）とし、発火側はスレッドスポーンで非同期化する（§4.2）。テストは同期コアを直接検証する（フェイクスポーナーで起動記録をアサート。実プロセスは起動しない）。

### 4.2 発火配線

- **each / template（通常）**: `UploadEventSink` の装飾（decorator）が `UploadFinished` を傍受し、ストアのスナップショットから当該アップロードの確定ステータス・ファイルパス・テンプレートを取得する（Rust ランナーは送信前にターミナルステータスをコミットしてから emit するため、スナップショットで最終状態が読める）。傍受した記録はセッション終了済みリストに追記し（`session-started` でクリア）、その場で:
  - each: テンプレートの `enable_automation` かつ `execute_after_each_path` 非空白なら、そのアップロード1件のペイロードで発火。
  - template: 同じテンプレートの全アップロードが `ReadyForUpload` でなくなった時点で、セッション終了済みリストから同テンプレート分を集めて発火（`templateName` 付き）。判定は全テンプレートアップロードに対して行う（セッション分のみではない。Paused/Failed も「完了」に数える C# 述語の再現）。
  - 発火は専用スレッドへ投げて間隔待ちがランナー（emit 元）を塞がないようにする（C# の `Task.Run` 相当。sink の panic 隔離方針とも一貫）。
- **最終フック（all / abort-template）**: `run_upload_session_with` が session-finished を発行した直後（**セッション claim 保持中**）に、注入されたセッション終了コールバックから発火する。ゲートは C# と同じく `result != NothingDone && !upload_stopped`。all は実行ファイルパスの重複を除去し、abort-template は「セッション終了済みがあるが ReadyForUpload が残るテンプレート」に対して終了済み分で発火する。claim を保持中に置くことで、新セッションの開始とフックの一覧走査が競合しない（spawn クロージャ側に置くと claim 解放後の競合窓ができる）。
- ペイロードのステータス文字列は `UplStatus` の列挙名（PascalCase）をそのまま使い（C# `ToString()` parity）、キーは保存パスそのもの（絶対パス）とする。`templateName` は template フックのみ設定し（null はフィールド自体を省略）、each/all では設定しない。
- **セッション終了済みリストのレコードは傍受時に全値キャプチャする**: `{ guid, file_path, status_name, template_guid, template_name, enable_automation, execute_after_each_path, execute_after_template_path, execute_after_all_path }` を `UploadFinished` 傍受時点のスナップショットから記録し、最終フック（all/abort-template）のペイロードもこのキャプチャ値を正とする。根拠: C# は生存参照を持つため削除されたアップロードも最終ペイロードに含まれ得る（キャプチャはそれに最も近い）。意図的差異として明記する2点: (a) 終了後に編集されたアップロードの変更は反映されない（C# はライブ参照のため反映され得る）、(b) 傍受時点でスナップショットに存在しないアップロード（セッション中の削除等）は記録自体ができないため最終ペイロードから欠落する。判定条件（template の残 Ready 確認など）はセッション終了時の新鮮なスナップショットで評価するが、ペイロード値はキャプチャを正とする。

### 4.3 起動時クリーンアップとライフサイクル

- setup でデータディレクトリ内の `automationinfo_uploadfinished_*.json` を削除する（C# `deleteAutomationInfoFiles` parity。失敗は best-effort で起動を止めない）。
- 実行器の状態（単一飛行ミューテックス＋最終実行時刻）は `AppState` の `Arc<AutomationExecutor>` として保持する。終了時の特別な後処理は不要（fire-and-forget の子プロセスは OS 側で完結する。C# も待たない）。

## 5. 制約（Phase 1–6atests から継承）

- プロセス起動は seam の背後に隔離し、自動テストでは必ずフェイクを使う。実プロセスでのスモークは一時ディレクトリの無害なマーカー書き込みスクリプトに限る。
- `unsafe` の追加なし。新規依存なし（std のみで完結する）。
- Rust 検証は GNU+MinGW 手順のみ。runner エンジン（`youtube/queue.rs`）は変更しない（フックはコマンド層の観測に閉じる）。

## 6. タスク分解の目安（計画への入力）

1. **実行基盤**：`automation.rs`（スポーン seam＋本番実装、単一飛行＋間隔、ペイロード書き出し＋ファイル名）＋フェイクスポーナーでの単体テスト。
2. **発火配線**：装飾 sink（each/template・セッションリスト）＋セッション終了コールバック（all/abort-template）＋`AppState`/setup 配線＋起動時クリーンアップ＋条件テスト。
3. **検証とレポート**：マーカースクリプトでの実機確認（ペイロード生成と起動・間隔）、`PHASE6B_REPORT.md`。

## 7. リスク

- sink からのスナップショット取得が emit 中にストアのロックと競合しない配置にすること（graph_snapshot はクローン取得のため短時間で済むが、毎回の完了時にある点に注意）。
- 間隔待ちを専用スレッドでブロックすると、アプリ終了時にそのスレッドが残る。終了はプロセス終了に委ねる（C# も同様）が、テストでは join 可能な形に保つ。
- ペイロードの `uploadedFiles` のキー順は Rust 側 `BTreeMap` でソート済みになる（C# は挿入順）。JSON オブジェクトとして等価であり、キー順依存の消費者は想定しない（意図的差異として明記）。

## 8. 残る判断（計画時に確定させる小さな点）

- セッション終了コールバックの正確なシグネチャ（結果型と loaded 情報の渡し方）と、既存テスト呼び出し側の追随範囲。
- 起動時クリーンアップの対象範囲（データディレクトリ直下のみか、部分一致の厳密さ）。
- 間隔待ちスレッドの生成方式（フックごとのスレッド生成で足りるか、専用ワーカー常駐にするかは最終フックが claim 内で同期実行される設計との兼ね合い）。
