import { tr } from "../i18n";
import { type ReactNode } from "react";
import { QUALITY } from "../format";
import { Pill } from "./Feedback";

/** メトリクスカード。value/unit/quality/source/scope/observedAt/coverage/statusを表示する。 */
export function MetricCard({ label, metric, format, sub, onClick, actionLabel }: { label: string; metric: any; format: (v: number | null) => string; sub?: ReactNode; onClick?: () => void; actionLabel?: string }) {
  const status: string = metric?.status ?? "unavailable";
  const statusLabel: Record<string, string> = { available: "", partial: tr("部分計測", "Partial"), unavailable: tr("未取得", "Not available"), stale: tr("古い値", "Stale") };
  // 計測の範囲（"complete" / "partial" はRust側の定数。それ以外は日本語の説明がそのまま来る）
  const coverage: string = ({ complete: tr("すべて", "Complete"), partial: tr("一部", "Partial") } as Record<string, string>)[metric?.coverage] ?? metric?.coverage ?? "";
  const tip = metric
    ? tr(`取得元: ${metric.source}\n範囲: ${metric.scope}\n計測: ${coverage}\n品質: ${QUALITY[metric.quality] ?? metric.quality}${(metric.notes ?? []).length ? "\n" + metric.notes.join("\n") : ""}`, `Source: ${metric.source}\nScope: ${metric.scope}\nCoverage: ${coverage}\nQuality: ${QUALITY[metric.quality] ?? metric.quality}${(metric.notes ?? []).length ? "\n" + metric.notes.join("\n") : ""}`)
    : tr("未取得", "Not available");
  const clickable = onClick
    ? {
        role: "button" as const,
        tabIndex: 0,
        onClick,
        onKeyDown: (e: React.KeyboardEvent) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            onClick();
          }
        },
        "aria-label": actionLabel ? tr(`${label}：${actionLabel}`, `${label}: ${actionLabel}`) : label,
      }
    : {};
  return (
    <div className={`metric metric-${status} ${onClick ? "metric-click" : ""}`} title={actionLabel ? `${actionLabel}\n\n${tip}` : tip} {...clickable}>
      <div className="metric-label">
        {label}
        {statusLabel[status] && !(status === "unavailable" && (metric?.value === null || metric?.value === undefined)) && (
          <Pill tone={status === "partial" ? "amber" : "muted"}>{statusLabel[status]}</Pill>
        )}
      </div>
      <div className="metric-value">{metric?.value === null || metric?.value === undefined ? <span className="unknown">{tr("未取得", "Not available")}</span> : format(metric.value)}</div>
      <div className="metric-sub">
        {sub}
        {onClick && <span className="metric-action" aria-hidden="true">›</span>}
      </div>
    </div>
  );
}
