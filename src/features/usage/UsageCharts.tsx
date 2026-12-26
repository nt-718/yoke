import { Empty, Pill, StackedBars } from "../../shared/ui";
import { fmtPct, fmtRelative, fmtTime, fmtTokens, sourceLabel } from "../../shared/format";
import { tr } from "../../shared/i18n";

export function DailyChart({ days }: { days: any[] }) {
  const series = [
    { key: "input", label: tr("入力", "Input"), className: "bar-input" },
    { key: "cacheRead", label: tr("キャッシュ読取", "Cache read"), className: "bar-cache-read" },
    { key: "cacheWrite", label: tr("キャッシュ書込", "Cache write"), className: "bar-cache-write" },
    { key: "output", label: tr("出力", "Output"), className: "bar-output" },
  ];
  const rows = (days ?? []).map((d) => {
    const c = d.tokens?.categories ?? {};
    return {
      day: d.day,
      observed: d.observed,
      values: { input: c.inputUncached ?? (c.inputUncached === undefined && c.inputTotal != null ? c.inputTotal : null), cacheRead: c.cacheRead ?? null, cacheWrite: c.cacheWrite ?? null, output: c.outputTotal ?? null },
    };
  });
  if (rows.every((r) => !r.observed)) return <Empty title={tr("計測なし", "No measurements")} />;
  return <StackedBars days={rows} series={series} format={(v) => fmtTokens(v)} />;
}

export function QuotaList({ quotas }: { quotas: any[] }) {
  if (!quotas || quotas.length === 0)
    return (
      <div className="dim small" title={tr("Claude Code: status lineのrate_limits／Codex: app-server", "Claude Code: rate_limits from the status line / Codex: app-server")}>
        {tr("未取得", "Not available")}
      </div>
    );
  return (
    <div className="col">
      {quotas.map((q, i) =>
        q.accountStatus ? (
          <div key={i} className="notice small">
            {tr(<>Codexアカウント: {q.accountStatus.error ?? q.accountStatus.display ?? "取得できませんでした"}</>, <>Codex account: {q.accountStatus.error ?? q.accountStatus.display ?? "Couldn't be retrieved"}</>)}
          </div>
        ) : (
          <div key={i}>
            <div className="row small">
              <span className="grow ellipsis" title={q.displayName}>
                {tr(<>{q.displayName}・{q.windowId}</>, <>{q.displayName} · {q.windowId}</>)}
                {q.windowDurationMins ? tr(`（${q.windowDurationMins >= 1440 ? `${Math.round(q.windowDurationMins / 1440)}日` : `${Math.round(q.windowDurationMins / 60)}時間`}枠）`, ` (${q.windowDurationMins >= 1440 ? `${Math.round(q.windowDurationMins / 1440)}-day` : `${Math.round(q.windowDurationMins / 60)}-hour`} window)`) : ""}
              </span>
              <b>{fmtPct(q.usedPercentage)}</b>
              {q.status === "stale" && <Pill tone="muted">{tr("古い値", "Stale")}</Pill>}
            </div>
            <div className={`meter ${q.usedPercentage >= 95 ? "crit" : q.usedPercentage >= 80 ? "warn" : ""}`}>
              <i style={{ width: `${Math.min(100, q.usedPercentage ?? 0)}%` }} />
            </div>
            <div className="dim small">
              <span title={tr(`取得元: ${sourceLabel(q.source)}`, `Source: ${sourceLabel(q.source)}`)}>{tr(<>リセット {fmtTime(q.resetsAt)}・取得 {fmtRelative(q.observedAt)}</>, <>Resets {fmtTime(q.resetsAt)} · updated {fmtRelative(q.observedAt)}</>)}</span>
            </div>
          </div>
        ),
      )}
    </div>
  );
}
