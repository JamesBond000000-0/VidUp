# VidUp Tauri Phase 5a 残ダイアログ Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Phase 4 のプレースホルダ／簡易版ダイアログを C# parity の完成形に仕上げる: CopyTemplate 改名ダイアログ、Schedule Overview カレンダーダイアログ（Rust サーバ計算）、finished-uploads ダイアログ、および NewTemplate/取り込み/NewAccount の parity 磨き。PublishAtSchedule エディタ本体は Phase 5b に分離する。

**Architecture:** コマンド層は既存パターン（`*_impl`＋薄いラッパー、DTO は `dto.rs`、secret は frontend に渡さない）を踏襲し、`copy_template` へ名前パラメータ、`get_schedule_overview` を新規追加する。Schedule Overview の月投影は Rust の `Schedule::get_next_date_time`（Phase 1 ポート済み）を正としてサーバが計算し、frontend は DTO の描画のみを行う（TS へのエンジン複製なし）。ダイアログは既存 `ConfirmDialog`（native `<dialog>`）の流儀と focus 規約に従う。

**Tech Stack:** Rust (Tauri v2 コマンド層) / React 19 + TypeScript + Vite / C# 原典（VidUp.UI・VidUp.Business・VidUp.Test）

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase5a-dialogs-design.md`（本計画の authority。全体の親設計は `docs/superpowers/specs/2026-12-10-vidup-tauri-port-design.md` §8 Phase 5）

## Global Constraints

- 既存 .NET コードは変更しない。Phase 1–4 の Rust API は原則そのまま消費し、変更は本計画が明示する箇所（`copy_template` 名前パラメータ、`get_schedule_overview` 新設）のみ。
- Secret は frontend に渡さない（refresh token / client_secret / resumable_session_uri を DTO・イベント・ログに含めない）。
- 保存契機の表（Phase 4 Global Constraints）は不変。ダイアログ操作は受け付け先コマンドの既存セマンティクスに従う（`copy_template` は即時 template list 保存、`get_schedule_overview` は読み取り専用で保存なし）。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`: PATH 先頭に winlibs mingw64 bin。`ld.exe` が欠ければ `winlibs-restore` 側を使う。`RUSTFLAGS="-C link-args=-Wl,--exclude-all-symbols"` はシェル限定でコミットしない）。MSVC リンカ／.NET SDK はこの機械に無い。
- frontend タスクは better-* スキル群（better-ui / better-colors / better-typography / better-layout / better-accessibility / better-motion / better-writing）を load して適用する。upskill / viewport-audit は使わない。
- 新しい frontend テスト基盤は導入しない（Phase 4 の決定を継承）。検証は `npm run build`（tsc strict）＋純粋ロジックの `logic.ts` node 実行アサーション（既存流儀）＋境界付き手動起動チェック。
- 範囲外（Phase 5a に混ぜない）: PublishAtSchedule エディタ本体（Phase 5b）、YouTube 上へのプレイリスト作成（C# 前例なしの新規機能）、Phase 6 OS 連携、台帳 CARRY の backend ギャップ（Account reset enum、thumbnail_exists 等）。

## Review Focus

1. **月境界のスケジュール投影**: 月の初日・末日ちょうどのエントリ、SpecificDate が当月外のテンプレート、開始日が当月後のテンプレートが、欠落も重複もなく正しく現れること（Task 2 のテストで固定）。
2. **同名コピー**: 既存テンプレートと同名でコピーしても成功し（C# に一意性制約なし）、2件が並ぶこと（Task 1 のテストで固定）。
3. **取り込みのエラー時表示**: クォータエラーで部分結果が返った場合も、エラーメッセージと一覧（部分結果）が両方見え、0件選択で ACCEPT しても無操作で閉じること（Task 5 の手動確認で固定）。
4. **色の決定性**: スケジュールテンプレートが22件を超えても、同一テンプレートの色が再表示のたびに変わらず、凡例とチップが一致すること（Task 2 のテストで固定）。
5. **画像衝突ヒントの誤検知/見逃し**: 同一 basename が別テンプレートの画像として存在する場合にヒントが出て、受け入れ時にリネーム済みパスが表示されること（Task 5 で確認）。

## File Structure

Rust:
- `tauri-app/src-tauri/src/commands.rs` — `copy_template` 名前パラメータ化、`get_schedule_overview_impl`＋コマンド、スケジュール投影ヘルパとパレット。
- `tauri-app/src-tauri/src/dto.rs` — `ScheduleOverviewView`／`ScheduleWeekView`／`ScheduleDayView`／`ScheduleEntryView`／`ScheduleLegendView`。
- `tauri-app/src-tauri/src/lib.rs` — `get_schedule_overview` の handler 登録のみ。

