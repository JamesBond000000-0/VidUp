# VidUp Tauri Phase 5a 設計 — 残ダイアログの完成

日付: 2026-12-11
位置づけ: `2026-12-10-vidup-tauri-port-design.md` §8 Phase 5「スケジュールエディタと残ダイアログ」のうち、**ダイアログ群を先行**させ、スケジュールエディタ（PublishAtSchedule）を別計画（Phase 5b）に分離する判断（オーナー選択: 方式C）に基づく設計。実施計画はこの設計から `writing-plans` で起こす。

## 1. 意図と現状（2026-12-11 時点）

Phase 4 で主要画面とコマンド層は完成し、frontend には既に以下が実装済みである（C# ダイアログ調査で確認）:

- NewTemplate ダイアログ（`TemplateScreen.tsx`）+ `create_template` コマンド — フィールド・検証ともほぼ parity
- New YouTube Account ダイアログ（`SettingsScreen.tsx`）+ `create_account` コマンド — parity（選択状態の細部を除く）
- プレイリスト取り込みダイアログ（簡易版）+ `fetch_youtube_playlists` / `add_playlists` — C# `NewPlaylist` は**作成ではなく取り込み**であり、Phase 4 版と実質同機能（差分は parity 細部のみ）

Phase 4 のプレースホルダ／未達は次の通りで、これらが Phase 5a の範囲である:

| 対象 | 現状 | Phase 5a の到達点 |
|---|---|---|
| CopyTemplate | kebab から即コピー、名前はサーバ固定 `Copy of …` | 改名ダイアログ（初期値 `Copy of {name}`、空白検証）を追加。Rust `copy_template` に名前パラメータを追加（省略時は現行命名で後方互換） |
| Schedule Overview（C# `DisplayScheduleControl`） | リボンボタン無効（Phase 5 表記）、ダイアログ無し | Rust `get_schedule_overview` コマンド＋DTO で月間カレンダーをサーバ計算し、ダイアログ表示。リボンボタン有効化 |
| Finished-uploads | kebab から Phase 5 プレースホルダ | `get_template_finished_uploads`（既存）を使った一覧ダイアログ（C# はテキスト行表示） |
| Parity 細部 | NewTemplate：画像衝突ヒント無し・非アクティブ側モードフィールドを null 化・サイズヒント 620×50（C# 618×50）。取り込み：登録除外が選択中アカウントのみ・検索 trim・0件選択をエラー扱い。NewAccount：作成後の設定画面選択が未追随の疑い | C# へ寄せる（下記 §4 の個別決定参照） |

## 2. プローチ（検討した進め方）

- **A: スケジュールエディタ先行** — 最難関を最初に潰すが、残ダイアログの完成が遅延し、エディタの検証基盤（Rust 純粋関数の突き合わせ）が無いまま進む。
- **B: 全てを1つの Phase 5 計画に** — 従来の1フェーズ1計画のパターンだが、エディタ VM は 2,716行・約90の enablement プロパティを抱え、残ダイアログ群とは規模と性格が別物であり、計画が肥大化してレビュー可能性が落ちる。
- **C（採用）: ダイアログ先行＋スケジュールエディタ分離** — 残ダイアログ（小〜中規模の parity 完成）を先に閉じ、その後エディタを Phase 5b として独立計画化する。途中でも使える完全形が保たれ、最難関は専用の検証計画で扱える。

## 3. 範囲

### 3.1 含めるもの（Phase 5a）

1. **CopyTemplate 改名ダイアログ** + Rust `copy_template` 名前パラメータ。
2. **Schedule Overview ダイアログ** + Rust `get_schedule_overview` コマンド/DTO + リボン有効化。
3. **Finished-uploads ダイアログ**（frontend のみ。コマンド既存）。
4. **Parity 磨き**: NewTemplate の画像衝突ヒント・非アクティブ側フィールド保持（C# は両方保持）・618×50 表記、取り込みダイアログの除外スコープ（全アカウント登録済み ID を除外）・検索は trim しない・0件 ACCEPT 許可、NewAccount 作成後の設定選択追随の確認と追随。
5. 上記に伴う `api.ts`/`types.ts` 追加（ラッパー・DTO 型）と、Rust 側の単体テスト（コマンド層の temp ストアテスト、スケジュール投影の純粋テスト）。

### 3.2 含めないもの（明示的な非目標）

- **PublishAtSchedule エディタ本体** — Phase 5b（別設計・別計画）。Phase 5a では現行の基本フィールド編集＋プレースホルダボタンのまま。
- **YouTube 上へのプレイリスト作成（create-on-YouTube）** — C# に前例が無い新規機能。採用するなら Phase 5b 以降でオーナー判断のうえ別設計とする。本設計では parity のみを扱う。
- Phase 6 項目（OS 連携、タイマー、folder watcher 等）、Phase 7/8（配布・CI・MSVC ゲート）。
- Phase 4 台帳の backend ギャップ（Account reset-to-template enum、thumbnail_exists DTO 等）— ダイアログ完成に不要なため本フェーズには混ぜない。最終レビュー triage の CARRY 指定を維持する。

## 4. 設計決定

### 4.1 ダイアログ共通基盤

