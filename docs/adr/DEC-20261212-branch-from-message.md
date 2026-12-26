---
status: accepted
date: 2026-12-12
amended-by: [DEC-20261223-message-action-bar]
related: [DEC-20261126-chat-view]
---

# DEC-20261212-branch-from-message：選んだ発言までの会話をテキストで引き継いで分岐する

## Context and Problem Statement

memo.md の「チャットを途中から分岐できるように」を実装する依頼。CLIの履歴をそのまま再開すると、選んだ発言より後の内容も含まれる。Claude CodeとCodexをPTYで動かす構成を維持し、途中の地点を確実に区切る必要がある。

## Considered Options

CLIの履歴全体を `fork` / `--fork-session` で再開する案は、選択地点より後の会話まで含む。履歴ファイルを独自に複製・短縮する案は、Claude CodeのUUID・親子関係・圧縮・メタデータの処理とCodexの履歴形式を継続的に追う必要があり、今回の共通機能には採らない。今後CLIがPTYで使える選択地点付きの分岐を安定して公開した場合は、アダプタ単位で追加できる。

確認した公式資料：[Claude Code CLI reference](https://code.claude.com/docs/en/cli-reference)、[Agent SDK TypeScript reference](https://code.claude.com/docs/en/agent-sdk/typescript)。SDKの `forkSession` は別の機能で、今回のPTY起動には導入しない。

## Decision Outcome

採用：「選んだ発言までの会話をテキストの下書きにして、新しいセッションの最初のメッセージとして渡す」。理由：CLIの履歴をそのまま再開すると、選んだ発言より後の内容も含まれるため。

ユーザーの発言・アシスタントの返答に「ここから分岐」を付ける。選んだ表示項目を含む地点までの発言を、役割付きのJSON Linesで引用する下書きを作る。CLI固有の履歴ファイルを書き換えず、編集したテキストを既存の `session_plan_launch`・`session_launch` で新しいセッションの最初のメッセージとして渡す。Claude Code・Codexの両方に対応し、分岐時のCLIの変更も可能にする。

**範囲**：バックエンドでrunと表示項目IDを照合する。同じCLIレコードに複数のテキストブロックがあるときも、選んだ表示項目で区切る。ツールの結果は後の行で過去の項目に付くため、結果・入力・思考・システム行は引用に含めない。画像とCLI内部の状態も含めない。この制約は起動前の画面とAIへ渡す本文に示す。最新の引き継ぎメモや現在のGit差分から下書きを作らず、後続の会話が混入することを防ぐ。

**量**：会話部分を16,000文字以内とし、最初のメッセージ全体の上限20,000文字に編集・追記の余地を残す。古い発言から省いて連続した末尾を保つ。選んだ発言だけで上限を超える場合は先頭と末尾を残して中間を短縮する。JSONのエスケープを含む文字数で制限し、省略・短縮の件数、画像の枚数、ログの読み込み範囲外を画面に出す。作業場所・開始時刻でログを推定した場合も明示する。

**起動**：同じタスク・作業フォルダを共有し、元のセッションは停止しない。ファイルを過去の状態へ戻さない。分岐元が表示されていれば右に並べ、ペインの上限や分岐元を閉じた場合は新しいタブを使う。二重実行を防ぎ、起動失敗時は編集内容を保つ。同じCLIなら今も使える元のエージェントを引き継ぎ、CLIを変えるときは `profileId: null` を明示する（DEC-20261212-handoff-between-clis）。

**来歴**：schema v20 の `session_forks` に分岐元のrun・表示項目を記録し、分岐先の見出しから元のチャットを開けるようにする。CLIが別のCLIを起動したプロセスの親子関係 `runs.parent_run_id` と区別する。resumeとは併用せず、別タスク・別フォルダへ分岐元を誤って結び付けない。本文は既存の初回メッセージと同じく起動までメモリに保持し、計画のJSONには保存しない。

### Consequences

- 悪い点：ツールの結果・入力・思考・システム行、画像とCLI内部の状態は引用に含めない（起動前の画面とAIへ渡す本文に示す）。
- 悪い点：ファイルは過去の状態へ戻さない。

### Confirmation

確認結果は `IMPLEMENTATION_STATUS.md` のDEC-20261212-branch-from-messageに記録する。画面の全460件、Rustの全workspaceで411件（失敗0件・既存の2件ignored）が成功。画像の省略枚数・Codexを分岐元にする結合テストも含む。Rust全体は手動承認を受けて実行し、保留していた検証を完了した。

画像やツールの結果など、続行に必要な内容があれば利用者が下書きに追記する。長い履歴・圧縮前の会話の完全な再現、ファイルの巻き戻し、CLI内部の状態の複製には対応しない。

## Pros and Cons of the Options

### CLIの履歴全体を `fork` / `--fork-session` で再開する

- 悪い点：選択地点より後の会話まで含む。

### 履歴ファイルを独自に複製・短縮する

- 悪い点：Claude CodeのUUID・親子関係・圧縮・メタデータの処理とCodexの履歴形式を継続的に追う必要がある。

## More Information

- 関連：DEC-20261126-chat-view・DEC-20261205-continue-in-new-session・DEC-20261212-handoff-between-clis
