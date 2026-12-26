# 要件と実装・検証の対応

要件IDから実装ファイルと確認方法へ移動するための対応表です。変更の影響範囲を調べるときは、同じ行にあるコードとACの両方を追います。

## 先に押さえること

- 要件の意味は機能要件、受け入れ条件の意味は受け入れ条件と検証の資料が原稿です。
- この表は検査の入口です。個別のPASSや確認環境は[検証結果](11-acceptance-results.md)で確認します。
- 将来項目を、対応表だけで現行機能として扱いません。

## 要件と証拠を行き来する

![要件と証拠を行き来する](diagrams/requirements-map.svg)

例：OBS-01〜04は活動状態と観測のコード、AC-15〜18、Leanとの比較へつながります。通知クリックの実機確認は別の証拠です。

要件の意味は [機能要件](01-functional-requirements.md)、確認する振る舞いは [受け入れ条件](11-acceptance-and-testing.md)。下表は現在の実装と検査の入口を結びつける。初期のR0〜R3による分類を、現在の未実装状態とは扱わない。

| 要件 | 主な実装 | 検証の入口 |
| --- | --- | --- |
| PRJ-01〜02 | [プロジェクト](../crates/yoke-core/src/app/projects.rs)・[リポジトリ](../crates/yoke-core/src/app/project_repos.rs) | Rust結合テスト、AC-03 |
| TSK-01〜03 | [タスクの作成・変更・アーカイブ](../crates/yoke-core/src/app/projects.rs) | Rust結合テスト、AC-04。status変更の拒否とアーカイブを確認 |
| SES-01〜07 | [CLI検出](../crates/yoke-core/src/adapters/probe.rs)・[起動](../crates/yoke-core/src/app/sessions.rs)・[PTY](../crates/yoke-core/src/adapters/pty.rs) | fixture CLIの結合テスト、AC-05〜12。IME等はmacOS実機で別に確認 |
| OBS-01〜04 | [活動状態](../crates/yoke-core/src/domain/activity.rs)・[観測](../crates/yoke-core/src/app/observe.rs) | reducer・hook fixture、AC-15〜18。[LeanのFV-A01〜14とRustとの比較](../verification/lean/README.md)で状態・承認要求の対応付け・解消・遅延通知を検証。通知クリックは実機確認 |
| GIT-01〜04 | [Gitアダプタ](../crates/yoke-core/src/adapters/git.rs)・[作業フォルダ](../crates/yoke-core/src/app/units.rs) | 一時Gitリポジトリの結合テスト、AC-13〜14 |
| USG-01〜06・DSH-01〜03 | [usage判定](../crates/yoke-core/src/domain/usage.rs)・[表示用集計](../crates/yoke-core/src/app/usage.rs) | Rust・Webのテスト、イベントSchema、AC-19〜26 |
| MEM-01〜04 | [知識の保存・配置](../crates/yoke-core/src/app/knowledge.rs)・[原子的保存](../crates/yoke-core/src/adapters/filesystem.rs) | Rust結合テスト、AC-27〜31 |
| SKL-01〜05 | [スキル管理](../crates/yoke-core/src/app/skills.rs)・[検証](../crates/yoke-core/src/domain/skill_check.rs) | Rust・Webのテスト、AC-32〜35・37 |
| PRO-01〜02 | [エージェント](../crates/yoke-core/src/app/profiles.rs)・[設定解決](../crates/yoke-core/src/domain/profile.rs) | Rust・Webのテスト、AC-36 |
| ORC-01〜08 | [判定](../crates/yoke-core/src/domain/execution.rs)・[ゲート](../crates/yoke-core/src/domain/gate.rs)・[管理実行](../crates/yoke-core/src/app/executions.rs)・[制御口](../crates/yoke-core/src/app/control/executions.rs)・[画面](../src/features/executions/ExecutionPanel.tsx) | 純粋関数・DB・架空の CLI の結合テスト、Web のテスト、EX-01〜11。Claude Code の実モデル1件と、模擬 CLI を使った WKWebView・Tauri IPC の操作を別々に確認 |
| SYS-01・SYS-03 | [DB](../crates/yoke-core/src/persistence/db.rs)・[保守](../crates/yoke-core/src/app/maintenance.rs) | DB移行・保存・復旧テスト、AC-28〜29・40・42 |
| SYS-02・SYS-04 | [IPC](../src-tauri/src/lib.rs)・[受信口](../crates/yoke-core/src/adapters/ingest.rs)・[制御口](../crates/yoke-core/src/adapters/control.rs) | 権限・入力検証のRustテスト、AC-38〜39。秘密値の保存は提供しない |
| SYS-05〜06 | [明示デモ](../crates/yoke-core/src/app/demo.rs)・[終了](../src/app/quit.ts) | Web・Rustテスト、AC-02・10〜12・43 |
| 文書と公開ソース | [文書検査](../tools/checks/validate_package.py)・[Markdown検査](../tools/checks/check-markdown.mjs)・[公開候補検査](../tools/release/check-public.mjs) | `check:docs`・`test:tooling`・`check:public`、AC-44 |

GIT-05・MEM-05・SKL-06などの将来項目は、採用して実装したもの以外を現行機能として案内しない。検証結果は [検証結果](11-acceptance-results.md) と日付付きのADRに記録し、fixture・実CLI・macOS実機の別を明記する。