既存の `ConfirmDialog`（native `<dialog>`、Task 6/9 で focus 管理済み）をベースに、入力フォーム用ダイアログの最小共通部品（見出し・本文スロット・ACCEPT/CANCEL ボタン・検証状態の受け口）を切り出すか、各ダイアログが `ConfirmDialog` の枠を個別に組むかは計画時に決める。いずれにせよ新規ダイアログはすべて native `<dialog>` + 既存 focus 規約（危険操作は Cancel へ初期フォーカス、Escape/Cancel で戻り先へ復帰、inert 背景の扱いは Task 9 の drawer 方式に倣う）に従う。ACCEPT の無効化条件は C# の `FormValid` 相当（空白のみ検証対象）を各ダイアログに持たせる。

### 4.2 CopyTemplate

- Rust: `copy_template_impl` に `name: Option<String>` 相当の入力を追加。省略/`null` は現行命名 `Copy of {name}`、指定時は trim して空白ならエラー（`create_template` と同規則）。既存呼び出し（kebab 即コピー）は移行期間として残さず、ダイアログ経由に一本化する（UI 上の即コピー経路は置換）。
- Frontend: 初期値 `Copy of {元名}`、空白のみ ACCEPT 無効。コピー後の選択追随は既存の DTO 採用＋一覧更新の流儀に従う。

### 4.3 Schedule Overview（サーバ計算）

- Rust: `get_schedule_overview(account_filter)` コマンドを新設。`domain::schedule::Schedule::get_next_date_time(after, ignore_start_date_limitations=true, now)`（Phase 1 ポート済み）を軸に、対象テンプレート（`use_publish_at_schedule && publish_at_schedule.is_some()`、アカウントフィルタ適用）ごとに当月開始−1分から反復して当月分を集める。SpecificDate は1件で停止する既存セマンティクスに従う。
- DTO: 月ラベル、週（月曜始まり、ダミーセル含む）→日 → エントリ `{time "hh:mm", template_name, color}`、凡例（テンプレート名→色）。色は C# の固定22色パレットを「当月にイベント≥1件のテンプレート」へ反復順に割り当てる。22色超過時の C# はランダム RGB（非決定的）だが、Tauri 版では決定的な生成（例: テンプレート GUID のハッシュからの生成）へ置き換え、同一テンプレートの色が開くたびに変わらないようにする。**この一点は C# からの意図的逸脱として計画書とレポートに明記する。**
- Frontend: DTO をそのままカレンダーグリッドへ描く（次日付計算を TS に複製しない。二重実装を避け、Rust を正とする）。空の日は C# 同様 `-` チップ。月送りは C# に無いため設けない（当月固定）。
- 呼び出し元: Templates リボンの Schedule Overview ボタン（現状無効→有効化）。フィルタはステータスバーのアカウントフィルタを共有する（C# の `youtubeAccountForFiltering` 相当）。

### 4.4 Finished-uploads

- C# は `"{VideoId} | {Title} | {Exists}"` のテキスト行を表示する `ConfirmControl`。Tauri 版も同等のテキスト一覧ダイアログとする（整形は行単位テキストを正とし、装飾は最小限）。コマンド・DTO は既存（`video_id/title/exists_on_youtube`）。

### 4.5 Parity 磨きの個別決定

- NewTemplate: 画像選択時に同名ファイルが `TemplateImages` フォルダに既存なら「コピー時にリネームされます」等のヒントを表示（C# converter の条件を frontend で再現。既存判定はファイルシステム直読み不可のため、テンプレート一覧の `image_file_path` basename 突き合わせによる近似で足りるか計画時に判断する）。非アクティブ側モードフィールドは C# 通り値を保持して DTO に渡す。ヒント文は 618×50 に戻す。
- 取り込み: 除外は全アカウントの登録済み ID（C# VM の `existingPlaylistIds`）に合わせる。検索は trim しない。ACCEPT は0件でも閉じる（エラー表示は行わない）。
- NewAccount: 作成後は設定画面の選択アカウントを新規アカウントへ追随させる（フィルタ選択は変えない。C# のメッセージ責務分界に倣う）。現行実装の追随有無を計画時に確認し、不足分のみ直す。

## 5. 制約（Phase 1–4 から継承）

- 既存コマンド層パターン（`*_impl`＋薄いラッパー、DTO は `dto.rs`、secret は frontend に渡さない）。
- 保存契機の表（Phase 4 Global Constraints）を変えない。ダイアログ操作は受け付けたコマンドの保存セマンティクスに従う。
- 検証: Rust は GNU+MinGW 手順（`tauri-app/TOOLCHAIN.md`）、frontend は `npm run build`（tsc strict）＋境界付き手動起動チェック。新しいテスト基盤は導入しない（純粋ロジックは `logic.ts` の既存流儀）。
- UI ルール: 既存 better-* 規約（native `<dialog>`、focus 規約、token、tabular numbers 等）を各ダイアログに適用する。新規の大規模リデザインはしない。

## 6. リスクと順序

- Schedule Overview の DTO 形状が後から変わると画面側に波及するため、DTO は計画の最初のタスクで固定する。
- 色パレット超過時の決定的生成は C# と異なる表示になる可能性がある（意図的逸脱として明記済み）。
- 実施順序の目安: ① `copy_template` 名前パラメータ＋改名ダイアログ、② `get_schedule_overview`＋DTO＋カレンダーダイアログ＋リボン有効化、③ finished-uploads ダイアログ、④ parity 磨き一括、⑤ レポート/検証のまとめ。各タスクは SDD の「実装→レビュー→修正→台帳」で回す。

## 7. 残る判断（計画時に確定させる小さな点）

- 画像衝突ヒントの既存判定方法（basename 突き合わせの近似で足りるか）。
- ダイアログ共通部品の切り出し要否（§4.1）。
- Schedule Overview の色生成アルゴリズム詳細（決定性の担保方法）。
