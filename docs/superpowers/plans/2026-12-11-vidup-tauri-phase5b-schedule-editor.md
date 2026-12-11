# VidUp Tauri Phase 5b PublishAtSchedule Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** C# `PublishAtSchedule` エディタを parity で完成させる: TS ドラフト変換・検証層、Rust サーバ側の構造検証、4頻度セクションのダイアログ UI、既存 queued-save との配線を実装する。

**Architecture:** エディタは `Schedule` のディープクローンをドラフトとして検証しながら編集し（validate-before-mutate、attempt テキストは別保持）、確定は既存 `update_template` の whole-object patch を1回送る。サーバはドメイン構造検証（`Schedule::validate_structure`）で不正な置換を弾く二重防御。自動補完・dormant 保持・検証文言は Rust setter テスト表を正として TS に写し、ゴールデンアサーションで突き合わせる。

**Tech Stack:** Rust (Tauri v2 ドメイン/コマンド層) / React 19 + TypeScript / C# 原典（`PublishAtScheduleViewModel.cs`、`Schedule.cs`）＋ Rust setter テスト表

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase5b-schedule-editor-design.md`（binding。親設計 `2026-12-10-vidup-tauri-port-design.md` §8 Phase 5）

## Global Constraints

- 既存 .NET コードは変更しない。Rust エンジン（`get_next_date_time` 等）は変更しない。Rust 変更は検証関数の新設と `update_template_impl` への組み込みのみ。
- Secret は frontend に渡さない。保存契機の表（Phase 4 Global Constraints）は不変（ダイアログ確定も既存 queued-save の即時 template 保存を通る）。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`。元の winlibs bin に `ld.exe` が無い場合は `winlibs-restore` 側を使う。`RUSTFLAGS` はシェル限定）。
- frontend タスクは better-* スキル群を load して適用する（better-ui / better-colors / better-typography / better-layout / better-accessibility / better-motion / better-writing）。upskill / viewport-audit は使わない。
- 新しいテスト基盤は導入しない。TS 検証は `logic.ts` 純粋関数＋node 実行アサーション（コミットする検証スクリプト）＋tsc strict ビルド＋手動起動チェック。
- エラーメッセージは C# / Rust setter の既存文字列を正とする（新文言は構造検証の「エントリ欠落」ケースのみ許可し、レポートに明記）。表示ラベルは C# のもの（"Specific Date"、"Last-1"、"{Position} {Weekday}" 等）。
- 範囲外: インライン簡易編集の変更（残置）、`startDate` のドメイン setter 副作用の追随（記録済み乖離として残置）、Phase 6 以降の項目、Phase 4/5a 台帳 CARRY の各論（本計画のタスクに明示されたもの以外は触らない）。

## Review Focus

1. **Dormant エントリの保全**: 非アクティブ化された日/コンボの day-times が、初期化→編集→確定の往復で黙って消えていないこと（Task 1 のゴールデンで固定）。
2. **サーバ検証によるレガシー締め出し**: 既存の正常スケジュールを無変更で再送（インライン編集含む）しても検証に弾かれないこと（Task 2 の往復テストで固定）。
3. **Monthly relative の空状態**: コンボ0件のスケジュールを開いてもクラッシュせず、追加を促す表示で ACCEPT が無効になること（C# は生成時に落ちる）。
4. **自動補完の非対称性**: Daily に check-fill が無いこと、Weekly は解除時も補完すること、Monthly はアクティブ化＋詳細ON時のみ補完することを写し間違えていないこと（Task 1 のゴールデンで固定）。
5. **拒否後の shadow 汚染**: サーバ拒否時にダイアログが開いたままで、shadow がサーバ値へ戻り、以後のインライン編集が連鎖失敗しないこと（Task 4 の手動確認で固定）。

## File Structure

Rust:
- `tauri-app/src-tauri/src/domain/schedule.rs` — `Schedule::validate_structure()`（構造検証、既存スロット検証ヘルパとメッセージ定数を再利用）
- `tauri-app/src-tauri/src/commands.rs` — `update_template_impl` のスケジュール置換前検証＋テスト

Frontend:
- `tauri-app/src/logic.ts` — ドラフト変換層（初期化・既定値・Reset・検証・自動補完・enablement・四分時リスト）
- `tauri-app/scripts/schedule-draft-assertions.mjs` — ゴールデンアサーション検証スクリプト（node 実行、バンドル対象外）
- `tauri-app/src/components/ScheduleEditorDialog.tsx` — エディタダイアログ本体
- `tauri-app/src/screens/TemplateScreen.tsx` — プレースホルダ置換、queued-save の awaitable 化と shadow ロールバック配線
- `tauri-app/src/types.ts` — ドラフト用型（必要なら `Schedule` 型のタプル化のみ。wire 形状は変更しない）

