# Tauri Phase 0 Spike レポート（実測）

測定日: 2026-12-10（JST、06:05〜06:35頃）
対象: `tauri-app/`（Task 1〜6 完了時点、commit `99ef6f8`）と現行 VidUp 1.17.1
原則: 数値はすべて同一マシン・同一条件で実測したもの。測れなかった項目は「未測/BLOCKED」と明記し、推定値で埋めない。

## 測定条件

- マシン: Windows 11 Home (10.0.26300, 64bit)、Core i5-1135G7、RAM 8,379,486,208 bytes
- メモリ手順（両アプリ共通）: 自分が起動したプロセスのみ PID で起動→10秒待機→`WorkingSet64`/`PrivateMemorySize64` を記録→終了（`CloseMainWindow`、残存時のみ当該 PID を `Stop-Process`）
- 起動時間手順: 起動からメインウィンドウ表示までを 100ms 間隔で `MainWindowHandle` をポーリングして計測し、3回起動の中央値を採用（brief の手動計測の代替としてスクリプトで同一手順を両アプリに適用。Tauri のハンドル出現はウィンドウ生成時点であり、WebView2 内コンテンツの描画完了を保証しない点に注意）
- 現行版バイナリ: 新規ビルドはしていない（.NET SDK がこのマシンに無いため）。導入済み `C:\Program Files\VidUp\VidUp.exe`（FileVersion/ProductVersion 1.17.1.0、244,736 bytes）を使用し、インストーラは `C:\Users\match\Downloads\VidUP\VidUp.Setup\bin\Release\x64\VidUp.Setup.1.17.1.Release.x64.exe` の既存生成物を使用した

## ツール版数

| 項目 | 版数・値 |
|---|---|
| PowerShell | 7.6.11 |
| Node.js | v26.12.0 |
| npm | 11.20.0 |
| Rust (MSVC既定 / GNU 検証) | rustc・cargo とも 1.100.1 (20ddd0171 2026-11-25)。両ツールチェイン同一版数で、`stable-x86_64-pc-windows-msvc` が default、`stable-x86_64-pc-windows-gnu` が検証用 |
| Tauri CLI | 2.13.0（`@tauri-apps/cli` 2.13.0 / `@tauri-apps/api` 2.13.0） |
| Vite / TypeScript / React | vite 8.4.2 / typescript 6.0.3 / react 19.3.1 |
| MinGW (GNU検証用, portable) | gcc (MinGW-W64 x86_64-ucrt-posix-seh, Brecht Sanders r3) 16.2.0 |
| .NET（現行版実行環境） | SDK なし。ランタイム Microsoft.NETCore.App 8.0.34 / 9.0.23 / 10.0.16、WindowsDesktop.App 同版数導入済み |
| 現行 VidUp | 1.17.1.0（導入済み `VidUp.exe` の VersionInfo）、runtimeconfig は `net10.0`、Microsoft.NETCore.App 10.0.0 + Microsoft.WindowsDesktop.App 10.0.0 を要求（framework-dependent 配布） |

## ビルド結果（Tauri側）

1. 既定手順 `npm run tauri build`（MSVC）: **失敗**（exit 1、54.6秒）。
   `error: linker 'link.exe' not found` — このマシンに Visual Studio Build Tools / Windows SDK が無いため。frontend ビルド（`tsc && vite build`）自体は成功した。
2. GNU 手順（`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`、MinGW bin を PATH 先頭、検証用 `RUSTFLAGS=-C link-args=-Wl,--exclude-all-symbols` をシェル環境のみに設定）で `npm run tauri -- build --target x86_64-pc-windows-gnu`: **成功**（exit 0、683.4秒、コンパイル自体は 10m 48s）。MSI / NSIS 両バンドルを生成した。
   - 初回試行は `error calling dlltool 'dlltool.exe': program not found` で失敗した。原因は `C:\Users\match\AppData\Local\Temp\opencode\winlibs\mingw64\bin` が途中で消失していたこと（TOOLCHAIN.md に従い既存 zip から再展開して解消）。この事実は検証環境の再現性リスクとして残る。
   - リンク時に `ld.exe: .rsrc merge failure: multiple non-default manifests` の warning が出た（失敗には至っていない）。
3. 既定ターゲット `target\release\bundle` には生成物は無い（既定ビルドが失敗したため）。以下のサイズはすべて GNU ターゲット側の生成物である。

