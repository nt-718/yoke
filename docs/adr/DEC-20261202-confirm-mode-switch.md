---
status: accepted
date: 2026-12-02
amends: [DEC-20261125-claude-integration, DEC-20261202-switch-model-and-mode]
---

# DEC-20261202-confirm-mode-switch：権限モードの切り替えの着地を、CLIが知らせるモードの変化で確かめる

## Context and Problem Statement

ユーザーの依頼：「モード切り替えの問題も直してください」。DEC-20261202-plan-approval-in-chat の確認中に、チャットからの権限モードの切り替え（DEC-20261202-switch-model-and-mode）が Claude Code 2.1.332 では成功しないことが分かった。DEC-20261202-switch-model-and-mode は Shift+Tab を1回押すごとに、会話ログの `permission-mode` 行で着地を確かめるが、2.1.332 は Shift+Tab でモードを変えてもこの行を書かない。そのため、1回押したあと「切り替えを確認できませんでした」で止まっていた（CLIのモードは変わっている）。

確認したこと（Claude Code 2.1.332。モデル呼び出しは使わず、ローカルの偽 Messages API と PTY）：
- Shift+Tab でモードは変わる（画面の「accept edits on」「plan mode on」）が、会話ログには6秒待っても行が増えない。CLIの中では、モードはメモリ（`currentSessionPermissionMode`）にだけ入り、会話ログへは「セッションの情報をまとめて書き直す」とき（起動・再開・圧縮・一定量の追記・終了）にだけ書かれる（インストール済みの本体の文字列で確認）。
- hooks には、モードの変化を知らせるイベントがない（2.1.332 のイベント一覧で確認）。status line は Shift+Tab のたびに約0.4秒後に呼ばれるが、JSONにモードはない。
- **OpenTelemetry のイベント（logs）**を有効にすると、モードが変わるたびに `claude_code.permission_mode_changed`（`from_mode`・`to_mode`・`trigger: shift_tab`・`event.sequence`）が届く。送る間隔を0.5秒にしたとき、押してから約0.5秒で届いた。
- 同じ logs で届くほかのイベント（`user_prompt`・`api_request`・`assistant_response` など）では、プロンプトと応答の本文は `<REDACTED>`（長さだけ）だった。本文を含める設定（`OTEL_LOG_USER_PROMPTS` など）を有効にしていないため。
- yoke はすでに、トークン計測のために OpenTelemetry の metrics を起動ごとの受信口（`127.0.0.1`、run別トークン、`yoke.run_id`）へ送らせている（既定でオン。手元の直近の Claude Code セッション17件はすべてオン）。

## Considered Options

- OpenTelemetry のイベント（logs）で `permission_mode_changed` を受け取り、Shift+Tab の着地を確かめる（採用）
- 端末の画面の「plan mode on」などを読む
- 押す回数を計算して一度に送る（確かめない）
- status line の呼び出しを「押した」合図にする

## Decision Outcome

採用：「OpenTelemetry のイベント（logs）で `permission_mode_changed` を受け取り、Shift+Tab の着地を確かめる」。理由：2.1.332 は Shift+Tab でモードを変えても会話ログに行を書かず、hooks にもモードの変化を知らせるイベントがないが、OpenTelemetry のイベントはモードが変わるたびに届くため。

**モードの変化を受け取る**：トークン計測（OpenTelemetry）をオンにするときに、イベント（logs）も yoke の受信口（`/v1/logs`、http/protobuf、0.5秒ごと）へ送らせる。トークンは metrics と同じく公開しない env だけに入れる。
- yoke は `permission_mode_changed` だけを読み、ほかのイベントは受け取って捨てる（保存しない）。resource の `yoke.run_id` が送り元のrunと違えば受けない。
- 本文・ツールの詳細を含める設定は有効にしない。yoke の起動元の環境にあっても、CLIへは渡さない（`OTEL_LOG_USER_PROMPTS`・`OTEL_LOG_TOOL_DETAILS` を外す）。既存の OpenTelemetry 設定がある場合は、従来どおり明示的に許可したときだけ yoke へ送る（`OTEL_LOGS_EXPORTER` も既存設定の検出に含める）。
- 起動時の説明を「metricsと、権限モードの変化を知るためのイベントだけをyokeへ送る」に改めた。