---

### Task 1: TS ドラフト変換層（純粋関数＋ゴールデン）

**Files:**
- Modify: `tauri-app/src/logic.ts`
- Create: `tauri-app/scripts/schedule-draft-assertions.mjs`
- Modify（必要なら）: `tauri-app/src/types.ts`

**Interfaces:**
- Produces（`logic.ts`、全て純粋関数。日時文字列は wire と同形の `"YYYY-MM-DDTHH:MM:SS"` 前提）:
  - `cloneSchedule(s: Schedule): Schedule` — 深い複製（dormant エントリ含む全構造）
  - `defaultSchedule(now: string): Schedule` — Rust `Schedule::new(now)` と同値の既定スケジュール（Specific=明日を四分繰上げ含む）
  - `resetSchedule(s: Schedule, now: string): Schedule` — C# `Reset()` 相当（頻度 Daily、各頻度の既定値、`startDate=now`。`uploadedUntil` と `ignoreUploadsBefore` は保持）
  - `QUARTER_HOURS: string[]`（96値 `"00:00"`…`"23:45"`, `"HH:mm"` 形式）／`QUARTER_HOURS_WITH_EMPTY: (string | null)[]`（97値、先頭 null）
  - `SlotTarget` = `{ kind: "daily", dayIndex: 0|1|2, slot: 0|1|2 } | { kind: "weekly", weekday: WeekdayName, slot: 0|1|2 } | { kind: "monthlyDate", day: number /*1-31*/, slot: 0|1|2 } | { kind: "monthlyRelative", position: DayPositionName, weekday: WeekdayName, slot: 0|1|2 }`（`WeekdayName`/`DayPositionName` は wire の enum 名文字列）
  - `applySlotChange(draft, target, time: string | null): { draft: Schedule, error: string | null }` — validate-before-mutate（規則違反なら draft 不変＋C# 文言のエラー）。適用時はモード別の自動補完規則に従う
  - `applyDayActiveChange(draft, target, active: boolean): { draft, error }` — Daily（dayIndex 1|2 のみ。0 は常時アクティブで対象外）／Weekly（WeekdayName）／MonthlyDate（day 1-31）／MonthlyRelative（`{position, weekday}` コンボ追加・削除）。最終アクティブ保護と補完規則は spec §4.2
  - `validateScheduleDraft(draft, opts: { now: string, touchedSpecific?: boolean }): { valid: boolean, errors: Record<string,string> }` — エラーキーは `"specific"`, `"daily.frequency"`, `"weekly.frequency"`, `"monthly.frequency"`, `"daily.day{2|3}Active"`, `"daily.day{d}.time{s}"`, `"weekly.{Weekday}.active"`, `"weekly.{Weekday}.time{s}"`, `"monthly.active"`, `"monthly.time{s}"` の規則で決める。SpecificDate の24時間ルールは `touchedSpecific` が真のときだけ評価する
  - `computeEnablement(draft): Enablement` — 既定時刻の有効/無効（各頻度）、スロット1-3の有効条件（詳細ON・日アクティブ・slot2存在）をフィールド別真理値で返す型付きオブジェクト
  - `parseFrequencyAttempt(text: string): { value: number } | { error: string }` — `>0` 整数（C# `OnlyIntGreaterZeroRule` 相当、文言 `"Only numbers > 0 allowed."`）

- [ ] **Step 1: Write the golden assertions** — `schedule-draft-assertions.mjs` に Rust setter テスト表（`schedule.rs:2449-3180`）と C# `ScheduleTestData` ビルダ由来のケースを写す: 既定値（固定 now `2026-01-02T10:16:37` ⇒ Specific `2026-01-03T10:30:00`）、スロット順序/解除の各エラー文言、Weekly 解除時補完、Daily の check-fill 無し、Monthly アクティブ化＋詳細時のみ補完、最終アクティブ保護（Weekly/Monthly)、Day2/Day3 ペア規則、Monthly relative 最終コンボ削除禁止、dormant 往復保持、Reset の保持フィールド（`uploadedUntil`/`ignoreUploadsBefore` 不変・`startDate=now`）、enablement の主要条件、四半期外文字列の保持（変換で壊さない）。
- [ ] **Step 2: Run to verify failure** — `node --experimental-strip-types tauri-app/scripts/schedule-draft-assertions.mjs` が未実装で失敗することを確認する。
- [ ] **Step 3: Implement** — 上記 Interfaces の関数群を `logic.ts` に実装する。`types.ts` の `Schedule` 型が既存の loose 型（`Record<string, ...[]>`）のままで不足する場合は、wire 形状を変えずに型だけタプル化してよい。
- [ ] **Step 4: Run to verify pass** — アサーション全緑。`npm run build` green（既存画面を壊していないこと）。
- [ ] **Step 5: Commit** — `feat(tauri): add schedule draft conversion and validation logic`

