// コンテキストの分析の表示（DEC-20261212-context-trend-analysis）：今の中身の内訳の帯、応答ごとの推移（ホバーでその応答までに入ったもの）、
// 依頼ごとの表、最初から入っている分・キャッシュ・圧縮・繰り返し・サブエージェント。値は会話ログからの実測と概算。
import { useState } from "react";
import { fmtPct, fmtTime, fmtTokens } from "../../shared/format";
import { plural, tr } from "../../shared/i18n";
import { Hint, KV } from "../../shared/ui";
import { approx } from "./ContextEstimate";
import { addText, breakdownBar, fmtTick, cacheHitPct, chartTop, deltaTone, fmtDelta, fmtMs, nearestStep, partHint, partLabel, stepChart, yTicks, type Analysis, type Part, type Step } from "./analysis";

/** 今の中身の内訳の帯と凡例 */
export function BreakdownBar({ parts, compact }: { parts: Part[]; compact?: boolean }) {
  const bar = breakdownBar(parts);
  if (bar.length === 0) return null;
  const legend = compact ? [...bar].sort((a, b) => b.tokens - a.tokens).slice(0, 4) : bar;
  return (
    <div className="ctx-bd">
      <div className="ctx-bd-bar" role="img" aria-label={bar.map((b) => `${partLabel(b.kind)} ${fmtTokens(b.tokens)}`).join(", ")}>
        {bar.map((b) => (
          <i key={b.kind} className={`ctx-part-${b.kind}`} style={{ width: `${(b.ratio * 100).toFixed(2)}%` }} title={tr(`${partLabel(b.kind)} ${fmtTokens(b.tokens)}（${fmtPct(b.ratio * 100)}）`, `${partLabel(b.kind)} ${fmtTokens(b.tokens)} (${fmtPct(b.ratio * 100)})`)} />
        ))}
      </div>
      <div className="ctx-bd-legend">
        {legend.map((b) => (
          <span key={b.kind} title={partHint(b.kind)}>
            <i className={`ctx-part-${b.kind}`} />
            {partLabel(b.kind)} <b>{fmtTokens(b.tokens)}</b>
          </span>
        ))}
      </div>
    </div>
  );
}

/** 応答ごとの量の推移。ホバーした応答の量・増え方・その間に入ったものを下に出す */
export function StepChart({ a, warnTokens, width = 300, height = 64 }: { a: Analysis; warnTokens: number; width?: number; height?: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const steps = a.steps;
  if (steps.length < 2) return null;
  const max = Math.max(...steps.map((s) => s.tokens));
  const { top, guide } = chartTop(max, warnTokens);
  const ch = stepChart(steps, width, height, top);
  const ticks = yTicks(top);
  const runStart = a.resumed && a.runStartStep != null && a.runStartStep > 0 ? ch.x(a.runStartStep) : null;
  const h = hover != null ? steps[hover] : null;
  const shown = h ?? steps[steps.length - 1];
  const idx = hover ?? steps.length - 1;
  return (
    <div className="ctx-chart">
      <div className="ctx-chart-plot">
        <svg
          className="ctx-spark"
          width={width}
          height={height}
          viewBox={`0 0 ${width} ${height}`}
          preserveAspectRatio="none"
          role="img"
          aria-label={tr("応答ごとの量の推移", "Size per response over time")}
          onMouseMove={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            setHover(nearestStep(steps.length, (e.clientX - r.left) / Math.max(1, r.width)));
          }}
          onMouseLeave={() => setHover(null)}
        >
          {ticks.map((t) => (
            <line key={t} x1="0" x2={width} y1={ch.y(t)} y2={ch.y(t)} className="ctx-spark-grid" />
          ))}
          {guide && <line x1="0" x2={width} y1={ch.y(warnTokens)} y2={ch.y(warnTokens)} className="ctx-spark-guide" />}
          {runStart != null && <line x1={runStart} x2={runStart} y1="0" y2={height} className="ctx-spark-run" />}
          {ch.compactX.map((x, i) => (
            <line key={i} x1={x} x2={x} y1="0" y2={height} className="ctx-spark-compact" />
          ))}
          <path d={ch.d} className="ctx-spark-line" />
          {hover != null && <line x1={ch.x(hover)} x2={ch.x(hover)} y1="0" y2={height} className="ctx-spark-cursor" />}
          {hover != null && <circle cx={ch.x(hover)} cy={ch.y(steps[hover].tokens)} r="2.5" className="ctx-spark-dot" />}
        </svg>
        <div className="ctx-chart-axis dim">
          {ticks.map((t) => (
            <span key={t} style={{ bottom: `${(t / top) * 100}%` }}>
              {fmtTick(t)}
            </span>
          ))}
          {guide && (
            <span className="ctx-warn" style={{ bottom: `${(warnTokens / top) * 100}%` }} title={tr("目安（設定）", "Guide (Settings)")}>
              {fmtTick(warnTokens)}
            </span>
          )}
        </div>
      </div>
      <div className="ctx-chart-legend dim small">
        {tr(`応答 ${idx + 1 + a.stepsOmitted}/${steps.length + a.stepsOmitted}`, `Response ${idx + 1 + a.stepsOmitted}/${steps.length + a.stepsOmitted}`)}
        {ch.compactX.length > 0 && tr("・点線は圧縮", " · dotted lines are compactions")}
        {runStart != null && tr("・縦線から後がこの起動", " · this launch starts at the vertical line")}
      </div>
      <StepDetail a={a} s={shown} />
    </div>
  );
}