## サイズ比較

| 対象 | ファイル | サイズ (bytes) | MiB |
|---|---|---:|---:|
| Tauri版 exe（GNU release） | `target\x86_64-pc-windows-gnu\release\tauri-app.exe` | 4,916,224 | 4.688 |
| Tauri版 インストーラ (NSIS) | `VidUp Tauri Spike_0.1.0_x64-setup.exe` | 1,660,431 | 1.584 |
| Tauri版 インストーラ (MSI) | `VidUp Tauri Spike_0.1.0_x64_en-US.msi` | 2,428,928 | 2.316 |
| 現行版 インストーラ (Inno) | `VidUp.Setup.1.17.1.Release.x64.exe` | 4,202,650 | 4.008 |
| 現行版 アプリ本体 exe (apphost) | `C:\Program Files\VidUp\VidUp.exe` | 244,736 | 0.233 |
| 現行版 導入ディレクトリ合計 | `C:\Program Files\VidUp`（32ファイル、アンインストーラ含む） | 15,956,528 | 15.217 |
| 現行版 導入ディレクトリ（アンインストーラ除く） | 同上から `unins001.exe` 3,218,493 bytes を除いたもの | 12,738,035 | 12.15 |

前提の違い（重要）:

- 現行版は framework-dependent 配布であり、.NET 10 ランタイムはインストーラにも導入ディレクトリにも含まれない（ファイルを同梱していない）。自己完結（self-contained）版のサイズではない。
- Tauri 版も WebView2 Evergreen ランタイム（Windows 11 標準搭載のシステムランタイム）を前提としており、インストーラに同梱していない。
- したがって「インストーラサイズ」単独の比較は、両者ともシステムランタイムを前提とする条件での比較である。現行版 exe 244,736 bytes は .NET apphost の shim であり実体は `VidUp.dll` 等の同梱 DLL 群にあるため、Tauri の単一 exe サイズと直接比較する対象ではない。

上記のとおり、ここで測定した現行版の生成物は framework-dependent なローカル／導入済みビルドであり、実際の GitHub Release の self-contained な CI ビルド（`.github/workflows/release-installer.yml:42`）とは異なる成果物である。したがって本節の比較は出荷形態同士の比較ではなく、両側ともシステムランタイムの存在を前提とした比較である。この方向の差異は保守的であり、self-contained な Release に対しては Tauri のサイズ上の優位はより大きくなるはずである（既存数値による比較への影響はない）。

SHA256（生成物の同定用）:

- Tauri `tauri-app.exe`: `8287D55DE282072D3951F08690A0642FF49A354F0A262F6BD3E1066B0DEDA2B2`
- Tauri NSIS: `03F7D696ADA13388E934910661242AEEC36D1365B2ACE99ED08428BD2B2520AF`
- Tauri MSI: `3B0066745987F0A03F92F302A2FF82BB8097E3E5098B57886E7230A2FE6F48C6`
- 現行版インストーラ: `23EF858C0C5D8D924614E4FAFECD71CC2C6AE49552977F85CCFFE098D544F01D`
- 現行版導入済み `VidUp.exe`: `1018A7FE56DB4A1BE604E1C0008E7E299AB1F9F5A77167EFC24E20684D66FB4E`（Downloads 側 `VidUp.UI\bin\Release\x64\net10.0-windows7.0\VidUp.exe` は同サイズ・同版数だがハッシュが異なる別ビルド）

## メモリと起動時間（10秒アイドル、メインウィンドウ表示時点）

| 項目 | Tauri版（GNU release） | 現行版 1.17.1（導入済み） |
|---|---:|---:|
| 起動時間 中央値（3回） | 135 ms（761 / 132 / 135） | 1,462 ms（4,015 / 1,462 / 1,442） |
| WorkingSet 中央値 | 29.8 MB（32.5 / 29.8 / 29.6） | 186.0 MB（198.4 / 185.7 / 186.0） |
| Private 中央値 | 5.6 MB（5.6 / 5.7 / 5.6） | 97.9 MB（111.7 / 97.8 / 97.9） |

