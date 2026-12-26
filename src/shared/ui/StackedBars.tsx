import { tr } from "../i18n";

export interface BarSeries {
  key: string;
  label: string;
  className: string;
}

/** 積み上げ棒グラフ。端末のブロック文字（▁〜█・1/8刻み）と同じ見た目で描く。
 * フォントのグリフだと行の間に隙間が出るため、xterm.jsと同様にセルを下から fill/8 だけ塗る。値がない日は「未観測」（·）として0と区別する。 */
export function StackedBars({ days, series, height = 180, format }: { days: { day: string; values: Record<string, number | null>; observed: boolean }[]; series: BarSeries[]; height?: number; format: (v: number) => string }) {
  const rows = Math.max(4, Math.round(height / 18));
  const totals = days.map((d) => series.reduce((s, x) => s + (d.values[x.key] ?? 0), 0));
  const max = Math.max(1, ...totals);
  const n = days.length;
  // 棒の太さ（文字数）と間隔。日数が多いほど細くする
  const barW = n <= 7 ? 6 : n <= 14 ? 3 : n <= 31 ? 1 : 1;
  const gap = n <= 14 ? 2 : 1;
  // 日付ラベル（MM-DD・5文字）が重ならないよう、間引いて表示する
  const labelEvery = Math.max(1, Math.ceil(6 / (barW + gap)));
  const axis = Array.from({ length: rows }, (_, i) => {
    const r = rows - 1 - i;
    if (r === rows - 1) return format(max);
    if (r === 0) return "0";
    if (rows >= 6 && r === Math.floor((rows - 1) / 2)) return format(max / 2);
    return "";
  });
  const summary = days.map((d, i) => `${d.day} ${d.observed ? format(totals[i]) : tr("未観測", "Not observed")}`).join(tr("、", ", "));
  return (
    <div className="chart">
      <div className="tchart" role="img" aria-label={tr(`日別の積み上げ棒グラフ：${summary}`, `Stacked bar chart by day: ${summary}`)}>
        <div className="tchart-axis" aria-hidden="true">
          {axis.map((a, i) => (
            <div key={i} className="tchart-row">
              {a}
            </div>
          ))}
          <div className="tchart-label" />
        </div>
        {days.map((d, i) => {
          // 系列の境界を1/8セル単位に丸める（端末のブロック文字と同じ刻み）。1セルの中は系列ごとに塗り分ける
          let acc = 0;
          const bounds = series.map((s) => {
            acc += d.values[s.key] ?? 0;
            return { color: `var(--${s.className})`, end: Math.round((acc / max) * rows * 8) };
          });
          const cells = Array.from({ length: rows }, (_, k) => {
            const r = rows - 1 - k;
            if (!d.observed) return { ch: r === 0 ? "·".repeat(barW) : "", bg: undefined as string | undefined };
            const lo = r * 8;
            const stops: string[] = [];
            let start = 0;
            for (const b of bounds) {
              const from = Math.max(start, lo);
              const to = Math.min(b.end, lo + 8);
              if (to > from) stops.push(`${b.color} ${((from - lo) / 8) * 100}% ${((to - lo) / 8) * 100}%`);
              start = Math.max(start, b.end);
            }
            if (stops.length === 0) return { ch: "", bg: undefined };
            return { ch: "", bg: `linear-gradient(to top, ${stops.join(", ")}, transparent 0)` };
          });
          return (
            <div
              key={d.day}
              className="tchart-col"
              style={{ marginLeft: `${gap}ch`, minWidth: `${barW}ch` }}
              title={`${d.day}\n${d.observed ? series.map((s) => `${s.label}: ${d.values[s.key] === null || d.values[s.key] === undefined ? "—" : format(d.values[s.key] as number)}`).join("\n") : tr("未観測", "Not observed")}`}
            >
              {cells.map((c, k) => (
                <div key={k} className={`tchart-row ${d.observed ? "" : "tchart-none"}`} style={{ background: c.bg }}>
                  {c.ch}
                </div>
              ))}
              <div className="tchart-label">
                {i % labelEvery === 0 ? d.day.slice(5) : ""}
              </div>
            </div>
          );
        })}
      </div>
      <div className="legend">
        {series.map((s) => (
          <span key={s.key}>
            <span className={`legend-sw ${s.className}`} aria-hidden="true">
              █
            </span>
            {s.label}
          </span>
        ))}
        <span>
          <span className="legend-sw tchart-none" aria-hidden="true">
            ·
          </span>
          {tr("未観測", "Not observed")}
        </span>
      </div>
    </div>
  );
}
