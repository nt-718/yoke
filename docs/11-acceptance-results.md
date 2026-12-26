# 受け入れ条件の検証結果

[受け入れ条件](11-acceptance-and-testing.md) ごとに、どの環境で何を確認したかを示します。結果が変わったら、その行を直します。表の多くは2026-11の初期開発で確認した内容です。後の変更の確認と未確認は、各判断記録にあります（`npm run decisions -- --unverified <語>`）。

![対象に合う証拠を選ぶ](diagrams/verification-layers.svg)

## 環境

- OS / CPU：macOS 15.4.1（24E263）/ Apple Silicon arm64
- Node / package manager：Node 24.4.1（`.node-version`）/ npm 11.4.2（`package-lock.json`）
- Rust / Tauri：Rust 1.100.0（`rust-toolchain.toml`）/ Tauri 2.12、@tauri-apps/cli 2.12
- Claude Code：2.1.248（`~/.local/bin/claude`、ネイティブバイナリ）
- Codex：codex-cli 0.148.0（`/opt/homebrew/bin/codex`）
- 実CLI認証/契約：Claude Code＝サブスクリプション（status lineにrate_limitsあり、OTelに `user.account_uuid` あり）。Codex＝ChatGPT plus（app-serverで確認）

## 受け入れ条件（docs/11）

区分：**実機**＝macOS上で実CLIまたはGUIを操作、**fixture**＝fixture CLI／fixtureイベントを使った結合テスト、**unit**＝ドメイン単体テスト。PASS/FAIL/BLOCKED/NOT_TESTED。