補足（Tauri版プロセスツリー）: brief の手順はメインプロセスのみを数える。上記 Tauri 29.8 MB は `tauri-app.exe` 単体の値であり、子プロセスの WebView2（`msedgewebview2.exe` 6件）が別途存在する。10秒時点でツリー全体を測った補足計測では、子プロセス合計 WorkingSet 335.1 MB / Private 144.8 MB、ルートと合わせた単純合計は WorkingSet 364.8 MB / Private 150.4 MB であった（ただしプロセス間共有ページの二重計上のため、この単純合計は実効フットプリントを過大評価する）。現行版（WPF/.NET）は単一プロセスであり、メインプロセスの値がそのまま全体である。この非対称性は比較解釈時の留保として残る。

## スリープ抑止の手動確認

**BLOCKED（権限不足のため未確認）**

- spike 専用の `src-tauri/examples/power_check.rs` を追加し、メインスレッドで `ExecutionStateGuard::acquire()` を取得して保持するプロセスを起動した（PID 15232、stdout ログに「guard acquired, holding for 120s」を確認、起動後5秒時点で生存）。
- その状態で `powercfg /requests` を実行したが、ビフォア／保持中／アフターとも exit 1 で「このコマンドには管理者権限が必要です。管理者権限でコマンドプロンプトを実行する必要があります。（意訳）」と表示され、要求一覧を取得できなかった。当セッションは非昇格（Administrator ロールでないこと、whoami = `laptop-tnr06ftd\match` を確認済み）。
- したがって「`powercfg /requests` に当該プロセスが現れること」の確認は本計測では完了しておらず、管理者 PowerShell での再確認が必要。コード側の傍証としては、`SetThreadExecutionState` へ `ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED` を渡す実装（.NET 側 `PowerSavingHelper` と同一フラグ）と、Task 6 のガード状態遷移テスト合格があるが、これらは OS レベルで抑止が効いていることの直接証拠ではない。

## テスト結果（Task 2〜6）

TOOLCHAIN.md 手順（GNU + MinGW、検証用 RUSTFLAGS）で `cargo test` を再実行した結果: **27 passed / 0 failed**（lib 単体テスト 27件、`Running unittests src\main.rs` 0件、Doc-tests 0件。終了コード 0、実行時間 2.10秒）。

内訳（モジュール別）:

| モジュール | 件数 | 内容 |
|---|---:|---|
| `domain::quarter_hour`（Task 2） | 10 | 15分丸め・DST境界・オフセット保持 |
| `json_compat`（Task 3-4） | 6 | 既存JSON fixture読込、初回バックアップ |
| `upload_spike`（Task 5） | 9 | 残レジューム（308/Range）、応答分類、chunked送信（`#[tokio::test]` 1件を含む） |
| `os_windows`（Task 6） | 2 | `ExecutionStateGuard` の取得/解放/冪等性 |

なお `cargo test` の実行時に `.rsrc merge failure` の linker warning が出たが、テスト自体は全件合格である。MSVC 既定ツールチェインでの cargo test は本マシンでは `link.exe not found` で実行できない（TOOLCHAIN.md 既知の制約）。

## 所見

- インストーラサイズ: 同一前提（システムランタイム依存）では Tauri 版 NSIS 1,660,431 bytes（1.584 MiB）は現行版 Inno 4,202,650 bytes（4.008 MiB）より小さい。アプリ本体の導入後サイズでも、Tauri 単一 exe 4,916,224 bytes に対し現行版はアンインストーラ除き 12,738,035 bytes であった。
- 起動時間: ウィンドウ表示までの中央値は Tauri 135 ms（初回のみ 761 ms）に対し現行版 1,462 ms（初回 4,015 ms）で、Tauri が明確に速い。ただし Tauri 側はウィンドウハンドル出現時点の計測であり WebView2 のコンテンツ初期化完了を保証しないため、「操作可能になるまで」の差はこの計測より小さい可能性がある。
- メモリ: メインプロセス単体では Tauri が圧倒的に小さい（WorkingSet 中央値 29.8 MB vs 186.0 MB、Private 5.6 MB vs 97.9 MB）。ただし WebView2 子プロセスを含めたツリー単純合計では Tauri が WorkingSet 364.8 MB / Private 150.4 MB となり現行版を上回る（共有ページ二重計上を含む）。「Tauri は軽い」という主張はメインプロセス限定の評価であり、実効フットプリントの評価には共有メモリを差し引く測定（例: commit charge のアプリ別集計）が別途必要。
- 検証可能性: 本レポートの数値は GNU ツールチェイン＋検証用 RUSTFLAGS による release ビルドの値である。MSVC 既定ビルドはこのマシンではリンクできないため未測であり、MSVC ビルドでのサイズ・メモリ差異は不明（GNU 版は実行時ランタイム依存が同梱されず、バイナリサイズに大きな差が出る要因は小さいと考えられるが、これは推定であり実測ではない）。
- スリープ抑止は未確認（BLOCKED）。管理者シェルでの `powercfg /requests` 再確認が残作業である。
- 運用リスク: 検証用 MinGW 一式が計測途中で消失し再展開が必要であった事実に代表される通り、GNU+portable MinGW の検証手順は再現性が脆い。製品化判断には MSVC でのビルド確認が別途必要。

