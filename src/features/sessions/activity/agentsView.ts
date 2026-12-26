// サブエージェント・裏の作業・スキルの表示（DEC-20261210-show-subagents-and-background）と、依頼ごとのコンテキストの増え方（DEC-20261210-context-size-breakdown）。純粋関数。
// データは Rust の conversation_agents・session_now（会話ログの記録から作る）。状態を端末の出力から推測しない。
import { tr } from "../../../shared/i18n";
import type { NowStep } from "./now";

export type WorkState = "running" | "done" | "failed" | "stopped" | "unknown";

/** 会話の項目のツールに付く、サブエージェントの呼出の情報 */
export interface AgentCall {
  agentId: string | null;
  agentType: string | null;
  model: string | null;
  durationMs: number | null;
  totalTokens: number | null;
  toolUses: number | null;
}

/** 裏で動かした作業（終わりの知らせが届くまで status は null） */
export interface Background {
  taskId: string | null;
  status: string | null;
  summary: string | null;
  endedTs: string | null;
}

/** サブエージェントの呼出1件（conversation_agents）。入れ子は親の直後に並ぶ */
export interface AgentRow {
  toolUseId: string;
  itemId: string;
  parentAgentId: string | null;
  depth: number;
  agentId: string | null;
  description: string;
  agentType: string | null;
  model: string | null;
  background: boolean;
  state: WorkState;
  startedAt: string | null;
  endedAt: string | null;
  lastAt: string | null;
  toolUses: number | null;
  ctxTokens: number | null;
  totalTokens: number | null;
  durationMs: number | null;
  summary: string | null;
  hasLog: boolean;
  step: NowStep | null;
}

/** 裏で動かした、サブエージェント以外の作業（裏のコマンドなど） */
export interface BgRow {
  toolUseId: string;
  itemId: string;
  name: string;
  title: string;
  state: WorkState;
  startedAt: string | null;
  endedAt: string | null;
  summary: string | null;
}

export interface AgentList {
  available: boolean;
  agents: AgentRow[];
  background: BgRow[];
}

/** 状態の文と色 */
export function workStateLabel(s: WorkState): { label: string; tone: string; mark: string } {
  switch (s) {
    case "running":
      return { label: tr("実行中", "Running"), tone: "teal", mark: "…" };
    case "done":
      return { label: tr("完了", "Done"), tone: "done", mark: "✓" };
    case "failed":
      return { label: tr("失敗", "Failed"), tone: "red", mark: "✗" };
    case "stopped":
      return { label: tr("停止", "Stopped"), tone: "muted", mark: "■" };
    default:
      return { label: tr("不明", "Unknown"), tone: "muted", mark: "?" };
  }
}

