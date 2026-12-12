# VidUp Tauri Phase 7/8 設計 — 配布とβ検証

日付: 2026-12-12
位置づけ: 親設計 `2026-12-10-vidup-tauri-port-design.md` §8 の Phase 7β（プレリリース配布と実データ検証）＋ Phase 8（正式配布）の設計。オーナー決定: ビルド経路は **CI 主軸（GitHub Actions windows-latest で MSVC ビルド）＋ローカル MSVC は任意**、YouTube 上へのプレイリスト作成は**新規機能として採用**する。

## 1. 意図と現状

Phase 0–6d で移植は完了した。配布に残る作業は3系統ある:

1. **新規機能（parity 対象外）**: YouTube 上へのプレイリスト作成（C# に前例が無い。作成 API・DTO・コマンド・UI を新規設計する）
2. **配布基盤**: `tauri.conf.json` は「VidUp Tauri Spike」プレースホルダ（製品名・NSIS 設定・WebView2 方式が未整備）、GitHub Actions は .NET 版 Inno インストーラ専用で Tauri 用ワークフローが無い、NOTICE が無い
3. **β検証ゲート**: 実データコピーでの検証（同一 OAuth クライアントでのトークン継続、書き戻し前バックアップ、旧版 WPF へのロールバック）。この機械では測定できない項目（MSVC リリースリンク、昇格 `powercfg`、実 Google アカウント E2E）は CI とオーナー手順に委ねる

## 2. アプローチ（採用した進め方）

- **A: ローカル MSVC インストール前提** — このPCに Visual Studio Build Tools を入れてローカルで検証する。導入コストが大きく、CI と二重管理になる。
- **B（採用）: CI 主軸＋ローカル任意** — GitHub Actions（windows-latest）で MSVC ビルド・Rust テスト・.NET ハーネス・NSIS インストーラをビルドし、アーティファクト/リリースを公開する。ローカルは GNU 検証のまま。OAuth の Client ID/Secret は GitHub Secrets からビルド時環境変数として注入する（既存の `credentials.rs` の build-time env 読み取りに合わせる。値はオーナーが Secrets へ投入し、本作業では一切扱わない）。
- **C: GNU リリースで代替** — MSVC リンク・インストーラ検証ができないため不採用。

実施順序は **新規機能（プレイリスト作成）を先に独立計画で閉じ、次に配布基盤** の順とする。β 配布自体は配布基盤の完成後、オーナーの手順書チェックリストに従って行う（本設計の範囲に実ベータ運用は含めない）。

## 3. 範囲

### 3.1 計画A：プレイリスト作成機能（先行・独立）

1. **YouTube API service**：`youtube/playlists.rs` に作成関数を追加する（POST `youtube/v3/playlists?part=snippet,status`、認証は既存の認証済みリクエスト経路を再利用）。リクエスト DTO（title / description / privacyStatus ∈ public・private・unlisted）とレスポンス（id）を新規定義し、エラーは既存の StatusInformation 写像（ERR0015 認証系・ERR0016 クォータ系の使い分けを含む）に従う。
2. **コマンド**：`create_youtube_playlist(account_id, title, description, privacy) -> CreateYoutubePlaylistView { playlist: Option<PlaylistView>, status_information: Option<StatusInformationView> }`（既存 `fetch_youtube_playlists` の戻り形に倣い、成功時は playlist のみ・status は None、クォータ/認証エラー時は playlist=None で ERR0015/ERR0016 の StatusInformation を返す。伝送・解析エラーは `Err(String)`）。成功時は返ってきた id でローカルに `Playlist` エンティティを登録し（既存 `add_playlists` の登録経路と同型）、即時保存する。タイトル検証は YouTube API の制約（空不可）に合わせる。
3. **frontend**：プレイリスト画面に作成ダイアログ（タイトル・説明・公開範囲セレクタ）を追加し、リボンの作成導線から開く。対象アカウントは取り込みダイアログと同じ解決規則（フィルタアカウント、All なら最初のアカウント）。

### 3.2 計画B：配布基盤

