// コンテキストの分析（DEC-20261212-context-trend-analysis）の型と純粋関数。値は Rust の context_analysis が会話ログから作る。
import { fmtTokens } from "../../shared/format";
import { tr } from "../../shared/i18n";

export type AddKind = "toolResult" | "toolInput" | "user" | "assistant" | "cli";

export interface Add {
  kind: AddKind;
  tool?: string | null;
  label: string;
  tokens: number;
}

export interface Step {
  ts: string | null;
  tokens: number;
  delta: number | null;
  cacheRead: number;
  cacheWrite: number;
  uncached: number;
  output: number;
  model?: string | null;
  request: number | null;
  afterCompact: boolean;
  adds: Add[];
  added: number;
}

export interface Request {
  ts: string | null;
  text: string;
  startTokens: number | null;
  endTokens: number | null;
  delta: number | null;
  steps: number;
  tools: number;
  output: number;
  durationMs: number | null;
  compacted: boolean;
  top: Add[];
}

export interface Part {
  kind: "start" | AddKind | "other";
  tokens: number;
}

export interface Analysis {
  available: boolean;
  reason?: string;
  adapter?: string;
  resumed?: boolean;
  runFirstTokens?: number | null;
  estimateTokens?: number | null;
  cliTokens?: number | null;
  runStartStep?: number | null;
  steps: Step[];
  stepsOmitted: number;
  requests: Request[];
  requestsOmitted: number;
  compactions: { ts: string | null; preTokens: number | null; postTokens: number | null; request: number | null }[];
  breakdown: Part[];
  current: number | null;
  firstTokens: number | null;
  cache: { read: number; write: number; uncached: number; output: number; steps: number };
  repeats: { tool: string; label: string; count: number; tokens: number }[];
  subagents: { label: string; agentType: string | null; used: number | null; returned: number }[];
  images: number;
}

/** 内訳の種類の名前 */
export function partLabel(kind: Part["kind"]): string {
  switch (kind) {
    case "start":
      return tr("最初から", "From the start");
    case "toolResult":
      return tr("ツールの結果", "Tool results");
    case "toolInput":
      return tr("ツールへの入力", "Tool inputs");
    case "user":
      return tr("発言", "Your messages");
    case "assistant":
      return tr("応答の文", "Reply text");
    case "cli":
      return tr("CLIが足した文", "Added by the CLI");
    case "other":
      return tr("その他", "Other");
  }
}

/** 内訳の種類の補足（ホバーで出す） */
export function partHint(kind: Part["kind"]): string {
  switch (kind) {
    case "start":
      return tr("最初の応答（圧縮の後なら、その後の最初の応答）の時点で入っていた量。CLI本体の指示・ツールの定義・指示ファイル・最初の依頼（圧縮の後は要約）", "What was in the context at the first response (or the first after a compaction): the CLI's own instructions and tool definitions, instruction files, the first request (or the summary)");
    case "toolResult":
      return tr("Bash の出力・Read の中身など。文字数からの概算", "Bash output, file contents from Read, etc. Estimated from character counts");
    case "toolInput":
      return tr("Write で書いた中身・Edit の差分・コマンドなど。文字数からの概算", "Content written by Write, Edit diffs, commands, etc. Estimated from character counts");
    case "user":
      return tr("あなたの発言。文字数からの概算", "Your messages. Estimated from character counts");
    case "assistant":
      return tr("エージェントの応答の文。文字数からの概算", "The agent's reply text. Estimated from character counts");
    case "cli":
      return tr("編集されたファイルの差分・スキルの一覧・リマインダーなど、CLI が自動で足した文。文字数からの概算", "Text the CLI adds on its own: diffs of edited files, the skill list, reminders. Estimated from character counts");
    case "other":
      return tr("実測の増え方のうち、数えられなかった分（考え・画像・CLI の内部の文など）", "The part of the measured growth that couldn't be attributed (thinking, images, the CLI's internal text, ...)");
  }
}

/** 入ったもの1つの名前：「Bash の結果」「Write の入力」「発言」など */
export function addKindLabel(a: Pick<Add, "kind" | "tool">): string {
  switch (a.kind) {
    case "toolResult":
      return a.tool ? tr(`${a.tool} の結果`, `${a.tool} result`) : tr("ツールの結果", "Tool result");
    case "toolInput":
      return a.tool ? tr(`${a.tool} の入力`, `${a.tool} input`) : tr("ツールへの入力", "Tool input");
    case "user":
      return tr("発言", "Message");
    case "assistant":
      return tr("応答の文", "Reply text");
    case "cli":
      return tr("CLI", "CLI");
  }
}

