# スキルと実行プロファイル

スキルは作業の手順、エージェントは働き方と実行設定です。起動時には選んだ設定と知識を解決し、その時点の内容をセッションのsnapshotとして残します。


![エージェントの振る舞いの例と、起動に使う設定](screenshots/2026-12-20-agents.jpg)

写真は2026-12-20撮影の架空データです。操作と状態の定義は対応する画面設計書を参照してください。
## 先に押さえること

- SKILL.mdと補助ファイルをひとまとまりとして検査・配置します。検査でスクリプトは実行しません。
- エージェントの振る舞い、プロジェクトの決まり、選んだ知識・スキルを別々に管理します。
- 後から設定を編集しても、起動済みセッションのsnapshotを暗黙に変えません。

## 手順と働き方を組み合わせる

![手順と働き方を組み合わせる](diagrams/skill-agent.svg)

例：レビュー担当へテスト手順のスキルを持たせても、「誰がどう進めるか」と「どうテストするか」の原稿は分けて保てます。

## スキルの原本と構造

SkillはSKILL.mdと任意のscripts/references/assets等を持つディレクトリ。ネイティブCLIの形式に従う。アプリは実行する能力を独自に保証するのではなく、配置・互換性・利用履歴を管理する。

source_kindはmanaged/native_reference/vendor。vendor/組織管理/アカウント同期は既定で読取専用。ローカルキャッシュの編集をクラウド原本の更新と表示しない。

アプリ管理スキルはversion付きのbundleとして保持し、配置先へのコピーとhash manifestを記録する。複数CLIへ同じsource版を配る場合も、対象ごとのDeploymentを作る。

## 一覧・編集

名前、description、タグ、用途、対応CLI、source path、現在版、配置先、enabled状態を表示。本文と補助ファイルを編集でき、変更前後の差分を見られる。

構造検査ではfrontmatterの構文、name/descriptionの必須項目、対象CLIの制約、参照先の存在、bundleのルート外参照を検査する。補助スクリプトを検査のために実行しない。

同名スキルを自動mergeしない。sourceと配置先を併記して衝突を表示。未知のメタデータは保持し、対象CLIでの非対応を診断する。互換性のための変換が必要なら、変換差分を表示する。

## フォーマットの例

以下は説明用であり、配布用の実スキルではない。

```markdown
---
name: project-review
description: このプロジェクトの変更を、規約とテスト結果に照らしてレビューする。
---
変更差分、関連する規約、実行済みテストを確認し、根拠のある指摘を報告する。
```

共有標準の範囲とCLI固有拡張を分ける。allowed-tools等をアプリ全体の強制的な権限制御と同一視しない。Claude固有のhooks/context/agent等がCodexでも同じ挙動になるとは仮定しない。

## 有効化と配置

- Codex等にdisable設定がある場合は対応設定を利用し、原本を削除しない。
- CLIが直接disableできない場合、アプリ管理の配置コピーをnative探索対象から外す方式を選べる。原本を退避/削除する前提にしない。
- 現在配置されているものがアプリ管理コピーであることをhash manifestで確認してから変更する。
- 外部編集された配置コピーを検出したら競合。勝手にsource版で上書きしない。
- ディレクトリコピーは相対パスを保ち、symlink/../によるルート外書込を防ぐ。renameを含む原子的置換と復旧手順を実装する。
- 実際の読込タイミングはCLI版に依存する。必要時にreload/restartの案内を表示する。

### 必要な手順で読む資料（DEC-20261226-task-orchestration）

本文に `yoke-ref:<知識のID>` を書くと、管理実行の担当が、その手順になったときに `yoke-cli execution read --asset <ID>` で読む。「参照を挿入」でカーソル位置に入れられる。本文は写さない。開始時に ID と版を確かめ、消えた・変わった資料は理由を返す。通常の起動では自動で読まれない。

## 利用と評価

利用履歴はCLIの公式イベント等で根拠がある場合のみinvokedとして記録する。名前が端末に表示された、一覧に存在した、配置した、の3つを実行履歴にしない。

session/run/native呼出ID、skill ID、版、時刻、取得元を保持。呼出時に版を決められなければ不明とし、現在の版を過去に遡って割り当てない。

usageや所要時間との関連は参考分析。同じ課題・条件の評価セットを作るまでは、スキル単独の効果や品質を断定しない。V1は構造検査と履歴まで、実行評価はP2。

## ツール（DEC-20261202-tools-and-library）

