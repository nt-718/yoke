import { type ReactNode } from "react";
import { type AgentCall, type Background, type CtxPoint } from "../activity/agentsView";

export interface DiffLine {
  tag: string;
  text: string;
  oldNo: number | null;
  newNo: number | null;
}
export interface ToolCall {
  callId: string;
  name: string;
  title: string;
  /** 呼出に添えた目的の1行（Bash の description。DEC-20261215-group-tool-calls） */
  description?: string | null;
  /** Bash 以外の「何をしたか」の1文（DEC-20261218-tool-card-headings） */
  action?: string | null;
  input: string | null;
  output: string | null;
  isError: boolean;
  done: boolean;
  doneTs?: string | null;
  path: string | null;
  diff: DiffLine[] | null;
  additions: number;
  deletions: number;
  /** 結果の量の概算トークン（DEC-20261210-context-size-breakdown） */
  outTokens?: number;
  /** サブエージェントの呼出（DEC-20261210-show-subagents-and-background） */
  agent?: AgentCall;
  /** 裏で動かした作業（DEC-20261210-show-subagents-and-background） */
  background?: Background;
}
export interface ImageRef {
  index: number;
  mediaType: string | null;
  stored: boolean;
}
export interface Item {
  id: string;
  kind: "user" | "assistant" | "thinking" | "tool" | "system";
  ts: string | null;
  text: string | null;
  tool: ToolCall | null;
  images?: ImageRef[];
  /** この応答を作ったときのコンテキストの量（DEC-20261210-context-size-breakdown） */
  ctx?: number;
  /** スラッシュコマンド・スキルを呼んだ行（DEC-20261210-show-subagents-and-background） */
  cmd?: string;
  skill?: boolean;
  compact?: boolean;
}
export interface Conv {
  available: boolean;
  unchanged?: boolean;
  reason?: string;
  rev: number;
  located?: "exact" | "estimated" | "demo";
  file?: string | null;
  olderSkipped?: boolean;
  omitted?: number;
  items?: Item[];
  /** 応答ごとのコンテキストの量（グラフ用に間引いたもの。DEC-20261210-context-size-breakdown） */
  ctxPoints?: CtxPoint[];
  /** コンテキストの窓の大きさ（Codex の会話ログから） */
  ctxWindow?: number | null;
}

/**
 * セッションのペインの下の帯を入力欄へまとめるときの部品（DEC-20261212-merge-status-into-input）。
 * lead は入力欄の下の行の左（切替・状態・経過）、usage は ctx の円の内訳に足す合計、onStop は送信ボタンの位置の中断。
 * status は入力欄が出ないとき（会話ログがまだない）にそのまま出す帯。アシスタントは渡さない
 */
export type ChatBar = {
  lead: ReactNode;
  usage: { label: string; value: string; title: string }[];
  onStop: () => void | Promise<void>;
  stopExtra: ReactNode;
  status: ReactNode;
};
