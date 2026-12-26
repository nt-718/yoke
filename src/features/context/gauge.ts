// ペインの ctx（今の会話の量）の表示と目安（DEC-20261205-context-gauge-warning）。純粋関数。
import { fmtPct, fmtTokens } from "../../shared/format";

export type CtxGauge = { usedPercentage?: number | null; windowSize?: number | null; usedTokens?: number | null } | null | undefined;
export type CtxLevel = "ok" | "warn" | "high";

/** % が 70 以上か量が目安以上なら warn、90% 以上なら high。目安 0 は量で判断しない */
export function ctxLevel(g: CtxGauge, warnTokens: number): CtxLevel {
  if (!g) return "ok";
  const pct = g.usedPercentage ?? null;
  const tokens = g.usedTokens ?? null;
  if (pct !== null && pct >= 90) return "high";
  if (pct !== null && pct >= 70) return "warn";
  if (warnTokens > 0 && tokens !== null && tokens >= warnTokens) return "warn";
  return "ok";
}

/** 量（分かれば）と %。狭いときは量だけ（なければ %） */
export function ctxText(g: CtxGauge, compact: boolean): string {
  if (!g) return "—";
  const tokens = g.usedTokens ?? null;
  const pct = g.usedPercentage ?? null;
  if (tokens === null) return fmtPct(pct);
  if (compact || pct === null) return fmtTokens(tokens);
  return `${fmtTokens(tokens)} · ${fmtPct(pct)}`;
}

/** 文字数からの概算トークン（Rust の estimate_tokens と同じ：英数字は4文字で1、それ以外は1文字で1） */
export function estimateTokens(text: string): number {
  let ascii = 0;
  let other = 0;
  for (const ch of text) {
    if (ch.charCodeAt(0) < 128) ascii++;
    else other++;
  }
  return Math.ceil(ascii / 4) + other;
}

/**
 * ペインの ctx の値。status line の値（Claude Code）があればそれを、なければ会話ログの応答ごとの量と窓（Codex の token_count）から作る（DEC-20261210-context-size-breakdown）。
 * どちらもなければ null。
 */
export function effectiveGauge(fromRun: CtxGauge, lastTokens: number | null | undefined, windowSize: number | null | undefined): CtxGauge {
  if (fromRun) return fromRun;
  if (lastTokens == null) return null;
  const pct = windowSize ? (lastTokens / windowSize) * 100 : null;
  return { usedTokens: lastTokens, windowSize: windowSize ?? null, usedPercentage: pct };
}

/** 会話ログの量（Codex）。最後の応答の量（圧縮の印は除く）と窓の大きさ */
export type ConvCtx = { tokens: number | null; window: number | null };

/** 応答ごとの量の列から、最後の応答の量を取る（圧縮の印は除く） */
export function lastCtxTokens(points: { tokens: number; compact?: boolean }[] | null | undefined): number | null {
  for (let i = (points?.length ?? 0) - 1; i >= 0; i--) {
    const p = points![i];
    if (!p.compact) return p.tokens;
  }
  return null;
}

/** 円の目盛りに使う割合（0〜1）。% がなければ目安の量に対する割合 */
export function ctxRatio(g: CtxGauge, warnTokens: number): number | null {
  if (!g) return null;
  if (g.usedPercentage != null) return Math.min(1, Math.max(0, g.usedPercentage / 100));
  if (g.usedTokens != null && warnTokens > 0) return Math.min(1, g.usedTokens / warnTokens);
  return null;
}