/** 1回の応答の量と、その前の応答からの増え方・入ったもの */
function StepDetail({ a, s }: { a: Analysis; s: Step }) {
  const req = s.request != null ? a.requests[s.request] : null;
  return (
    <div className="ctx-step">
      <div className="ctx-step-head">
        <span className="dim">{fmtTime(s.ts)}</span>
        <b>{fmtTokens(s.tokens)}</b>
        {s.afterCompact ? <span className="dim">{tr("圧縮の直後", "Right after compaction")}</span> : <span className={`ctx-${deltaTone(s.delta)}`}>{fmtDelta(s.delta)}</span>}
      </div>
      {req && (
        <div className="dim small ellipsis" title={req.text}>
          {tr("依頼：", "Request: ")}
          {req.text}
        </div>
      )}
      {s.adds.length > 0 && (
        <ul className="ctx-adds">
          {s.adds.map((x, i) => (
            <li key={i}>
              <span className="ellipsis mono" title={addText(x)}>
                {addText(x)}
              </span>
              <span className="num">≈{fmtTokens(x.tokens)}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** セッションの「コンテキスト」に出す分析の全体 */
export function AnalysisDetail({ a, warnTokens }: { a: Analysis; warnTokens: number }) {
  if (!a.available) return a.reason ? <div className="dim small">{a.reason}</div> : null;
  const hit = cacheHitPct(a.cache);
  const reqs = a.requests.slice(-50);
  const reqOffset = a.requests.length - reqs.length;
  const firstIdx = a.requestsOmitted + reqOffset;
  return (
    <div className="ctx-analysis">
      {a.breakdown.length > 0 && (
        <>
          <h4 className="ctx-h">
            <Hint text={tr("最後の圧縮の後（なければ最初）からの実測の増え方を、会話ログに入ったものの概算で分けた内訳", "Measured growth since the last compaction (or the start), split by an estimate of what entered the conversation log")}>{tr(`今の中身 ${fmtTokens(a.current)}（概算）`, `What fills it now: ${fmtTokens(a.current)} (estimate)`)}</Hint>
          </h4>
          <BreakdownBar parts={a.breakdown} />
        </>
      )}
      <StepChart a={a} warnTokens={warnTokens} width={560} height={90} />
      <KV
        items={[
          [
            <Hint key="f" text={tr("会話の最初の応答の時点の量。CLI本体の指示・ツールの定義・指示ファイル・最初の依頼", "Size at the conversation's first response: the CLI's own instructions and tool definitions, instruction files, the first request")}>{tr("会話の始まり", "Conversation start")}</Hint>,
            a.firstTokens != null ? `${fmtTokens(a.firstTokens)}${a.cliTokens != null && a.estimateTokens != null ? tr(`（指示ファイルなど ${approx(a.estimateTokens)}＋CLI本体など ${fmtTokens(a.cliTokens)}）`, ` (instruction files etc. ${approx(a.estimateTokens)} + CLI itself etc. ${fmtTokens(a.cliTokens)})`) : ""}` : "—",
          ],
          [
            <Hint key="c" text={tr("入力のうちキャッシュから読んだ割合。低いと応答が遅く、利用枠も多く使います", "Share of input read from the cache. Low means slower replies and more quota used")}>{tr("キャッシュ", "Cache")}</Hint>,
            hit != null ? tr(`${fmtPct(hit)} を読み込み（作成 ${fmtTokens(a.cache.write)}・なし ${fmtTokens(a.cache.uncached)}）`, `${fmtPct(hit)} read (written ${fmtTokens(a.cache.write)}, uncached ${fmtTokens(a.cache.uncached)})`) : "—",
          ],
          [tr("応答・出力", "Responses, output"), tr(`${a.cache.steps}回・出力 ${fmtTokens(a.cache.output)}`, `${plural(a.cache.steps, "response")} · ${fmtTokens(a.cache.output)} output`)],
          ...(a.images > 0 ? [[tr("画像", "Images"), tr(`${a.images}枚（量は数えていません）`, `${a.images} (not counted)`)] as [string, string]] : []),
        ]}
      />
      {reqs.length > 0 && (
        <>
          <h4 className="ctx-h">
            <Hint text={tr("依頼の前の量から、依頼の最後の応答の量までの増え方（実測）。圧縮があれば圧縮の後から。右はその依頼でいちばん大きく入ったもの（概算）", "Growth from before the request to its last response (measured), counted from after a compaction if one happened. On the right: the largest thing that entered during it (estimate)")}>{tr(`依頼ごと（${a.requests.length + a.requestsOmitted}件）`, `Per request (${a.requests.length + a.requestsOmitted})`)}</Hint>
          </h4>
          {firstIdx > 0 && <div className="dim small">{tr(`古い ${firstIdx} 件は省いています`, `${firstIdx} older ones not shown`)}</div>}
          <table className="tbl ctx-tbl ctx-req-tbl">
            <thead>
              <tr>
                <th>#</th>
                <th>{tr("依頼", "Request")}</th>
                <th className="num">{tr("増えた", "Growth")}</th>
                <th className="num">{tr("応答", "Resp.")}</th>
                <th className="num">{tr("ツール", "Tools")}</th>
                <th className="num">{tr("時間", "Time")}</th>
                <th>{tr("いちばん大きく入ったもの", "Largest addition")}</th>
              </tr>
            </thead>
            <tbody>
              {reqs.map((r, i) => (
                <tr key={i}>
                  <td className="dim small num">{firstIdx + i + 1}</td>
                  <td className="fill">
                    <div className="ellipsis small" title={r.text}>
                      {r.text || "—"}
                    </div>
                  </td>
                  <td className={`num small nowrap ctx-${deltaTone(r.delta)}`}>
                    {fmtDelta(r.delta)}
                    {r.compacted && <span className="dim" title={tr("この依頼の途中で圧縮した（圧縮の後から数えています）", "Compacted during this request (counted from after it)")}> ↺</span>}
                  </td>
                  <td className="num small">{r.steps}</td>
                  <td className="num small">{r.tools}</td>
                  <td className="num small nowrap">{fmtMs(r.durationMs)}</td>
                  <td className="ctx-req-top">
                    {r.top[0] && (
                      <div className="ellipsis mono small" title={r.top.map((x) => `${addText(x)} ≈${fmtTokens(x.tokens)}`).join("\n")}>
                        {addText(r.top[0])} <span className="dim">≈{fmtTokens(r.top[0].tokens)}</span>
                      </div>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {a.compactions.length > 0 && (
        <>
          <h4 className="ctx-h">{tr(`圧縮（${a.compactions.length}回）`, `Compactions (${a.compactions.length})`)}</h4>
          <table className="tbl ctx-tbl">
            <tbody>
              {a.compactions.map((c, i) => (
                <tr key={i}>
                  <td className="small dim nowrap">{fmtTime(c.ts)}</td>
                  <td className="fill small">
                    {fmtTokens(c.preTokens)} → {fmtTokens(c.postTokens)}
                    {c.preTokens != null && c.postTokens != null && <span className="dim">{tr(`（${fmtTokens(c.preTokens - c.postTokens)} 空いた）`, ` (${fmtTokens(c.preTokens - c.postTokens)} freed)`)}</span>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {a.repeats.length > 0 && (
        <>
          <h4 className="ctx-h">
            <Hint text={tr("同じファイルを何度も読んだ・同じコマンドを何度も動かした。結果はそのたびに会話に入ります", "The same file read or the same command run more than once. Each result enters the conversation again")}>{tr("繰り返し", "Repeated")}</Hint>
          </h4>
          <table className="tbl ctx-tbl">
            <tbody>
              {a.repeats.map((r, i) => (
                <tr key={i}>
                  <td className="small nowrap">{r.tool}</td>
                  <td className="fill">
                    <div className="mono small ellipsis" title={r.label}>
                      {r.label}
                    </div>
                  </td>
                  <td className="num small nowrap">{tr(`${r.count}回`, `×${r.count}`)}</td>
                  <td className="num small nowrap">≈{fmtTokens(r.tokens)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {a.subagents.length > 0 && (
        <>
          <h4 className="ctx-h">
            <Hint text={tr("サブエージェントはそれぞれ別のコンテキストで動きます。親の会話に入るのは返した結果だけです", "Each subagent runs in its own context. Only what it returns enters the parent conversation")}>{tr("サブエージェント", "Subagents")}</Hint>
          </h4>
          <table className="tbl ctx-tbl">
            <thead>
              <tr>
                <th />
                <th className="num">{tr("使った", "Used")}</th>
                <th className="num">{tr("返した", "Returned")}</th>
              </tr>
            </thead>
            <tbody>
              {a.subagents.map((s, i) => (
                <tr key={i}>
                  <td className="fill">
                    <div className="ellipsis small" title={s.label}>
                      {s.label || s.agentType || "—"}
                      {s.agentType && s.label && <span className="dim"> · {s.agentType}</span>}
                    </div>
                  </td>
                  <td className="num small">{fmtTokens(s.used)}</td>
                  <td className="num small">≈{fmtTokens(s.returned)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </div>
  );
}
