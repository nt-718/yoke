// 計測（CLI への連携）の3つの名前と、どこの値が使われるか（DEC-20261213-consistent-terms）。
// 設定の CLI・エージェント・開始ダイアログ・能力の解決の表で、同じ言葉を使う。仕組みの名前（hooks など）は補足だけに出す（docs/20 §2）。
import { labels, tr } from "./i18n";

export type IntegrationKey = "activityEvents" | "statusline" | "telemetry";

/** 欄の名前（目的で言う） */
export const INTEGRATION_LABEL: Record<IntegrationKey, string> = labels(() => ({
  activityEvents: tr("承認待ち・応答終了", "Approval requests and finished responses"),
  statusline: tr("コンテキスト・利用枠", "Context and usage limits"),
  telemetry: tr("トークン・推定費用", "Tokens and estimated cost"),
}));

/** 欄の補足（仕組みの名前は括弧書きの補足として） */
export const INTEGRATION_HINT: Record<IntegrationKey, string> = labels(() => ({
  activityEvents: tr("CLI の知らせ（hooks）で受け取る。観測だけで、承認の判断は返しません", "Received through CLI notifications (hooks). Observes only; never answers approvals"),
  statusline: tr("CLI の状態行（status line）で受け取る", "Received through the CLI's status line"),
  telemetry: tr("CLI の計測（OpenTelemetry）で受け取る", "Received through the CLI's telemetry (OpenTelemetry)"),
}));

/** どこの値が使われるか。設定・エージェント・開始ダイアログのカードのホバーに出す */
export const INTEGRATION_SCOPE = labels(() => ({
  settings: tr(
    "エージェントを選ばずに起動するときの既定です（開始ダイアログで、その起動だけ変えられます）。エージェントで起動するときは、エージェントの計測を使います。yokeから起動したセッションだけに適用し、既存の設定ファイルは変更しません",
    "Default when starting without an agent (the start dialog can change it for that launch). When starting with an agent, the agent's measurement settings are used. Applies only to sessions started from yoke; existing settings files aren't changed",
  ),
  agent: tr(
    "このエージェントで起動するときに使います。設定の「CLI」の既定より優先します",
    "Used when starting with this agent. Takes precedence over the default in Settings › CLI",
  ),
  launch: tr(
    "この起動だけに使います。最初の値は設定の「CLI」の既定です。エージェントを選ぶと、エージェントの計測を使います",
    "Used for this launch only. Starts from the default in Settings › CLI. When an agent is selected, the agent's measurement settings are used",
  ),
}));
