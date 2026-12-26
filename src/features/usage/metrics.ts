import { fmtNum, fmtTokens, fmtUsd } from "../../shared/format";
import { tr } from "../../shared/i18n";

type TokenKey = "inputUncached" | "cacheRead" | "cacheWrite" | "outputTotal";

export function tokenColumns(): { key: TokenKey; label: string }[] {
  return [
    { key: "inputUncached", label: tr("入力", "Input") },
    { key: "cacheRead", label: tr("キャッシュ読取", "Cache read") },
    { key: "cacheWrite", label: tr("キャッシュ書込", "Cache write") },
    { key: "outputTotal", label: tr("出力", "Output") },
  ];
}

export interface UsageTokens {
  categories: Record<TokenKey, number | null>;
  derived: { total: number | null; totalDerived: boolean; partial: boolean; notes: string[] };
}

/** 合計はrunごとに導出した値を使う。未観測の内訳を0として加算しない。 */
export function usageMetrics(
  { tokens, costUsd }: { tokens: UsageTokens; costUsd: number | null },
  { measured, runs }: { measured: number; runs: number },
) {
  const scope = tr("yokeで起動したセッション", "Sessions started from yoke");
  const coverage = tr(`計測済み${measured}/${runs}件`, `Measured ${measured}/${runs}`);
  const status = (value: number | null, partial = false) =>
    value == null ? "unavailable" : partial || measured < runs ? "partial" : "available";
  const { categories, derived } = tokens;
  const token = (key: string, label: string, value: number | null, notes: string[], calculated = false) => ({
    key, label, value, format: fmtTokens, scope, coverage,
    source: "Claude Code OpenTelemetry",
    quality: calculated ? "derived" : "reported",
    status: key === "total" && derived.partial && measured > 0 ? "partial" : status(value, derived.partial),
    notes: value == null ? notes : [...notes, fmtNum(value)],
  });
  return [
    ...tokenColumns().map(({ key, label }) => token(key, label, categories[key],
      key === "inputUncached" ? [tr("キャッシュを除く入力", "Input excluding cache")] : [])),
    token("total", tr("合計", "Total"), derived.total, [
      tr("キャッシュを含む入力＋出力", "Input including cache, plus output"), ...derived.notes,
    ], derived.totalDerived),
    {
      key: "cost", label: tr("推定費用", "Estimated cost"), value: costUsd, format: fmtUsd, scope, coverage,
      source: tr("CLI報告の推定費用（OpenTelemetry）", "Estimated cost reported by the CLI (OpenTelemetry)"),
      quality: "reported", status: status(costUsd),
      notes: [tr("確定請求ではありません", "Not a final bill")],
    },
  ];
}