Frontend:
- `tauri-app/src/api.ts` — `copyTemplate(guid, name?)` 更新、`getScheduleOverview(accountFilter?)` 追加。
- `tauri-app/src/types.ts` — Schedule Overview DTO 型のミラー追加。
- `tauri-app/src/components/CopyTemplateDialog.tsx` / `ScheduleOverviewDialog.tsx` / `FinishedUploadsDialog.tsx` — 新規ダイアログ（`ConfirmDialog` の枠と focus 規約に従う）。
- `tauri-app/src/components/Ribbon.tsx` — Schedule Overview ボタンの有効化。
- `tauri-app/src/screens/TemplateScreen.tsx` — kebab コピー/finished の配線、NewTemplate ダイアログ parity 磨き。
- `tauri-app/src/screens/PlaylistScreen.tsx` — 取り込みダイアログ parity 磨き。
- `tauri-app/src/screens/SettingsScreen.tsx` — NewAccount 作成後の選択追随。
- `tauri-app/src/logic.ts` — 必要になる純粋ヘルパ（取り込みの除外/検索フィルタ等、既存の流儀で）。

---

### Task 1: CopyTemplate 改名（Rust 名前パラメータ＋ダイアログ）

**Files:**
- Modify: `tauri-app/src-tauri/src/commands.rs`（`copy_template_impl`／`copy_template` ラッパー、そのテスト）
- Modify: `tauri-app/src/api.ts`、`tauri-app/src/types.ts`（必要なら）
- Create: `tauri-app/src/components/CopyTemplateDialog.tsx`
- Modify: `tauri-app/src/screens/TemplateScreen.tsx`（kebab コピー配線）

**Interfaces:**
- Produces（Rust）: `copy_template(guid: Uuid, name: Option<String>) -> Result<TemplateView, String>`。`name` 省略/`None` は現行命名 `Copy of {元の名前}`。指定時は trim して空白ならエラー（`create_template` と同規則）。コピー対象フィールド・画像コピー・即時保存（template list）は現行 `copy_template_impl` のまま。
- Produces（TS）: `copyTemplate(guid, name?)` シグネチャ維持しつつ前方互換（第2引数省略可）。

- [ ] **Step 1: Write failing tests** — temp ストアで: (a) 名前省略→`Copy of {name}`、(b) 名前指定→その名前、(c) 空白のみ→エラーかつグラフ不変、(d) 既存テンプレートと同名でも成功し2件存在する、(e) schedule/automation のクローンと画像コピーが現行通り（既存コピーテストの維持）。
- [ ] **Step 2: Run to verify failure.** GNU 手順で対象テストを実行し、シグネチャ不一致/失敗を確認する。
- [ ] **Step 3: Implement** — `copy_template_impl` の名前解決（指定→trim検証、省略→`Copy of …`）のみを変更し、コピー本体は不変。ラッパーと `generate_handler!` は型変更に追随。TS は `api.ts` の `copyTemplate` に第2引数を追加し `types.ts` は変更不要（`TemplateView` は既存）。
- [ ] **Step 4: Run to verify pass.** cargo test（対象＋全体）green。
- [ ] **Step 5: Implement dialog** — `CopyTemplateDialog`: 初期値 `Copy of {元の名前}`、trim 空白で ACCEPT 無効（C# `FormValid` 相当）、Escape/Cancel で無操作、ACCEPT で `copyTemplate(guid, 入力名)`→返却 DTO で一覧更新＋選択追随（既存の流儀）。kebab「copy」は即コピーからこのダイアログ経由に置換する。
- [ ] **Step 6: `npm run build` green**。手動起動チェック（コピー→改名→一覧に現れること）を境界付きで実施し記録する。
- [ ] **Step 7: Commit** — `feat(tauri): add named copy-template dialog`

### Task 2: Schedule Overview バックエンド（投影コマンド＋DTO）

**Files:**
- Modify: `tauri-app/src-tauri/src/dto.rs`（Overview DTO 群を追加）
- Modify: `tauri-app/src-tauri/src/commands.rs`（`get_schedule_overview_impl`＋ラッパー＋投影ヘルパ＋パレット定数＋テスト）
- Modify: `tauri-app/src-tauri/src/lib.rs`（handler 登録）