AIが使うスクリプト・OpenAPIのファイルへの参照。id、name、kind（script・openapi・other。中身から決める）、purpose（いつ使うか）、usage（呼び方）、sourcePath、revision。原本は元の場所のファイルで、yoke は写し・編集・実行をしない。API の認証情報も持たない。

エージェントに持たせると（`toolIds`）、起動時の指示に名前・種類・用途・呼び方・場所だけを入れる。中身は入れない。実行と読み取りの許可は CLI の確認のまま（`--add-dir`・`--allowedTools` を足さない）。ファイルがない・アーカイブしたものは渡さず、起動の確認に理由を出す。

## Profile

id、name、adapter、model、extraArgv、knowledgeIds、skillIds、toolIds、workingDirectoryPolicy、integrationSettings、cliContext、autocompactTokens、revision、secretReferences、instructions・icon・summary（いずれも任意）を持つ。

`autocompactTokens`（DEC-20261205-auto-compact-threshold）は自動で圧縮する量（トークン）。なければ設定 `autocompactTokens` の既定、0 は CLI の既定（渡さない）。Claude Code は `--autocompact <n>`、Codex は `-c model_auto_compact_token_limit=<n>`。

`cliContext`（DEC-20261128-agent-only-knowledge）はCLIが自分で読み込む文脈：`selected`（選んだ知識・スキルだけ。項目のない保存済みの設定はこれとして読む。Claude Code の CLAUDE.md・個人とリポジトリの設定・MCP・auto memory を読み込まない）、`project`（新しいエージェントの既定。DEC-20261219-agents-behavior-knowledge-project。作業フォルダと親フォルダの CLAUDE.md・ルール、リポジトリの設定（許可・hooks を含む）とスキルは読み込む。ホームの `~/.claude/CLAUDE.md` とルールも親フォルダとして読まれる。DEC-20261205-context-estimate-and-measure で確認）、`all`（CLIのまま）。エージェントなしの起動は設定 `agentlessCliContext` の値（既定 `project`。DEC-20261212-agentless-repo-settings）。Codex は絞れない。

**役割の分け方**（DEC-20261219-agents-behavior-knowledge-project）：プロジェクトの決まりは CLAUDE.md、手順は `.claude/skills`、人に見せない自分だけの決まりはライブラリのルールの「常に渡す」に置く。エージェントは働き方と話し方を決め、`knowledgeIds`・`skillIds`・`toolIds` は、別のプロジェクトへ連れて行っても要るものだけに使う。

画面上の名前は「エージェント」（DEC-20261127-agent-role-instructions。内部名・IPC・DBは profile のまま）。`instructions` は役割の指示（エージェントごとのAGENT.mdにあたるMarkdown、20,000字まで）で、起動時に選択した知識と合わせてそのセッションだけへ渡す（Claude Code：`--append-system-prompt`、Codex：`-c developer_instructions=<TOML文字列>`）。リポジトリのCLAUDE.md・AGENTS.mdへは書き込まない。

`icon`（絵文字や短い文字、8文字まで・空白なし）と `summary`（1行・100文字まで、例「差分のレビュー用」）は見分けるための情報で、起動したエージェントの表示（タブ・ペイン・一覧）に添える。エージェントごとの経歴（起動した実行の一覧と、起動回数・タスク数・最初/最後の起動）は、セッションの起動時snapshotの `profileId` から集める（DEC-20261127-agent-icon-and-bio）。

例：「実装用」「レビュー用」「調査用」。起動時に対応CLIの機能へ解決し、unsupported項目を隠さず表示する。権限はCLIの正式な設定で選び、単なるMarkdownルールで代用しない。

起動時の解決結果と選択した知識/スキルの版をSessionへsnapshot保存する。後からprofileやskillを編集しても、そのセッションが新しい版で始まったと表示しない。

プロファイルのskill選択が、既存のユーザースキル全体の非表示を意味するとは限らない。選択したスキルは、Claude Code では起動時に `--plugin-dir` でそのセッションだけに読み込む（`yoke-agent:<名前>`。DEC-20261128-agent-skills-per-session）。セッション単位で読み込めないCLI（Codex）では、配置したスキルだけが使われる。厳密なallowlist/隔離ができないCLIでは、選択外を禁止したと表示しない。

## 将来拡張

MCP接続先、エージェント定義、hook preset、スキル配布/共有、署名/更新チャネルは別adapterへ拡張できる。V1は既存CLIのMCP設定を保持し、任意JSONの編集だけで完全な接続管理機能があるように見せない。