## ゲート判定（Task 8）

判定日: 2026-12-10。証拠基盤は本レポートの Task 7 実測（commit `72279ce` で記録）および Task 2〜6 のテスト結果である。

**判定: 続行**（後続プランの作成へ進む）

続行は後続フェーズのプラン作成を認める判断であり、未達・未測の項目を合格扱いするものではない。設計§4.2方式Bまたは§4.3方式Cへの差し戻しまでは不要と判断する。理由は次節の基準別判定のとおり、致命的な失敗の証拠はなく、未確認項目はいずれも「コードの失敗」ではなく測定条件（権限・ツールチェイン・測定手法）の制約、またはスパイク範囲外として明示された後続フェーズ検証であるためである。ただし下記「後続フェーズで閉じること」を満たすまでは、各項目を合格・確定として扱ってはならない。

### 基準別判定

| # | ゲート基準（設計§8 Phase 0） | 判定 | 証拠と留保 |
|---|---|---|---|
| 1 | JSONフィクスチャがRustで読み込めたか（Task 3） | **合格（スパイク範囲）** | Task 7 再実行の `cargo test` 27件合格の内訳として、`json_compat` は6件合格（既存JSON fixture読込、初回バックアップ）（「テスト結果」参照）。留保: これは読込側の最小モデルでの合格であり、未知フィールドは無視される。完全モデルによる双方向の書き戻し互換は未検証であり、Phase 1 で扱う。 |
| 2 | モックでの速度制限付きresumable送信とスロットル実効性が成立したか（Task 5） | **合格（モック範囲）** | `upload_spike` 9件合格（残レジューム308/Rangeの判定8件のゴールデンテストと、wiremockに対するchunked送信＋スロットルのテスト1件）（「テスト結果」参照）。留保: 実YouTubeプロトコルへの配線は行っていない。セッション開始、リダイレクト方針、308応答時のRangeによる位置再同期を含む実配線と実E2Eは Phase 2/3 の作業であり、本基準の合格を実送信の成立と読み替えてはならない。スロットルはチャンク境界で累積平均に追いつくために待機するもので初回チャンクと最終チャンクは無制限に送信されるため、正確なレート制御については Phase 3 で送信前スロットルとして再検証する必要がある。 |
| 3 | スリープ抑止が成立したか（Task 6/7） | **部分的検証（合格としない）** | ガードの状態遷移テストは2件合格し（「テスト結果」の `os_windows`）、ガード取得プロセスのログ傍証は得られた（「スリープ抑止の手動確認」: プロセスPID 15232の「guard acquired」ログと生存確認）。しかし `powercfg /requests` は権限不足（管理者権限が必要）でビフォア／保持中／アフターとも取得できず、OSレベルで抑止要求が登録されたことの直接証拠はない（同節および「所見」: スリープ抑止は未確認、BLOCKED）。コード側の傍証は `.NET` 側と同一フラグでの `SetThreadExecutionState` 実装とガード状態遷移テスト合格にとどまる。したがって本基準は「成立した」とは判定しない。 |
| 4 | 軽さ: インストーラとメモリで現行版を下回る見込みがあるか（Task 7の数値） | **見込みあり（断定はしない）** | インストーラは同一前提（両者ともシステムランタイム依存）で Tauri版NSIS 1,660,431 bytes に対し現行版Inno 4,202,650 bytes と小さい（「サイズ比較」「所見」）。メインプロセス単体では起動時間中央値135 ms vs 1,462 ms、WorkingSet 29.8 MB vs 186.0 MB、Private 5.6 MB vs 97.9 MB と Tauri版が大幅に小さい（「メモリと起動時間」「所見」）。留保: (a) WebView2子プロセスを含めたプロセスツリーの単純合計は WorkingSet 364.8 MB / Private 150.4 MB で現行版を上回り、順位が逆転する。ただし共有ページの二重計上を含むため実効フットプリントはこの単純合計より小さく、その実測は未了である。(b) Tauri版の数値はすべてGNUツールチェインのビルドであり、MSVCビルドは未測である。(c) 現行版インストーラは導入済み環境の既存生成物（framework-dependent配布）であり、検証済みCIの自己完結版生成物ではない。本基準は「見込みがあるか」を問うものであり、上記留保の下でも見込みありと判定するが、「Tauri版は軽い」ことの確定判定ではない。 |