**今のモード**：CLIが知らせたモード（このイベントと、計画の承認の hook。DEC-20261202-plan-approval-in-chat）を、会話ログにモードの行が増えるまで使う（表示の出どころは `live`）。イベントの通し番号より古い知らせ（遅れて届いたもの）は使わない。

**切り替え**：DEC-20261202-switch-model-and-mode と同じく Shift+Tab を1回ずつ送り、着地を確かめながら目的のモードまで進める。着地は、変化の前のモードが押した時点のモードと一致する知らせで確かめる（押す前の変化が遅れて届いただけのものを、着地と取り違えないため）。会話ログに行が書かれる版では、従来どおり会話ログでも確かめられる。

**切り替えない条件を追加**：モードの変化を受け取れないセッション（トークン計測がオフ・既存設定でオフになった・この更新より前に起動した）では、着地を確かめられないため、チャットからは切り替えない（理由を出し、端末へ案内する）。押したあとに確かめられず止まるより、最初から端末へ案内する方を選んだ。

### Consequences

- 悪い点：モードの変化を受け取れないセッション（トークン計測がオフ・既存設定でオフになった・この更新より前に起動した）では、チャットからは切り替えない（端末へ案内する）。

### Confirmation

- Rust：`otlp::decode_mode_changes`（モードの変化だけを通し番号の順に取り出す、ほかのイベントは読まない、行き先のないものは使わない）、`permission_mode::blocked_reason`（受け取れないと切り替えない）、`claude::plan_integration`（イベントの送り先・トークンを公開しない・本文を含める設定を入れない・既存設定があれば送らない）、受信口（`/v1/logs` もトークン・protobuf が要る）。結合テスト `mode_changes_reported_by_the_cli_confirm_switches`（知らせたモードを使う・古い知らせと別runのデータを受けない・会話ログの行が増えたらそちら・Shift+Tab の着地を知らせで確かめる・受け取れないセッションでは切り替えない）。既存の DEC-20261202-switch-model-and-mode・DEC-20261202-plan-approval-in-chat のテスト。clippy。
- フロント：`switchModes.test.ts`（切り替えない理由の文言）。型検査、check:i18n、vitest。
- 実機のCLIの動き：上の「確認したこと」（偽API、Claude Code 2.1.332、PTY）。
- 実機（GUI。macOS 15.4、検証用の別identifierのデバッグビルド、一時のデータ。CLIは実物の Claude Code 2.1.332 を偽APIにつないだもの）：
  - 新しく起動したセッションの連携記録に、イベントの送り先が入ること（トークン計測はオン）。
  - 入力欄の下で「確認する（default）」から「計画（plan）」を選ぶと、2回押して着き、表示が「計画」になり、端末にも「plan mode on」と出ること。このとき会話ログの最後のモードの行は「default」のままで、着地はCLIの知らせで確かめていること。
  - 「計画」から「編集を許可（acceptEdits）」を選ぶと（「確認する」を経て2回）、表示と端末の「accept edits on」が一致すること。
  - 知らせを受け取れないセッション（連携記録から送り先を外して再現）では、モードを選べず、理由がツールチップに出ること。

## Pros and Cons of the Options

### 端末の画面の「plan mode on」などを読む

- 悪い点：CLIの表示文言に頼ることになり、版の違いに弱い。PTY出力の文字列で状態を決めない原則にも反する。

### 押す回数を計算して一度に送る（確かめない）

- 悪い点：`auto` が循環に入るかを外から確かめられず、別のモードに着く恐れがある（DEC-20261202-switch-model-and-mode で不採用）。

### status line の呼び出しを「押した」合図にする

- 悪い点：どのモードに着いたかは分からない。

## More Information

- 変更する判断：[DEC-20261202-switch-model-and-mode](DEC-20261202-switch-model-and-mode.md) の一部（切り替えの着地の確かめ方・切り替えない条件）、[DEC-20261125-claude-integration](DEC-20261125-claude-integration.md) の一部（OTelは metrics のみ）

### Unverified Points and Constraints

- この更新より前に起動したセッションは、チャットから切り替えられない（端末で切り替える）。新しく起動すれば使える。
- トークン計測をオフにした設定・既存の OpenTelemetry 設定を残したセッションでも、チャットからは切り替えられない。
- `auto` が循環に入る環境（対応モデル・プラン）での切り替え。
- 0.5秒ごとにイベントを送るため、セッションの間は yoke の受信口へ小さな送信が続く（イベントがないときは送られない想定。実測はしていない）。