1. **製品化設定**：`tauri.conf.json` の productName を「VidUp」、version を現行 .NET 版のバージョン体系に合わせ（出所を計画で特定する）、アイコンを現行 `vidup.ico` 系へ差し替え、bundle の windows/NSIS 設定（製品名・インストールモード・ライセンスページ・WebView2 ブートストラップ（既定））を整える。identifier は現行のままとする（データディレクトリは `Documents\VidUp` で識別子に依存しないため）。
2. **CI ワークフロー**：`.github/workflows/tauri-release.yml` を新設する（既存の .NET 用 `release-installer.yml` は残す）。windows-latest で: Rust セットアップ（MSVC 既定ツールチェイン）→ .NET 10 セットアップ（ハーネス用）→ npm ci → cargo test（MSVC）→ .NET JSON ハーネスの実行 → `tauri build`（NSIS）→ アーティファクト保存。タグ `v*` で GitHub Release（βタグは prerelease）、`workflow_dispatch` 手動実行も可能にする。OAuth Client ID/Secret は Secrets からの環境変数注入とし、未設定時はカスタム資格情報のみで動作する既存挙動を壊さない。
3. **NOTICE**：AGPL ライセンス本文と同梱コンポーネント一覧（Tauri / React / 主要 Rust クレートのライセンス名）を `NOTICE` ファイルにまとめ、インストーラに同梱する。
4. **パリティ監査**：親設計 §5 のトレーサビリティ表の各行を、PHASE1–6D レポートの記録と突き合わせ、未対応があれば配布を止める条件として棚卸しする（監査結果をレポートに記録）。

### 3.3 βゲート（配布基盤完成後のオーナー手順）

- GitHubAnnex: prerelease タグで CI がインストーラを生成し、オーナーがテスト用環境へインストールする手順書（`BETA_CHECKLIST.md`）を作成する: 実データコピーでの起動、同一 OAuth クライアントでの再サインイン不要の確認、初回書き戻し前バックアップの確認、旧版 WPF へのロールバック確認、昇格 `powercfg /requests`（6a からの残ゲート）を含む。
- 本設計の実装対象には実ベータ運用そのものを含めない（チェックリストの作成まで）。

### 3.4 含めないもの

- ローカルへの MSVC インストール自体（任意。CI を正とするため必須ではない）。
- 実 Google アカウントでの E2E 実施（オーナーのテストアカウント準備が前提。手順はチェックリストに含める）。
- コード署名（現行 .NET 版も未署名であり、配布要件が別途決まるまで扱わない）。

## 4. 設計決定

### 4.1 プレイリスト作成の API 契約

- エンドポイントは `POST https://www.googleapis.com/youtube/v3/playlists?part=snippet,status`。リクエストは `{"snippet":{"title":…, "description":…}, "status":{"privacyStatus":…}}`、レスポンスの `id` をローカル登録に使う（タイトルはリクエスト値をそのまま登録し、レスポンスの snippet で上書きしない — 取り込み時の登録規則と揃える）。
- 公開範囲は `public` / `private` / `unlisted` の3択（YouTube API の privacyStatus）。既定は `private`（誤公開防止の安全側。C# 前例が無いため新しい既定として明記）。
- エラーは既存写像に従う: 認証系は ERR0015、クォータ系は ERR0016 の StatusInformation を返し、コマンドはそれを所定の形で表面化する（新規エラーコードは作らない）。
- 登録は既存 `add_playlists` の登録経路（重複IDのスキップ等）を共有し、即時保存する。

### 4.2 配布設定

- 製品名は「VidUp」、インストーラ表示名も同期する。バージョンは現行 .NET 版の出所（csproj / AssemblyVersion）から計画時に特定し、それに合わせる。
- WebView2 はダウンロードブートストラップ（Tauri 既定）を v1 の方式とする（設計書 §6.7 の既定。オフライン同梱は配布要件が決まれば別途切り替える）。
- NSIS のライセンスページはリポジトリ直下の `license.md` をインストーラ同梱テキストとして使える形へ変換する（現行 Inno は `license.rtf` を使用。NSIS は txt/rtf を受け付けるため、変換手順を計画で決める）。
- アイコンは現行 `VidUp.UI/images/vidup.ico` を出所とし、Tauri が必要とする寸法の PNG 群を生成して `icons/` に置く。
- **並行インストールを正とする**（オーナー確定）: Tauri 版は既定の per-user インストール先に入り、Program Files の WPF 版（Inno、`{autopf}\VidUp`）とはフォルダが分かれる。exe 名は同じ `VidUp.exe` だが所在が異なる。ロールバックは Tauri 版のアンインストールのみで WPF 版はそのまま起動できる。βチェックリストには「同一データディレクトリに対する両版の同時実行をしない」旨を明記する。
- **同意ページは1ページに統合する**（オーナー確定）: ライセンスとプライバシーの文言を連結した単一テキストを1ページで提示する（現行 Inno の2ページからの意図的逸脱として文書化。カスタムフックによる2ページ再現は行わない）。