| ID | 結果 | 区分 | 証拠・未検証事項 |
| --- | --- | --- | --- |
| AC-01 | PASS | 実機 | `npx tauri dev` で起動し、全画面（ダッシュボード/プロジェクト/Usage/メモリ・ルール/スキル/プロファイル/設定/タスク/セッション）へ移動してアクセシビリティツリーで表示文言を確認。`npm run build` でyoke.appを生成。新しいMacでのクリーンインストールは未実施 |
| AC-02 | PASS | 実機 | 実データモードの空状態で稼働0・トークン/費用「未取得」、架空値なし |
| AC-03 | PASS | fixture | （DEC-20261126-project-repository-listで「1つのプロジェクトに同じ実体のリポジトリを二重に追加しない」へ読み替え：symlink経由の追加はskipped、`project_with_selected_repos_…`）。symlink経由の再登録が同じIDを返す。稼働中は登録解除を拒否、解除後も作業ファイルと.gitが残る、再登録で復帰（`e2e_tests::fixture_claude_session_end_to_end`、`unregister_keeps_files_…`） |
| AC-04 | PASS | 実機＋fixture | 実Claudeで応答終了・/exit後もタスクは「作業中」のまま |
| AC-05 | PASS | 実機＋fixture | 空白・日本語・`(x)&y` を含むパスで起動（PTY単体、結合テスト、GUI「GUI確認 プロジェクト」）。引数配列で起動しシェル展開しない（`$HOME` がそのまま渡ることを確認） |
| AC-06 | PASS（2並行）/ NOT_TESTED（5並行） | fixture | 2つのPTYを同時に起動して出力が混ざらないことを確認。GUIで5セッションを切り替える実機確認は未実施 |
| AC-07 | 一部PASS | 実機 | 日本語IME：変換中のEnterは確定のみでCLIへ送られないことをGUIで確認。絵文字/全角の出力はPTY単体テスト。Ctrl-C・矢印・貼付・リサイズのGUI手動確認は未実施（NOT_TESTED） |
| AC-08 | PASS（設計）/ 専用テストなし | unit | PTY出力はバイト列のままxtermへ渡し、文字列化しない。約3MBの出力が欠落なく届くことを確認。UTF-8分割の専用テストは未作成 |
| AC-09 | 一部PASS | 実機 | 異常終了：信頼確認で「No」→終了コード1を注意事項として表示。未導入：CLI診断画面の案内。未認証の実機確認は未実施 |
| AC-10 | PASS | 実機＋unit | 停止で子プロセス（sleep）が残らない。GUIの「停止して終了」でfixture CLIが停止 |
| AC-11 | PASS | 実機＋fixture | アプリ再起動後、稼働中だったrunは「管理外（再起動前）」。生存PIDはkillせず注意事項のみ |
| AC-12 | PASS | 実機 | 閉じるボタン→ウィンドウ非表示でアプリとCLI（PID確認）は継続。⌘Qで稼働run一覧の確認ダイアログ、キャンセルで継続、「停止して終了」でCLI停止後に終了 |
| AC-13 | PASS | fixture | 未追跡ファイルのあるworktreeは削除を拒否、解消後に`git worktree remove`（--forceなし） |
| AC-14 | PASS | fixture＋実機 | staged/unstaged/untracked/binary/日本語・空白パス、比較基準（起動時HEAD・既存変更を含む旨）をGUIで表示 |
| AC-15 | PASS | 実機＋unit | 実機で既存hooks（8件）とyokeのhooksが併存（Stop hook 0/2）。設定ファイルは無変更。既存status lineはwrap、既存OTel設定があれば計測を止めて警告 |
| AC-16 | PASS | 実機 | 実Claudeで PermissionRequest→承認待ち（`tool:toolu_…`）→承認→PostToolUseで解決→Stop→応答終了 |
| AC-17 | PASS | unit | 無出力・idle通知で完了/承認待ちにしない（reducerは時間入力を持たない） |
| AC-18 | 一部PASS | fixture | 承認待ち時にrun ID付きで通知を発行（結合テスト）。受信箱/注意事項のクリックで該当セッションへ移動。macOS通知のクリック遷移は実機未確認（NOT_TESTED） |
| AC-19 | PASS | fixture＋実機 | 同じイベント・同じOTLPリクエストの再送で増えない。raw削除後もreceiptで拒否 |
| AC-20 | PASS | unit＋fixture | 1200→1500で1500、遅延した古い値は無視、新epochは別系列（合計1750＝expected-results.json） |
| AC-21 | PASS | unit＋実機 | 入力全体へcache・reasoningを二重加算しない。実機で入力全体は3種が揃ったときのみ導出 |
| AC-22 | PASS | fixture | account bucket 10000は日別投影へ入れず、ローカル1750と合算しない |
| AC-23 | PASS | 実機 | 未取得は「未取得/—」、CLI報告の推定費用、context率と利用枠を別表示 |
| AC-24 | PASS | unit | Asia/Tokyoは15:00Z境界、New Yorkの夏時間23/25時間、Santiagoの0時欠落 |
| AC-25 | PASS | unit＋実機(デモ) | 取得から15分経過またはreset後はstale、同じ枠で各閾値1回 |
| AC-26 | PASS | 実機 | Codexの利用枠はアカウント単位でのみ表示し、PTYのrunのusageは「V1未対応」。PTYとの紐付けは「未確認」と表示 |
| AC-27 | PASS | fixture | 種類・範囲・タグ・出典・確認状態・版履歴、FTS5（trigram）で日本語の部分一致検索 |
| AC-28 | PASS | fixture | 外部編集後の古いhashでの保存はCONFLICT、原本は保持、3者比較用の旧/現を返す |
| AC-29 | PASS | unit＋fixture | managed block外の内容とCRLFを保持、マーカーの欠落/重複/入れ子で保存停止 |
| AC-30 | PASS（deployed）/ 読込確認は実機未観測 | fixture | 反映は「配置済み」。read_confirmedはInstructionsLoadedの根拠がある場合のみ（実機で発生を未確認） |
| AC-31 | PASS | fixture | native参照の解除後も原本ファイルが残る |
| AC-32 | PASS | fixture | 構造チェックでscripts/を実行しない（実行されたら作られるファイルが存在しないことを確認） |
| AC-33 | PASS | unit＋fixture | 未知キーの保持と非対応表示、同名衝突の表示、vendor/読取専用の編集拒否 |
| AC-34 | PASS | unit＋fixture | ルート外symlink・`..` を含むbundleは配置しない |
| AC-35 | PASS | fixture | 外部変更された配置コピーは外さない・上書きしない。配置を外すとコピーはアプリ管理領域へ移動し原本は残る |
| AC-36 | PASS | fixture | 起動後にプロファイルを編集してもセッションのsnapshot（model・revision）は変わらない |
| AC-37 | PASS | fixture | 未登録スキルの呼出はskill_id/版を補完しない。版は配置コピー/原本のhash一致時のみ |
| AC-38 | PASS（レビュー＋テスト） | fixture | run tokenは起動プレビュー・保存する連携情報に含めない（envのキー名のみ）。DB本文・診断ログへ秘密値を書かない |
| AC-39 | PASS | unit | 受信口はOrigin付き要求・Host不一致・トークンなし/不正・過大payloadを拒否。WebViewは限定コマンドのみ、CSP設定 |
| AC-40 | PASS | fixture | DB＋管理本文を同世代でbackup、復元で外部原本を上書きしない、復元前の状態を退避 |
| AC-41 | PASS | 実機＋unit | 画面移動・WebViewのモジュール再読込でCLIは継続し、再購読で直近出力を再表示。ack連動のbounded queueで約3MBを欠落なく転送 |
| AC-42 | 一部PASS | fixture | raw削除後もreceiptで再送拒否・日別投影は残る。保持期間ジョブのwatermark処理の専用テストは未作成 |
| AC-43 | PASS | 実機 | Codexは詳細観測なしでPTY起動・停止が動作 |
| AC-44 | PASS | — | 本ファイルとdocs/13に未検証事項を明記 |