判定の要約: 基準1・2はスパイク範囲で合格。基準4は文面どおり「見込み」の判定として満たす。基準3はOSレベルで未達（部分的検証）であるが、不達の理由は測定権限のBLOCKEDであり、API自体の失敗を示す証拠はない。方式の差し戻しを要する反証がないため続行とするが、基準3は合格に格上げせず、下記の残件として引き継ぐ。

### 後続フェーズで閉じること（合格扱いしない残件）

- 管理者PowerShellでの `powercfg /requests` 再確認（ガード保持中に当該プロセスが表示されること）。スリープ抑止を製品機能として使う段階（Phase 6）の出口条件とする。オーナーによる管理者確認はプラン作成と並行して実施できる。
- MSVC既定ツールチェインでのビルド確認と、MSVCビルドでのサイズ・メモリ再測（「所見」で未測と明記）。製品化判断の前に閉じる。
- WebView2共有ページを差し引いた実効メモリフットプリントの測定。「Tauri版は軽い」と断定する前に行う。
- 実YouTube resumable送信の配線と実E2E（Phase 2/3の出口条件）。
- 完全JSONモデルでの双方向互換検証（Phase 1）。

## モジュール処遇

| モジュール | 処遇 | 理由・引き継ぎ条件 |
|---|---|---|
| `domain/quarter_hour.rs` | **昇格** | ゴールデンテスト付き（10件: 15分丸め・DST境界・オフセット保持。「テスト結果」参照）のため、Phase 1の基盤として残す。 |
| `json_compat.rs` の最小モデル（`AccountListFile` / `TemplateListFile` と読込ローダ） | **種として残す** | 既存フィクスチャの読込は合格したが、未知フィールドを無視する最小モデルにすぎず完全モデルではない。Phase 1プランで完全モデルへ拡張する種として残し、現行の最小モデルのままで互換性が証明されたとはみなさない。 |
| `ensure_first_write_backup`（`json_compat.rs` 内） | **昇格** | 初回書き戻し前バックアップのテスト2件を含む `json_compat` 6件が合格している（「テスト結果」参照）。Phase 1以降の基盤として残す。 |
| `upload_spike.rs` | **再設計の素地として残す（現形のまま昇格しない）** | 使える形状があるため破棄とはしない。`evaluate_resume` はゴールデンテスト8件付きの判定ロジックであり Phase 3 へ持ち込める。`send_file_chunked` の送信ループ（chunk単位のPUT、`Content-Range`、308継続／200・201完了判定、累積送信バイト数に対するスロットル待ち）は Phase 3設計の素地として残す。ただし現形はモック検証用であり、そのままでは実配線に使えない: セッション開始POSTを含まない、308応答のRangeヘッダによる送信位置の再同期を行わない、デフォルトのリダイレクト方針では308＋Location応答を追従してしまう危険がある（本格配線では `redirect::Policy::none()` が必要）、同期ファイル読みとバッファコピーを前提とし、進捗イベント・キャンセル・キュー統括を含まない。Phase 3で再設計し、実E2Eで検証する。 |
| `os_windows::ExecutionStateGuard` | **昇格** | 状態遷移テスト2件合格（「テスト結果」参照）。同一スレッド制約は `!Send` のマーカーでコンパイル時に強制されており、`.NET` 側と同一フラグで `SetThreadExecutionState` を呼ぶ実装である。昇格はコード採用の決定であり、基準3のOSレベル効果検証の合格を意味しない（管理者確認が残る点は基準別判定3および上記残件を参照）。 |

> 注記（Phase 1 修正）: 上記の `json_compat.rs`（および同モジュール内の `ensure_first_write_backup`）は Phase 1 で削除され、`domain/` + `persistence/` に置き換わった（バックアップは `persistence/backup.rs`）。上記のモジュール処遇の記述は Phase 0 時点の歴史的記録であり、現行コードの所在を示すものではない。
