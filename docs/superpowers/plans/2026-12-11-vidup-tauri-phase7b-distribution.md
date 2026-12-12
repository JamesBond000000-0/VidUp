# VidUp Tauri Phase 7b Distribution Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 配布基盤を整える: 製品化設定（製品名・バージョン・アイコン・NSIS・同意）、CI ワークフロー（MSVC ビルド・テスト・.NET ハーネス・インストーラ・リリース）、NOTICE、パリティ監査、βチェックリストと最終レポート。

**Architecture:** Tauri 側の配布は GitHub Actions（windows-latest）を正とし、タグ接頭辞 `tauri-v*` でリリース所有権を .NET 版と分離する。OAuth 値は Secrets からビルド時環境変数で注入し、未設定時もワークフローは成功する（カスタム資格情報のみのビルド）。ローカル検証は従来どおり GNU+MinGW。

**Tech Stack:** Tauri v2 (NSIS) / GitHub Actions / .NET 10（ハーネスのみ）

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase7-8-distribution-design.md` §§4.2-4.3

## Global Constraints

- OAuth の値（Client ID/Secret）は成果物・コード・ログのいずれにも含めない。Secrets への投入はオーナーの手作業であり、本計画は投入手順の文書化までを行う。
- 既存の .NET 用ワークフロー（`.github/workflows/release-installer.yml`）は変更しない。Tauri 版は新規ファイルで分離する。
- ローカルへの MSVC インストールは行わない（CI が正）。この機械での検証は GNU 手順のまま。
- identifier は現行 `info.vidup.tauri` のまま変更しない。

## Review Focus

1. **タグ競合**: `tauri-v*` 以外のタグで Tauri リリースが誤って作られないこと、および `v*` タグで .NET 版リリースが壊れないこと（トリガ条件の検証）。
2. **Secrets 未設定時の素通り**: Secrets が無い環境でもビルドが成功し、カスタム資格情報のみの動作になること。
3. **同意テキストの欠落**: 結合ライセンステキストに license と privacy の両方が含まれること。
4. **パリティ監査の正直さ**: 未対応行を「対応済み」と誤記しないこと（棚卸しの判定根拠を明記）。

## File Structure

- `tauri-app/src-tauri/tauri.conf.json` — 製品化（製品名・バージョン・ウィンドウタイトル初期値・NSIS 設定）
- `tauri-app/src-tauri/icons/` — `vidup.ico` 出所の生成アイコン一式
- `tauri-app/src-tauri/license-combined.txt` — 結合同意テキスト（生成物としてコミット）
- `.github/workflows/tauri-release.yml` — 新規 CI ワークフロー
- `NOTICE` — リポジトリ直下（AGPL 告知＋同梱コンポーネント一覧）
- `BETA_CHECKLIST.md` — リポジトリ直下（オーナー手順書）
- `tauri-app/PHASE7_8_REPORT.md` — フェーズレポート

---

### Task 1: 製品化設定（tauri.conf・アイコン・同意テキスト）

**Files:**
- Modify: `tauri-app/src-tauri/tauri.conf.json`
- Create: `tauri-app/src-tauri/icons/*`（生成 PNG 一式＋ico）
- Create: `tauri-app/src-tauri/license-combined.txt`
- Modify（必要なら）: `tauri-app/src/App.tsx`（タイトル初期値の整合。現行は package.json 由来の動的設定がある場合はそれを正とする）

**Interfaces:**
- Produces:
  - `productName: "VidUp"`、identifier は現行維持、`version` は現行 .NET 版の出所（csproj の Version/AssemblyVersion を特定して同値を設定）
  - `bundle.targets: ["nsis"]`、`bundle.windows.nsis`: `installMode: "currentUser"`、`licenseFile: "license-combined.txt"`、WebView2 は既定ブートストラップ（明示設定しない場合は既定のまま）
  - ウィンドウ初期タイトルは「VidUp」（現行の動的タイトル設定がある場合は競合しない形に寄せる）
  - アイコンは `VidUp.UI/images/vidup.ico` を出所に Tauri CLI のアイコン生成で一式を置換

- [ ] **Step 1: Implement** — バージョン出所を特定し（csproj を読む）、設定を更新する。結合テキストは `license.md` と `privacy.md` を連結し Markdown 記法を除去した平文として生成する（生成手順をレポートに残す）。
- [ ] **Step 2: `npm run build` green、cargo test は無変更で green のままであること。** `npx tauri icon` 相当の生成がこの環境で可能かも確認する（不可なら `vidup.ico` の既存寸法で代替し、その旨を記録する）。
- [ ] **Step 3: Commit** — `feat(tauri): productize bundle configuration for distribution`

### Task 2: CI ワークフロー（tauri-release.yml）

**Files:**
- Create: `.github/workflows/tauri-release.yml`

**Interfaces:**
- Produces: ワークフロー（`push: tags: ["tauri-v*"]` と `workflow_dispatch` トリガ。手動実行はアーティファクトのみでリリースを作成しない）。ジョブ（windows-latest）: checkout → Rust stable セットアップ → .NET 10 セットアップ → Node セットアップ → `npm ci` → `cargo test`（MSVC 既定）→ .NET ハーネス実行（`VidUp.JsonHarness` の実行手順を特定して組み込む）→ 環境変数注入（`VIDUP_OAUTH_CLIENT_ID` / `VIDUP_OAUTH_CLIENT_SECRET` 相当の名前は `credentials.rs` の実際の読み取り名に合わせる）付き `tauri build` → インストーラをアーティファクト保存 → タグ時のみ GitHub Release 作成（`-` を含むタグは prerelease）。Secrets 未設定でも成功する（未設定時は空文字で注入し、警告を出力する）。

- [ ] **Step 1: Implement** — ワークフローファイルを作成する。既存 `release-installer.yml` の流儀（pwsh ステップ構成・prerelease 判定）に合わせる。ハーネスの正確な実行コマンドは `VidUp.JsonHarness` の Program.cs を読んで特定する。
- [ ] **Step 2: Verify** — YAML の構文確認（パーサで読み込み可能であること）と、可能なら GitHub API 経由の `workflow_dispatch` 起動を試みる（トークン権限が無ければ記録して終了し、手順をレポートに残す）。起動できれば完了までポーリングし結果を記録する（上限時間で打ち切り、未完了の場合はその旨を正直に記す）。
- [ ] **Step 3: Commit** — `ci(tauri): add Windows release workflow`

### Task 3: NOTICE とパリティ監査

**Files:**
- Create: `NOTICE`
- Modify: `tauri-app/PHASE7_8_REPORT.md`（下書きとして監査結果を集約。最終形は Task 4）

**Interfaces:**
- Produces:
  - `NOTICE`（リポジトリ直下）: VidUp の AGPL 告知と同梱コンポーネント一覧。Rust 側は `cargo metadata` のライセンス情報から、JS 側は package-lock から機械的に洗い出した名称＋ライセンス種別を列挙する（生成手順をレポートに残す）
  - パリティ監査: 親設計 §5 トレーサビリティ表の各行を PHASE1–6D レポートと突き合わせ、対応済み/未対応を根拠付きで分類する（未対応があれば配布停止条件として明記）

- [ ] **Step 1: Implement** — NOTICE 生成と監査表の作成（監査表はレポートに含める）。
- [ ] **Step 2: Commit** — `docs: add NOTICE and parity audit inventory`

### Task 4: βチェックリストと最終レポート

**Files:**
- Create: `BETA_CHECKLIST.md`
- Create: `tauri-app/PHASE7_8_REPORT.md`

**Interfaces:**
- Produces:
  - `BETA_CHECKLIST.md`（オーナー手順書）: Secrets 投入確認 → `tauri-v*` タグ（β）作成 → CI インストーラ取得 → テスト環境へインストール → 実データ**コピー**での起動確認 → 同一 OAuth での再サインイン不要の確認 → 初回書き戻し前バックアップの確認 → 旧 WPF へのロールバック確認 → 昇格シェルでの `powercfg /requests` 手順（6a 残ゲート）→ 両版同時実行しない旨の注意。実施自体はオーナー作業であり、本成果物は手順書まで
  - `PHASE7_8_REPORT.md`: 計画A（作成機能）＋計画B（配布基盤）の対応表、再実行 totals（cargo/アサーション/npm）、CI 実行結果（起動できればその記録、できなければ未実施の旨と手順）、残件集約（配布ゲート一覧、台帳 deferred の継承）

- [ ] **Step 1: Write the checklist and report** — 全主張をトレース可能にする。
- [ ] **Step 2: Re-run verification** — GNU cargo test 全体＋アサーションスクリプト＋`npm run build` を実行し記録する。
- [ ] **Step 3: Commit** — `docs(tauri): record Phase 7/8 distribution coverage and beta checklist`

---

## 後続（本計画の範囲外）

1. **β実施と正式版判断**: チェックリストに基づくオーナーの実機検証とフィードバック対応。問題が見つかれば修正波を別途計画する。
2. **正式版移行時の判断**: .NET 版配布の置換時期と `v*` チャネルの統合可否。
