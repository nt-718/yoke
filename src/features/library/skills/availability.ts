// スキルの「CLIでの利用状態」の表示（判定はyoke-coreのskill_availability。ここは表示の整形だけ）。
import { tr } from "../../../shared/i18n";
/** 利用状態の表示色（未配置/配置済み/読み込み確認済み/無効/配置に問題）。 */
export const AVAIL_TONE: Record<string, string> = { not_deployed: "muted", deployed: "teal", read_confirmed: "done", disabled: "muted", needs_attention: "red" };
const AVAIL_RANK: Record<string, number> = { read_confirmed: 4, deployed: 3, disabled: 2, needs_attention: 1, not_deployed: 0 };

/** 一覧用：CLIごとの利用状態のうち最も進んだもの。 */
export function availSummary(a: any): { state: string; label: string; title: string } | null {
  if (!a) return null;
  const rows = [["Claude Code", a.claudeCode], ["Codex", a.codex]].filter(([, v]) => v) as [string, any][];
  if (rows.length === 0) return null;
  const best = rows.reduce((x, y) => ((AVAIL_RANK[y[1].state] ?? 0) > (AVAIL_RANK[x[1].state] ?? 0) ? y : x));
  // CLIごとに状態が違うときは、どのCLIの状態かを添える（例：配置済み（Claude Code））
  const same = rows.every(([, v]) => v.state === best[1].state);
  return { state: best[1].state, label: same ? best[1].label : tr(`${best[1].label}（${best[0]}）`, `${best[1].label} (${best[0]})`), title: rows.map(([n, v]) => `${n}: ${v.label}`).join("\n") };
}