### 4.3 CI 検証の範囲

- CI でのテストは cargo test（MSVC）と .NET ハーネス実行を必須ステップとし、失敗時はリリースを止める。frontend は `npm run build` を必須とする。
- **リリース所有権はタグ接頭辞で分離する**（オーナー確定）: Tauri 版は `tauri-v*` タグでのみリリースを作成し、既存 .NET ワークフローの `v*` はそのままに両立させる（同一タグへの二重作成競合を構造的に回避する）。`workflow_dispatch` はアーティファクトのみでリリースを作成しない。
- ハーネスは既存 `VidUp.JsonHarness` を実行し、双方向の JSON 互換を確認する（フィクスチャ全ファイルの読み書き等価＋Rust 書き戻しを .NET が読めること）。実行方法の詳細は計画で特定する。
- Secrets 未設定の環境でもワークフロー自体は成功し、カスタム資格情報オンリーのビルドになること（既存のフォールバック挙動を壊さない）。

## 5. 制約（Phase 0–6d から継承）

- ローカル検証は GNU+MinGW 手順のまま（MSVC は CI でのみ使う）。この機械に MSVC を入れない判断は本設計の前提である。
- OAuth の値（Client Secret 等）は本作業のいかなる成果物にも含めない。Secrets への投入はオーナーの手作業であり、その手順だけを文書化する。
- 既存 .NET 版の配布経路（`release-installer.yml`）は本フェーズでは残置する（置換は正式版移行の判断）。

## 6. タスク分解の目安（計画への入力）

計画A（作成機能）:
1. **service＋コマンド**：作成 API・DTO・登録コマンド＋wiremock テスト。
2. **作成ダイアログ**：プレイリスト画面のダイアログ＋リボン導線＋手動確認。

計画B（配布基盤）:
3. **製品化設定**：tauri.conf（製品名・バージョン・アイコン・NSIS・ライセンス同梱）。
4. **CI ワークフロー**：tauri-release.yml（MSVC ビルド・テスト・ハーネス・インストーラ・リリース）。
5. **NOTICE とパリティ監査**：NOTICE 作成、§5 表の棚卸し、レポート。

βゲート:
6. **チェックリスト**：`BETA_CHECKLIST.md`（手順書のみ。実施はオーナー）。

## 7. リスク

- CI での初回 MSVC ビルドは、GNU で隠れていた差異（リンク・最適化・テストのタイミング等）を表面化させ得る。修正は配布基盤タスクの範囲とし、機能変更が必要な場合は別途判断する。
- Secrets 未投入のままタグを打つと、カスタム資格情報なしでは使えないβビルドが公開される。ワークフローは未設定を警告として出力し、チェックリストに「Secrets 投入確認」を最初のステップに置く。
- `notify` 等の同梱クレートのライセンス表記漏れは NOTICE 作成時に Cargo.lock から機械的に洗い出す。

## 8. 残る判断（計画時に確定させる小さな点）

- バージョンの出所と採番（現行 .NET 版との関係。`tauri-v*` 先頭の数値部分を製品バージョンとして計画時に特定する）。
- ライセンステキストの変換方式（md→txt の連結生成手順。1ページ統合は確定済み）。
- CI でのハーネス実行コマンドの正確な形（既存ハーネスのビルド/実行手順の特定）。

（確定済みとして記載を更新: 並行インストール、タグ接頭辞によるリリース分離、同意1ページ統合、作成コマンドの戻り形は §4.1 の wrapper 型。作成ダイアログの既定公開範囲は `private` とする。）
