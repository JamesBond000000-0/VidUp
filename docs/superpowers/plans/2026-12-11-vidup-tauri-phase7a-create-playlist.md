# VidUp Tauri Phase 7a Create Playlist Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** YouTube 上へのプレイリスト作成機能（新規機能、C# 前例なし）を service・コマンド・ダイアログまで実装する。

**Architecture:** 既存 playlists サービスの認証・エラー写像パターンに沿って作成 POST を追加し、コマンドは成功時にローカル登録して即時保存する。戻り値は取得コマンドと同型の wrapper（playlist は Option、status_information は Option）で、クォータ/認証エラーは StatusInformation として返し、伝送・解析エラーは `Err(String)` とする。

**Tech Stack:** Rust (Tauri v2 / reqwest / wiremock) / React 19 + TypeScript

**Spec:** `docs/superpowers/specs/2026-12-11-vidup-tauri-phase7-8-distribution-design.md` §4.1

## Global Constraints

- 既存 .NET コードは変更しない。Phase 1–6d のコマンド契約（imports 等）は変更しない。
- Secret は frontend に渡さない（作成パスも既存の資格情報解決をサーバ側で行う）。
- Rust 検証は GNU+MinGW 手順のみ（`tauri-app/TOOLCHAIN.md`、ld.exe/dlltool の有無はセッション毎に確認）。frontend は `npm run build`（tsc strict）＋境界付き手動確認。
- 新規エラーコードは作らない。クォータは ERR0016、認証系は ERR0015 の既存写像に従う。

## Review Focus

1. **誤ったタイトル登録**: API が返した id とリクエストのタイトルの組み合わせで登録され、レスポンス snippet のタイトル差異に引きずられないこと。
2. **エラーの取りこぼし**: クォータ/認証失敗が成功扱いの空ビューにならず、案内文言付き StatusInformation として届くこと。
3. **二重登録**: 同一 id の再登録で重複エンティティが生まれないこと。
4. **既定公開範囲**: ダイアログ既定が `private` であること（誤公開防止）。

## File Structure

Rust:
- `tauri-app/src-tauri/src/youtube/playlists.rs` — 作成 service 関数（エンドポイント注入可能な形）
- `tauri-app/src-tauri/src/youtube/dto.rs` — 作成リクエスト/レスポンス DTO
- `tauri-app/src-tauri/src/dto.rs` — `PlaylistPrivacy`／`CreateYoutubePlaylistView`
- `tauri-app/src-tauri/src/commands.rs` — `create_youtube_playlist_impl`＋ラッパー＋登録

Frontend:
- `tauri-app/src/components/CreatePlaylistDialog.tsx` — 作成ダイアログ
- `tauri-app/src/screens/PlaylistScreen.tsx`／`src/components/Ribbon.tsx`／`src/App.tsx` — 導線配線
- `tauri-app/src/api.ts`、`tauri-app/src/types.ts` — ラッパーと型

---

### Task 1: 作成 service＋コマンド（backend）

**Files:**
- Modify: `tauri-app/src-tauri/src/youtube/playlists.rs`、`youtube/dto.rs`
- Modify: `tauri-app/src-tauri/src/dto.rs`、`commands.rs`、`lib.rs`（登録）

**Interfaces:**
- Produces:
  - `PlaylistPrivacy`（serde）: `Public` / `Private` / `Unlisted`、wire 文字列は API 値そのもの（`"public"` / `"private"` / `"unlisted"`、serde rename で固定）
  - `CreateYoutubePlaylistView { playlist: Option<PlaylistView>, status_information: Option<StatusInformationView> }`（`dto.rs`）
  - service: `create_playlist_with_endpoint(...)` 形式で既存のエンドポイント注入パターンに従う。成功時は作成された id（とサーバの snippet があればタイトル）を返し、クォータ/認証失敗は既存の typed 結果として返し、その他は `Err`。正確なシグネチャは既存 `get_playlists_with_endpoint` の形に合わせる
  - コマンド: `create_youtube_playlist_impl(state, account_id, title, description: Option<String>, privacy) -> Result<CreateYoutubePlaylistView, String>`。タイトルは trim して空白なら `Err`（HTTP 前）。アカウント不存在も `Err`。成功時は `add_playlists_from_fetched` と同型の登録（重複 id はスキップ）＋即時保存し `playlist: Some(...)`、status は None。クォータ/認証は `playlist: None, status_information: Some(...)`

- [ ] **Step 1: Write failing tests** — wiremock で: (a) 成功: POST のパス/クエリ（part=snippet,status）と JSON ボディ（title/description/privacyStatus）を検証し、登録＋ファイル永続化を確認、(b) クォータ 403（quotaExceeded ボディ）: status が ERR0016 系で playlist None、未登録、(c) 認証 401: ERR0015 系で playlist None、(d) 空白タイトル: HTTP 呼び出しなしで Err、(e) 既存登録と同一 id の応答では二重登録されない。
- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** — service（POST＋既存の認証/エラー写像再利用）、DTO、コマンド、登録。ロジックは既存取得系の写像パターンを厳密に倣う。
- [ ] **Step 4: Run to verify pass**（対象＋全体）。
- [ ] **Step 5: Commit** — `feat(tauri): add create-playlist service and command`

### Task 2: 作成ダイアログ（frontend）

**Files:**
- Create: `tauri-app/src/components/CreatePlaylistDialog.tsx`
- Modify: `tauri-app/src/api.ts`、`types.ts`、`screens/PlaylistScreen.tsx`、`components/Ribbon.tsx`、`App.tsx`（配線に必要な範囲）

**Interfaces:**
- Consumes: Task 1 の `CreateYoutubePlaylistView` と `PlaylistPrivacy`（TS ミラー型）、対象アカウント解決は取り込みダイアログと同規則（フィルタアカウント、All なら最初のアカウント）。
- Produces: プレイリスト画面リボンからの「New playlist」導線とダイアログ（タイトル必須・説明任意・公開範囲セレクト既定 `private`）。成功時は返却 playlist を一覧へ反映し選択を追随させる。status_information が返った場合は既存トースト流儀で案内を表示し、ダイアログは閉じない契約とするか閉じるかは既存ダイアログ流儀に合わせ、選択をレポートに記す。伝送エラーはトースト。

- [ ] **Step 1: Implement** — ダイアログ（native `<dialog>`、Task 9 focus 規約、検証はタイトル空白のみ）＋配線。
- [ ] **Step 2: `npm run build` green。** 手動確認: 一時 suffix の dev 起動でダイアログを開き、タイトル空白で ACCEPT 不可、入力して送信すると（フェイク認証のため）エラー表示になることまで確認し記録する（成功系はユニット証拠とする旨を正直に記す）。
- [ ] **Step 3: Commit** — `feat(tauri): add create playlist dialog`

---

## 後続プラン（本計画の範囲外）

1. **配布基盤計画（Phase 7b）**: 製品化設定・CI・NOTICE・パリティ監査・βチェックリスト。
2. **Phase 8 正式配布判断**: β結果を踏まえた正式リリース可否と手順（本計画群の外）。