### Task 2: サーバ側スケジュール構造検証

**Files:**
- Modify: `tauri-app/src-tauri/src/domain/schedule.rs`（`validate_structure`＋テスト）
- Modify: `tauri-app/src-tauri/src/commands.rs`（`update_template_impl` の置換前検証＋テスト）

**Interfaces:**
- Produces（Rust）:
  - `Schedule::validate_structure(&self) -> Result<(), ScheduleError>`（ドメイン側。既存のスロット検証ヘルパ／メッセージ定数を再利用）
    1. アクティブな頻度の値が `>0`（文言 `"Only numbers > 0 allowed."`）
    2. day-times マップ内全エントリ（dormant 含む）のスロット規則とキー範囲（daily 0..=2、monthly-date 0..=30、relative コンボ／day-times キーの重複は不正）
    3. Daily ペア規則（受信 bool に対する判定、文言は setter と同一）
    4. Weekly アクティブ日ゼロ、Monthly date-based アクティブ日ゼロ、Monthly relative コンボ空は不正
    5. 詳細ONかつアクティブな日/コンボに対応するエントリ欠落は不正（新規文言を1つ定義し、レポートに明記）
    6. SpecificDate の未来チェックは行わない（過去の日付は合法）
  - `update_template_impl` は `publish_at_schedule` 置換時（Some(Some(...))）に格納前へ検証を差し込み、失敗時はグラフを変更せずエラーを返す

- [ ] **Step 1: Write failing tests** — (a) 正常な既存形スケジュールの無変更再送が通る（往復）、(b) スロット順序違反の置換が拒否されグラフ不変、(c) アクティブ頻度 0 が拒否、(d) 詳細ON＋アクティブ日でエントリ欠落が拒否、(e) Weekly 全非アクティブ／Monthly relative 空コンボが拒否、(f) 範囲外キー・重複コンボが拒否、(g) 過去の SpecificDate を含むスケジュールは通る、(h) `validate_structure` の直接テスト（正常系＋各規則違反の代表）。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — `validate_structure` をドメインに追加し、`update_template_impl` の置換箇所直前に差し込む（検証失敗時は保存・キューも走らない）。
- [ ] **Step 4: Run to verify pass**（対象＋全体 green。既存の update_template テストが壊れていないこと）。
- [ ] **Step 5: Commit** — `feat(tauri): validate schedule structure on template update`

### Task 3: エディタダイアログ UI

**Files:**
- Create: `tauri-app/src/components/ScheduleEditorDialog.tsx`
- Modify: `tauri-app/src/logic.ts`（UI が必要とする純粋ヘルパの追加のみ。Task 1 の API を使えない場合は Task 1 へ戻すこと）
- Modify: `tauri-app/src/styles.css`（ダイアログ内セクション/スロット行のスタイル）

**Interfaces:**
- Consumes: Task 1 の全関数（`cloneSchedule`／`defaultSchedule`／`resetSchedule`／`applySlotChange`／`applyDayActiveChange`／`validateScheduleDraft`／`computeEnablement`／`parseFrequencyAttempt`／四分時リスト）と `Schedule` 型。
- Produces: `ScheduleEditorDialog` コンポーネント。props は `{ open, schedule: Schedule, now: string, onAccept(draft: Schedule): Promise<void> | void, onCancel(): void }` を基本形とし、開いた時点で `cloneSchedule(schedule)` をドラフトにする。`startDate`・`uploadedUntil`・`ignoreUploadsBefore` はドラフトに含まれ表示も編集もしない（返信にそのまま保持される）。
  - 4セクション（SpecificDate / Daily / Weekly / Monthly）を現在頻度のみ展開表示し、C# の見出し・ラベル文言に倣う。Monthly は date-based（1-31 の日セレクタ＋アクティブ日ハイライト）／relative（Position×Weekday の候補ピッカー＋トグル＋既存コンボ一覧）の2モード。
  - 頻度テキストボックスは attempt テキスト保持（`parseFrequencyAttempt`）。スロットは四分時セレクト（slot1 は96値、slot2/3 は97値）。不正な選択はスナップバック＋エラー表示、成功した編集で当該エラーは消える。
  - Reset ボタン（`resetSchedule` 適用、確認なしでドラフトを既定へ戻す。C# と同じ即時リセット）。
  - ACCEPT は `validateScheduleDraft` が無効な間無効化（attempt 無効・初期不正を含む）。エラーはフィールド単位で表示し、開いた時点で不正な既存スケジュールでもクラッシュせず表示できる（Monthly relative 空コンボ時は「コンボを追加してください」旨の表示に留める）。
  - native `<dialog>`＋Task 9 focus 規約（開いたら先頭コントロールへ、Escape/Cancel で戻り先へ復帰、dirty なドラフト破棄の是非は C# 通り確認なしで閉じる）。