/** スキル名の出どころ（プラグインのスキルは「プラグイン名:スキル名」） */
export function skillParts(name: string): { plugin: string | null; skill: string } {
  const n = name.trim().replace(/^\//, "");
  const i = n.lastIndexOf(":");
  if (i <= 0 || i === n.length - 1) return { plugin: null, skill: n };
  return { plugin: n.slice(0, i), skill: n.slice(i + 1) };
}

/** 文脈を多く食ったツールの出力の目安（概算トークン） */
export const HEAVY_TOKENS = 5_000;
export const VERY_HEAVY_TOKENS = 20_000;

export function heavyLevel(n: number | null | undefined): "none" | "heavy" | "very" {
  if (n == null || n < HEAVY_TOKENS) return "none";
  return n >= VERY_HEAVY_TOKENS ? "very" : "heavy";
}

/** モデル名を短く（claude-opus-5-5 → opus-5-5） */
export function shortModel(m: string | null | undefined): string {
  if (!m) return "";
  return m.replace(/^claude-/, "");
}

/** 所要時間（ミリ秒）を短く */
export function fmtMs(ms: number | null | undefined): string {
  if (ms == null || ms < 0) return "";
  const s = Math.round(ms / 1000);
  if (s < 60) return tr(`${s}秒`, `${s}s`);
  const m = Math.floor(s / 60);
  if (m < 60) return tr(`${m}分${s % 60}秒`, `${m}m ${s % 60}s`);
  return tr(`${Math.floor(m / 60)}時間${m % 60}分`, `${Math.floor(m / 60)}h ${m % 60}m`);
}

/** 依頼ごとの増え方の計算に使う、会話の項目の形 */
export interface GrowthItem {
  id: string;
  kind: string;
  ctx?: number | null;
  compact?: boolean;
}

export interface Growth {
  /** この依頼で増えた量（概算トークン） */
  delta: number;
  /** この依頼の間に圧縮があった（圧縮の後から数えた） */
  compacted: boolean;
}

/**
 * 依頼（ユーザーの発言）ごとに、コンテキストが増えた量。
 * 応答ごとの実測（応答を作ったときの入力の量）を使い、前の依頼の最後の量から、この依頼の最後の量までの差とする。
 * 前に測った量がないときは、この依頼の最初の量からの差。圧縮があったら圧縮の後の最初の量から数え直す。
 * 測れない・増えていない依頼は含めない。
 */
export function turnGrowth(items: GrowthItem[]): Record<string, Growth> {
  const out: Record<string, Growth> = {};
  let prev: number | null = null;
  let turn: string | null = null;
  let base: number | null = null;
  let last: number | null = null;
  let compacted = false;
  const close = () => {
    if (turn && base !== null && last !== null && last > base) out[turn] = { delta: last - base, compacted };
    if (last !== null) prev = last;
  };
  for (const it of items) {
    if (it.kind === "user") {
      close();
      turn = it.id;
      base = prev;
      last = null;
      compacted = false;
      continue;
    }
    if (it.compact) {
      compacted = true;
      base = null;
      prev = null;
      continue;
    }
    if (it.ctx != null) {
      if (base === null) base = it.ctx;
      last = it.ctx;
    }
  }
  close();
  return out;
}

/** 実行ファイルの引数から、自動で圧縮する量（--autocompact N）。なければ null */
export function autocompactFromArgv(argv: readonly string[] | null | undefined): number | null {
  if (!argv) return null;
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const v = a === "--autocompact" ? argv[i + 1] : a.startsWith("--autocompact=") ? a.slice("--autocompact=".length) : null;
    if (v == null) continue;
    const n = Number(v);
    if (Number.isFinite(n) && n > 0) return n;
  }
  return null;
}

export interface CtxPoint {
  ts: string | null;
  tokens: number;
  compact: boolean;
}

/**
 * コンテキストの量の折れ線（SVG の path）。横は点の順、縦は 0〜top。圧縮の境目は線を切り、別に x を返す。
 * 点が2つ未満なら空。
 */
export function sparkPath(points: CtxPoint[], w: number, h: number, top: number): { d: string; compactX: number[] } {
  const n = points.length;
  if (n < 2 || top <= 0) return { d: "", compactX: [] };
  const x = (i: number) => (i / (n - 1)) * w;
  const y = (t: number) => h - Math.min(1, Math.max(0, t / top)) * h;
  let d = "";
  let pen = false;
  const compactX: number[] = [];
  points.forEach((p, i) => {
    if (p.compact) {
      compactX.push(Number(x(i).toFixed(1)));
      pen = false;
      return;
    }
    d += `${pen ? "L" : "M"}${x(i).toFixed(1)} ${y(p.tokens).toFixed(1)} `;
    pen = true;
  });
  return { d: d.trim(), compactX };
}

/** バックグラウンドのコマンドの終わりの知らせ（status）を状態にする。知らせがなければ実行中（DEC-20261210-show-subagents-and-background） */
export function bgStateOf(status: string | null | undefined): WorkState {
  if (status == null) return "running";
  if (/^(completed|success|succeeded|done)/i.test(status)) return "done";
  if (/^(failed|error)/i.test(status)) return "failed";
  return "stopped";
}

/** バックグラウンドで動かしたもののバッジの文。略さず、今の状態をそのまま書く（DEC-20261212-background-work-wording） */
export function bgBadgeLabel(state: WorkState): string {
  switch (state) {
    case "running":
      return tr("バックグラウンドで実行中", "Running in background");
    case "done":
      return tr("バックグラウンドで完了", "Done in background");
    case "failed":
      return tr("バックグラウンドで失敗", "Failed in background");
    case "stopped":
      return tr("バックグラウンドで停止", "Stopped in background");
    default:
      return tr("バックグラウンド", "Background");
  }
}

/** 動いているもの（session_now の値）の数 */
export function runningCounts(e: { agents?: unknown[]; background?: unknown[] } | null | undefined): { agents: number; background: number } {
  return { agents: e?.agents?.length ?? 0, background: e?.background?.length ?? 0 };
}