### 管理実行（DEC-20261226-task-orchestration、2026-12-26）

macOS 15.4.1、Rust 1.100.0、Claude Code 2.1.358、codex-cli 0.172.0。「結合」は架空の CLI を PTY で動かす Rust のテスト、「画面」はヘッドレス Chrome を本物の yoke-core と架空の CLI につないだ手動の操作。追加検証では、Claude Code の実モデルと開発版の画面を別々に動かした。

- 実モデルは一時プロジェクトで yoke-core から1件だけ実行した。初回のフォルダ確認で停止後、同じ管理実行を再開。プレイブックの1工程を担当に委任し、商品表を提出、列検査を通過して親が報告した。表記と数量の正しさはテスト側で確認した。列検査の保証範囲は列の存在と行の有無まで。
- 開発版は一時データと模擬 CLI を使用。WKWebView に実装したコンポーネントを読み込み、Tauri IPC を通して操作した。「新しい作業」からプレイブックを選んだ直接起動と、開始ダイアログからの起動を別々に通した。参照の挿入、質問表示と回答の送信（IPC）、計画承認、最終差し戻し、第4版の承認、報告表示、一時停止と再開、取り消しを確認した。

| ID | 結果 | 確認した方法 | 内容と残り |
| --- | --- | --- | --- |
| EX-01 | PASS | 結合・DB・画面 | リポジトリのないプロジェクトで開始。開発版で質問を表示し、回答送信後に計画の承認まで続行 |
| EX-02 | PASS | DB・unit | 前の形の読み書き、標準の6件、写しの不変、v24 からの移行。必須レビューの統合・観点の変更・必要な工程の省略を拒否 |
| EX-03 | PASS | unit・DB | 版が変わると証拠と承認が無効になり、判定し直すまで完了できない。レビュー担当自身のファイルの変更も検出し、再提出後に完了 |
| EX-04 | PASS | 結合・DB | 申告・終了・Markdown の編集では完了にならない。終わっていない管理実行のタスクはアーカイブできない |
| EX-05 | PASS | 結合 | 親・担当・別の会話・トークンなしを拒否し、監査に残す |
| EX-06 | PASS | DB・結合・画面 | 承認待ちの保持、前の版への回答の拒否、担当の停止、最終差し戻し先の選択と再承認 |
| EX-07 | PASS | DB・結合 | 再送・同時更新・予約だけで落ちたとき・上限 |
| EX-08 | PASS（Claude Code） | 結合・実モデル | 模擬 CLI で初期指示に本文が入らず、取得不能時に拒否することを確認。実モデルの取得履歴は担当の表記ルール1件だけ。無関係な地図のメモリは取得なし。Codex の実モデルは未確認 |
| EX-09 | PASS | 結合・画面 | 親には成果物の版・要約・理由だけが戻る |
| EX-10 | PASS | 画面・DB | 日英の表示、停止の理由、判定の根拠、バックアップからの復元 |
| EX-11 | PASS | 結合・画面・実モデル | 完了 → 報告。親が出したメモリは候補のままで、保存は人が決める |
| EX-12 | 一部 | DB・結合・画面 | 件数・ホーム・サイドメニューと、まとめ役の会話に重ねた決める画面への移動（DEC-20261226-work-sheet）、上限に達したまとめ役の検出と再開を、架空の CLI とヘッドレス Chrome で確認。実アプリの macOS の通知は未確認 |
| EX-13 | 一部 | unit・結合・画面 | 問いの形の検査、本物の yoke-cli を通した提出、選んだ答えが次の担当に届くことを確認。実モデルの問いの質は未確認 |

## 実データ確認（docs/11「必須の実データ確認」）

`crates/yoke-core/examples/real_check.rs`（yokeのコアをGUIなしで動かすハーネス）で実施。作業フォルダはこのセッション用の一時フォルダ。