/** 入ったもの1つの1行（種類・中身の要約） */
export function addText(a: Add): string {
  if (a.kind === "assistant") return addKindLabel(a);
  if (a.kind === "cli") return a.label;
  return a.label ? `${addKindLabel(a)}  ${a.label}` : addKindLabel(a);
}

/** 増えた量の色の段階（DEC-20261210-context-size-breakdown と同じ：5k 以上で注意、20k 以上で警告） */
export function deltaTone(d: number | null | undefined): "" | "warn" | "high" {
  if (d == null) return "";
  if (d >= 20_000) return "high";
  if (d >= 5_000) return "warn";
  return "";
}

export function fmtDelta(d: number | null | undefined): string {
  if (d == null) return "—";
  return d >= 0 ? `+${fmtTokens(d)}` : `−${fmtTokens(-d)}`;
}

/** 時間（ミリ秒）の短い表示 */
export function fmtMs(ms: number | null | undefined): string {
  if (ms == null) return "—";
  const s = Math.round(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return tr(`${h}時間${m}分`, `${h}h ${m}m`);
  if (m > 0) return tr(`${m}分${s % 60}秒`, `${m}m ${s % 60}s`);
  return tr(`${s}秒`, `${s}s`);
}

/** キャッシュから読んだ割合（0〜100）。入力がなければ null */
export function cacheHitPct(c: Analysis["cache"] | null | undefined): number | null {
  if (!c) return null;
  const all = c.read + c.write + c.uncached;
  return all > 0 ? (c.read / all) * 100 : null;
}

/**
 * グラフの縦の上限。目安が最大の 1.6 倍以内なら目安まで広げて線を出す（あとどれだけ余裕があるかが見える）。
 * 遠ければ最大の少し上まで（短い会話が平らに見えないように）
 */
export function chartTop(maxTokens: number, warnTokens: number): { top: number; guide: boolean } {
  const max = Math.max(maxTokens, 1);
  if (warnTokens > 0 && warnTokens <= max * 1.6) return { top: Math.max(max, warnTokens) * 1.08, guide: true };
  return { top: max * 1.15, guide: false };
}

/** 目盛りの数字（きりのよい値なので「100.0k」ではなく「100k」） */
export function fmtTick(v: number): string {
  return fmtTokens(v).replace(/\.0(?=[kM])/, "");
}

/** 縦の目盛り（きりのよい値。top 未満で 1〜3 本） */
export function yTicks(top: number): number[] {
  if (top <= 0) return [];
  const raw = top / 3;
  const pow = Math.pow(10, Math.floor(Math.log10(raw)));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * pow).find((s) => s >= raw) ?? raw;
  const out: number[] = [];
  for (let v = step; v < top; v += step) out.push(v);
  return out.slice(0, 3);
}

/**
 * 応答ごとの量の折れ線。横は応答の順、縦は 0〜top。圧縮の直後で線を切り、境目の x を返す。
 * 応答が2つ未満なら空。
 */
export function stepChart(steps: Pick<Step, "tokens" | "afterCompact">[], w: number, h: number, top: number): { d: string; compactX: number[]; x: (i: number) => number; y: (t: number) => number } {
  const n = steps.length;
  const x = (i: number) => (n < 2 ? 0 : (i / (n - 1)) * w);
  const y = (t: number) => h - Math.min(1, Math.max(0, t / top)) * h;
  if (n < 2 || top <= 0) return { d: "", compactX: [], x, y };
  let d = "";
  const compactX: number[] = [];
  steps.forEach((s, i) => {
    const pen = i > 0 && !s.afterCompact;
    if (s.afterCompact && i > 0) compactX.push(Number(((x(i - 1) + x(i)) / 2).toFixed(1)));
    d += `${pen ? "L" : "M"}${x(i).toFixed(1)} ${y(s.tokens).toFixed(1)} `;
  });
  return { d: d.trim(), compactX, x, y };
}

/** 横の位置（0〜1）に近い応答の番号 */
export function nearestStep(n: number, ratio: number): number | null {
  if (n <= 0) return null;
  return Math.min(n - 1, Math.max(0, Math.round(ratio * (n - 1))));
}

/** 内訳の帯：割合（0〜1）と色の CSS 変数。合計が 0 なら空 */
export function breakdownBar(parts: Part[]): { kind: Part["kind"]; tokens: number; ratio: number }[] {
  const total = parts.reduce((s, p) => s + p.tokens, 0);
  if (total <= 0) return [];
  return parts.map((p) => ({ kind: p.kind, tokens: p.tokens, ratio: p.tokens / total }));
}