- [ ] **Step 1: Implement** — ダイアログ本体。再利用可能な行コンポーネント（スロット行・日行）へ分割し、1ファイルの肥大化を避ける（分割する場合は同ディレクトリに新規ファイル可）。
- [ ] **Step 2: `npm run build` green。**
- [ ] **Step 3: Commit** — `feat(tauri): add publish-at schedule editor dialog`

### Task 4: 配線（プレースホルダ置換＋queued-save 統合）

**Files:**
- Modify: `tauri-app/src/screens/TemplateScreen.tsx`（「Edit schedule…」配線、queued-save の awaitable 化と拒否時 shadow ロールバック）

**Interfaces:**
- Consumes: Task 3 の `ScheduleEditorDialog`、既存 `commitSchedule`/`patchTemplate` キュー。
- Produces: `commitSchedule(schedule)` が patch 完了（成功時 TemplateView／失敗時エラー）を呼び出し側へ返す awaitable な経路（既存の fire-and-forget 呼び出しは壊さない）。ダイアログ ACCEPT はこれを await し、拒否時はダイアログを開いたままエラー表示し、shadow を最後のサーバ値へ戻す。ドラフト初期値は shadow（意図値）から作る。
- エディタを開く条件は現行インラインブロックの表示条件（schedule が存在する）のまま。

- [ ] **Step 1: Implement** — プレースホルダ ConfirmDialog を本ダイアログへ置換し、ACCEPT の await/ロールバックを実装する。既存テスト（queued-save の直列性・shadow 採用の既存挙動）を壊さないこと。
- [ ] **Step 2: `npm run build` green。**
- [ ] **Step 3: 手動起動チェック** — (a) 各頻度で基本編集→保存→再起動後も保持、(b) サーバ検証で弾かれるスケジュールを直接投入した場合にダイアログが開いたままでエラーが見え、続けてインライン編集が成功する（shadow 汚染が無いこと）、(c) リセットの挙動（`uploadedUntil` は画面非表示のため、保存後の Overview 投影が壊れていないことで間接確認可）。記録する。
- [ ] **Step 4: Commit** — `feat(tauri): wire schedule editor into template screen`

### Task 5: Phase 5b レポートと残件集約

**Files:**
- Create: `tauri-app/PHASE5B_REPORT.md`

**Interfaces:**
- Produces: Phase 5b の対応表（頻度別に C#→実装→証拠）、検証マトリクスの突き合わせ結果、意図的逸脱の一覧（validate-before-mutate、ACCEPT 無効化、enablement のドラフト導出、Reset の SpecificDate 再初期化、サーバ検証の範囲）、残件集約（Phase 6 以降の項目、台帳 CARRY の継承、未達ゲート）。

- [ ] **Step 1: Write the report** — 全ての主張をタスクレポート・テスト名・再実行値にトレースする。
- [ ] **Step 2: Re-run verification** — GNU cargo test 全体＋`npm run build`＋アサーションスクリプトを実行し、結果をレポートに記録する。
- [ ] **Step 3: Commit** — `docs(tauri): record Phase 5b schedule editor coverage and residuals`

---

## 後続プラン（本計画の範囲外）

1. **Phase 6 OS 連携**: PostUploadAction 実行、Automation フック、FileSystemWatcher 自動取込、タスクバー進捗反映、自動プレイリストタイマー（12時間）、powercfg 検証。
2. **YouTube 上へのプレイリスト作成**（採用する場合）: C# 前例のない新規機能。service POST・DTO・コマンド・エラーコードの設計から別途決める。
3. **Phase 7 β / Phase 8 配布**: 実データβテスト、NSIS 配布、NOTICE、CI での .NET ハーネス実行と MSVC 再検証。