**Interfaces:**
- Produces（Rust）: `get_schedule_overview(account_filter: Option<Uuid>) -> ScheduleOverviewView`
  - `ScheduleOverviewView { month_label: String, weeks: Vec<ScheduleWeekView>, legend: Vec<ScheduleLegendView> }`
  - `ScheduleWeekView { days: Vec<ScheduleDayView> }`（常に7要素、月曜始まり）
  - `ScheduleDayView { day: Option<i32>, entries: Vec<ScheduleEntryView> }`（`None`＝前月/次月のダミーセル）
  - `ScheduleEntryView { time: String /* "hh:mm" */, template_name: String, color: String /* "#RRGGBB" */ }`
  - `ScheduleLegendView { template_name: String, color: String }`（当月にイベント≥1件のテンプレートのみ、パレット割当順）
  - `month_label` は対象月（呼び出し時点の年月）の `"MMMM yyyy"` 英字表記（chrono `"%B %Y"`）。対象月はサーバの「今」で固定し、月送りは提供しない。
  - 対象テンプレート: `use_publish_at_schedule == true && publish_at_schedule.is_some()`、かつ `account_filter` 指定時はそのアカウントのテンプレートのみ。反復は `get_next_date_time(prev, true, now)` を月開始−1分から当月末まで（C# `DisplayScheduleControlViewModel` の ctor と同型）。
  - 色: C# の固定22色パレット（`DisplayScheduleControlViewModel.cs` の RGB 定数をそのまま転写）を、対象テンプレートの反復順に割り当てる。22色超過分は決定的生成（テンプレート GUID からの導出。同じ GUID は常に同じ色。再現可能な式をコードに書き、テストで固定する）— C# のランダム RGB からの意図的逸脱としてコードコメントとレポートに明記。

- [ ] **Step 1: Write failing tests** — (a) SpecificDate が当月内→その日1件のみ・時刻 `hh:mm`、当月外→0件、(b) Daily が月内に複数立ち、月境界（初日/末日）のエントリが欠落・重複しない、(c) `use_publish_at_schedule=false` および schedule 無しは除外、(d) `account_filter` 指定で他アカウントが除外される、(e) 週の形（月曜始まり7要素、ダミーセル `day: None`、当月領の day 値）、(f) 凡例はイベント有りテンプレートのみ・チップ色と一致、(g) 22件超で決定性（同一 GUID を2回投影しても同じ色）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — DTO 群と投影ヘルパ。月開始計算は chrono の NaiveDate ベース（プロジェクト規約: NaiveDateTime wall-clock）。パレット定数は C# ソースから転写し出典コメントを付ける。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): add schedule overview projection command`

### Task 3: Schedule Overview ダイアログ（frontend）

**Files:**
- Create: `tauri-app/src/components/ScheduleOverviewDialog.tsx`
- Modify: `tauri-app/src/api.ts`、`tauri-app/src/types.ts`（DTO 型と `getScheduleOverview(accountFilter?)` ラッパー）
- Modify: `tauri-app/src/components/Ribbon.tsx`（Schedule Overview ボタン有効化）
- Modify: `tauri-app/src/App.tsx`（ダイアログの開閉状態とフィルタ共有の配線）

**Interfaces:**
- Consumes: Task 2 の `ScheduleOverviewView`（TS ミラー型は同名で snake_case フィールド）。
- Produces: Templates リボンの Schedule Overview ボタンから開くダイアログ。月ラベル見出し、月曜始まりカレンダー（ダミーセルは `-`、空の日も `-` チップ、エントリは時刻順チップ＋色が DTO の `color`）、右/下の凡例。閉じるは CLOSE ボタン（C# と同型、結果無し）。ステータスバーのアカウントフィルタを `account_filter` に渡す（All のときは `null`）。

- [ ] **Step 1: Implement** — DTO 型ミラーと API ラッパー（wire 名・snake_case を Task 2 と一致させる）。ダイアログは native `<dialog>` 基盤（ConfirmDialog の focus 規約）と既存スタイル token に従う。カレンダーの週/日グリッド構築が DTO パススルー以上の変換を要する場合は `logic.ts` の純粋関数に切り出し、node 実行アサーションで検証する（新規テスト基盤は導入しない）。
- [ ] **Step 2: `npm run build` green。**
- [ ] **Step 3: 手動起動チェック**（スケジュールのテンプレートを当月分用意し、ダイアログ表示・凡例・色の一致・フィルタ切替を確認。記録する。データは一時 suffix ディレクトリのみ）。
- [ ] **Step 4: Commit** — `feat(tauri): add schedule overview calendar dialog`