| 日時(JST) | CLI | 操作 | 結果 |
| --- | --- | --- | --- |
| 2026-11-25 16:54 | Codex 0.148.0 | PTY起動→停止、読み取り専用app-serverでアカウント取得 | PASS。ChatGPT plus、5時間枠0%・7日枠27%を取得。runのusageは「V1未対応」 |
| 2026-11-25 16:57 | Claude Code 2.1.248 | 信頼確認で既定のEnter | 既定選択が「No, exit」のため終了コード1。yokeは異常終了として注意事項化（DEC-20261125-workspace-trust） |
| 2026-11-25 16:59 | Claude Code 2.1.248 | 信頼確認でYes→「hello.txtを作成」→/exit | PASS。hooks（SessionStart/…/Stop/SessionEnd）・status line（context 4%/1M、CLI報告$0.478、5時間枠22%）・OTel（入力1,420/キャッシュ読取89,085/書込44,760/出力307、CLI報告$0.503）を受信。終了コード0、タスクは作業中のまま。能力が実受信でtrueに更新 |
| 2026-11-25 17:01 | Claude Code 2.1.248 | 同じ会話を`--resume`＋`--permission-mode manual`→Bash実行を依頼→承認 | PASS。承認待ち「Bash: touch approved.txt」→承認→応答終了→/exit。同じsessionに新しいrun |

モデル呼出は合計3回程度（短い依頼2件）。

## GUI確認（`YOKE_DATA_DIR` で分離したデータ、fixture CLI）

| 日時(JST) | 操作 | 結果 |
| --- | --- | --- |
| 17:15 | タスク→エージェントで作業開始→起動内容を確認→起動 | 起動プレビュー（実行ファイル・引数・cwd・比較基準・連携・能力の解決）を表示し起動 |
| 17:16 | セッション画面 | 承認待ちカード「Bash: npm test」、context 13%、CLI報告$0.050、端末に出力を表示（スクリーンリーダー公開で確認） |
| 17:17 | 端末へキー入力（日本語IME有効） | 変換中のEnterは確定のみ。次のEnterで行が送られ、応答終了へ遷移、承認待ちカードが消える |
| 17:20 | アプリ再起動 | 前回のrunは「管理外（再起動前）」、端末は「このアプリ起動中には存在しません」と表示 |
| 17:22 | ウィンドウを閉じる/⌘Q | 閉じてもアプリとCLIは継続。⌘Qで確認ダイアログ→停止して終了でCLI停止 |

## 未実装・未検証（V1の残課題）

- **Keychain**（SYS-02）：yokeは秘密値を保存しない設計のため、Keychainへの任意登録と起動時の注入は未実装。必要ならCLI側の認証を使う。
- macOS通知のクリック遷移、Dockからの再表示、5セッション同時の実機性能、Ctrl-C/矢印/貼付/リサイズのGUI手動確認、未認証CLIの導線の実機確認。
- InstructionsLoadedによる読込確認、Skillツールhookによるスキル呼出記録の実機確認（fixtureのみ）。このため実CLIでスキルが「読み込み確認済み」になることは未確認。
- 編集中の下書きはアプリの実行中だけ保持（終了前に確認。強制終了・クラッシュ・モード切替の再読込では失われる）。
- テーマ（DEC-20261126-themes）・プロジェクトのリポジトリ（DEC-20261126-project-repository-list）のGUI実機操作（作成・起動・リポジトリごとの差分・片付け・リポジトリの追加/外す）。Backlog課題の取得はしない（TASK.mdには課題キーだけ）。
- 最初のメッセージ（DEC-20261126-request-as-first-message）：実CLIをPTYで起動したときに、信頼確認の後に引数のメッセージが送られることは未確認。Codexの `--` の扱い、起動ダイアログ・作成して開始のGUI操作も未確認。
- 活動履歴（DEC-20261126-activity-history-per-request）：実機のTauriでの表示、Codexの会話ログでの表示は未確認。
- 課題から作業を始める（DEC-20261127-start-from-issue）：実際の課題での取得とAIの提案の質は未確認。AIは既存のプロジェクトから選ぶだけ（新しいプロジェクトは作らない）。Claude Codeだけ（Codexは非対応）。
- 自動化（DEC-20261127-automations）：yokeを終了している間は動かない（launchd等へは登録しない）。実CLIへの依頼の送信は未確認。編集中の内容は画面を移動すると失われる。
- yokeの仕様をAIに理解させる（memoの項目3）：保留。
- CSV出力・自動知識抽出・スキル評価はP2（対象外）。
