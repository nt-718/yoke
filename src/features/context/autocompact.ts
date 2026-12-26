// 自動で圧縮する量（DEC-20261205-auto-compact-threshold）。エージェントの値：null は設定の既定、0 は CLI の既定。
import { fmtTokens } from "../../shared/format";
import { tr } from "../../shared/i18n";

export const AUTOCOMPACT_PRESETS = [100_000, 150_000, 200_000, 300_000, 500_000];

/** 0 は「CLIの既定」、それ以外はトークン */
export function autocompactLabel(n: number | null | undefined): string {
  if (!n) return tr("CLIの既定", "CLI default");
  return tr(`${fmtTokens(n)}トークン`, `${fmtTokens(n)} tokens`);
}

/** 選択肢の値の並び（今の値がプリセットになければ足す） */
export function autocompactChoices(current: number | null | undefined): number[] {
  const v = [...AUTOCOMPACT_PRESETS];
  if (current && !v.includes(current)) v.push(current);
  return v.sort((a, b) => a - b);
}