### Task 4: Finished-uploads ダイアログ（frontend のみ）

**Files:**
- Create: `tauri-app/src/components/FinishedUploadsDialog.tsx`
- Modify: `tauri-app/src/screens/TemplateScreen.tsx`（kebab の finished がプレースホルダから本ダイアログへ）

**Interfaces:**
- Consumes: 既存 `getTemplateFinishedUploads(guid)`（`{video_id, title, exists_on_youtube}`）。

- [ ] **Step 1: Implement** — C# `showFinishedUploads` 相当: 行テキスト `"{video_id} | {title} | {True|False}"`（`video_id` 無しは `-`）の羅列ダイアログ。取得失敗はエラー表示（成功を装わない）。閉じるは CLOSE のみ。
- [ ] **Step 2: `npm run build` green。** 手動確認（テンプレートに Finished アップロードがある状態で表示）し記録する。
- [ ] **Step 3: Commit** — `feat(tauri): add finished uploads dialog`

### Task 5: Parity 磨き（NewTemplate / 取り込み / NewAccount）

**Files:**
- Modify: `tauri-app/src/screens/TemplateScreen.tsx`（NewTemplate ダイアログ）
- Modify: `tauri-app/src/screens/PlaylistScreen.tsx`（取り込みダイアログ）
- Modify: `tauri-app/src/screens/SettingsScreen.tsx` / `tauri-app/src/App.tsx`（NewAccount 選択追随）
- Modify（必要なら）: `tauri-app/src/logic.ts`

**Interfaces:**
- NewTemplate: 画像衝突ヒント（選択画像の basename が既存テンプレートの `image_file_path` のいずれかと一致する場合に「template images フォルダでリネームされます」趣旨のヒントを表示。filesystem の直接判定は行わない）、モード切替時に非アクティブ側の値を保持して DTO へ渡す（現行の null 化を廃止）、サイズヒント 618×50 に修正。
- 取り込み: 除外対象を「選択中アカウントの登録済み」から「全アカウントの登録済み ID」へ。検索は trim しない（文字列そのままの contains）。チェック0件でも ACCEPT 可（閉じるのみ、エラー表示なし）。
- NewAccount: 作成後、設定画面の選択アカウントを新規アカウントへ追随させる（アカウントフィルタは変更しない）。現行実装が既に追随している場合はその確認のみで完了とする。

- [ ] **Step 1: Implement** — 上記3系統を1タスクでまとめて適用する（いずれも表示/状態の小修正であり、相互依存はない）。
- [ ] **Step 2: `npm run build` green。** 手動起動チェック（各項目の表示/挙動を1つずつ確認し記録）。
- [ ] **Step 3: Commit** — `feat(tauri): align new-item dialogs with C# parity details`

### Task 6: Phase 5a レポートと残件集約

**Files:**
- Create: `tauri-app/PHASE5A_REPORT.md`

**Interfaces:**
- Produces: Phase 5a の対応表（各ダイアログの完了状態と根拠テスト/手動確認）、検証 totals の再実行記録（cargo 全体＋npm build）、残件集約（Phase 5b スケジュールエディタの範囲、create-on-YouTube は未着手の新規機能であること、台帳 CARRY の継承）。

- [ ] **Step 1: Write the report** — 全ての主張をタスクレポートと実テスト名にトレースする。数値は再実行値のみ記す。
- [ ] **Step 2: Re-run verification** — GNU cargo test 全体＋`npm run build` を実行し結果をレポートに記録する。
- [ ] **Step 3: Commit** — `docs(tauri): record Phase 5a dialog coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 5b PublishAtSchedule エディタ**: `PublishAtScheduleViewModel`（2,716行）の表示変換・検証マトリクスを Rust 純粋関数を正として突き合わせる独立計画。Backend（`TemplatePatch.publish_at_schedule` と schedule DTO）は完成済みで frontend のみが対象。
2. **YouTube 上へのプレイリスト作成**（採用する場合）: C# 前例のない新規機能。service POST・DTO・コマンド・エラーコードの設計から別途決める。
3. **Phase 6 OS 連携**: PostUploadAction 実行、Automation フック、FileSystemWatcher 自動取込、タスクバー進捗、自動プレイリストタイマー。
4. **Phase 7 β / Phase 8 配布**: 実データβテスト、NSIS 配布、NOTICE、CI での .NET ハーネス実行と MSVC 再検証。
