// 入力欄の右下のコンテキストの量（DEC-20261210-context-size-breakdown）：円の目盛りと割合。押すと内訳（今・起動時・最大・圧縮・推移・サブエージェント）。
// 内訳には会話ログの分析（DEC-20261212-context-trend-analysis）：今の中身の帯と、ホバーでその応答までに入ったものを出す。「分析」で全体を開く。
// 今の量は status line（Claude Code）か会話ログの token_count（Codex）の実測。累積のトークンではない。
import { useEffect, useRef, useState } from "react";
import { fmtPct, fmtTokens } from "../../shared/format";
import { plural, tr } from "../../shared/i18n";
import { call } from "../../shared/api/ipc";
import { Button } from "../../shared/ui";
import { useQuery } from "../../shared/api/useQuery";
import { chartTop, type Analysis } from "./analysis";
import { BreakdownBar, StepChart } from "./ContextAnalysis";
import { approx } from "./ContextEstimate";
import { ctxLevel, ctxRatio, ctxText, type CtxGauge } from "./gauge";
import { autocompactFromArgv, sparkPath, type AgentRow, type CtxPoint } from "../sessions/activity/agentsView";

/** 内訳の下に足す、このセッションの合計（tok・推定費用。DEC-20261212-merge-status-into-input）。今の量とは別の値なので足し合わせない */
type UsageRow = { label: string; value: string; title: string };

const R = 6;
const C = 2 * Math.PI * R;

export function CtxMeter({ run, gauge, warnTokens, points, agents, usage, onContinue, onDetails }: { run: any; gauge: CtxGauge; warnTokens: number; points: CtxPoint[]; agents: AgentRow[]; usage?: UsageRow[]; onContinue?: () => void; onDetails?: () => void }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", down);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("mousedown", down);
      window.removeEventListener("keydown", key, true);
    };
  }, [open]);
  const tone = ctxLevel(gauge, warnTokens);
  const ratio = ctxRatio(gauge, warnTokens);
  const label = gauge ? (gauge.usedPercentage != null ? fmtPct(gauge.usedPercentage) : fmtTokens(gauge.usedTokens ?? null)) : "—";
  return (
    <div className="ctx-meter-wrap" ref={box}>
      <button
        className={`ctx-meter ctx-${tone}`}
        onClick={() => setOpen(!open)}
        aria-expanded={open}
        aria-label={tr(`コンテキスト ${ctxText(gauge, false)}`, `Context ${ctxText(gauge, false)}`)}
        title={gauge ? tr(`今の会話の量 ${ctxText(gauge, false)}。押すと内訳`, `Current conversation size ${ctxText(gauge, false)}. Click for details`) : tr("まだ測れていません（最初の応答の後に届きます）", "Not measured yet (arrives after the first response)")}
      >
        <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r={R} className="ctx-ring-bg" />
          {ratio != null && <circle cx="8" cy="8" r={R} className="ctx-ring" strokeDasharray={`${(ratio * C).toFixed(2)} ${C.toFixed(2)}`} transform="rotate(-90 8 8)" />}
        </svg>
        <span>{label}</span>
      </button>
      {open && <CtxPopover run={run} gauge={gauge} warnTokens={warnTokens} points={points} agents={agents} usage={usage} onContinue={onContinue && (() => (setOpen(false), onContinue()))} onDetails={onDetails && (() => (setOpen(false), onDetails()))} />}
    </div>
  );
}

function CtxPopover({ run, gauge, warnTokens, points, agents, usage, onContinue, onDetails }: { run: any; gauge: CtxGauge; warnTokens: number; points: CtxPoint[]; agents: AgentRow[]; usage?: UsageRow[]; onContinue?: () => void; onDetails?: () => void }) {
  const tone = ctxLevel(gauge, warnTokens);
  const ratio = ctxRatio(gauge, warnTokens);
  const auto = autocompactFromArgv(run.argvPublic);
  const win = gauge?.windowSize ?? null;
  // 会話ログの分析（DEC-20261212-context-trend-analysis）。開いたときと、応答が増えたときに読み直す
  const q = useQuery<Analysis>([], () => call<Analysis>("context_analysis", { runId: run.runId }), [run.runId, points.length]);
  const a = q.data?.available ? q.data : null;
  // 分析がまだなら、これまでどおりの点で描く
  const { top, guide } = chartTop(Math.max(...points.map((p) => p.tokens), 1), warnTokens);
  const W = 300;
  const H = 56;
  const spark = sparkPath(points, W, H, top);
  const est = run.ctxEstimate;
  const resumed = Array.isArray(run.argvPublic) && run.argvPublic.includes("--resume");
  const subs = agents.filter((x) => x.ctxTokens != null);
  // フックで数えた回数と、会話ログの圧縮の境目の多いほう（再開では会話ログに前の起動の分も入るので、フックの値だけ）
  const logCompactions = a ? a.compactions.length : points.filter((p) => p.compact).length;
  const compactions = resumed ? (run.ctxCompactions ?? logCompactions) : Math.max(run.ctxCompactions ?? 0, logCompactions);
  const used = gauge?.usedTokens ?? null;
  const left = warnTokens > 0 && used != null ? warnTokens - used : null;
  return (
    <div className="ctx-pop" role="dialog" aria-label={tr("コンテキスト", "Context")}>
      <div className="ctx-pop-head">
        <b>{tr("コンテキスト", "Context")}</b>
        <span className="dim small">{tr("今の会話が占める量（累積ではありません）", "What the conversation occupies now (not cumulative)")}</span>
      </div>
      <div className="ctx-pop-big">
        <b>{fmtTokens(used)}</b>
        {win != null && <span className="dim"> / {fmtTokens(win)}</span>}
        {gauge?.usedPercentage != null && <span className={`ctx-${tone}`}> · {fmtPct(gauge.usedPercentage)}</span>}
      </div>
      <div className={`meter ${tone === "high" ? "crit" : tone === "warn" ? "warn" : ""}`}>
        <i style={{ width: `${Math.round((ratio ?? 0) * 100)}%` }} />
      </div>
      {a && a.breakdown.length > 0 && (
        <>
          <div className="dim small">{tr("今の中身（概算）", "What fills it now (estimate)")}</div>
          <BreakdownBar parts={a.breakdown} compact />
        </>
      )}
      {a && a.steps.length >= 2 ? (
        <StepChart a={a} warnTokens={warnTokens} width={W} height={H} />
      ) : (
        spark.d && (
          <>
            <div className="dim small">{tr(`応答ごとの推移（${points.length}点）`, `Per response (${plural(points.length, "point")})`)}</div>
            <svg className="ctx-spark" width={W} height={H} viewBox={`0 0 ${W} ${H}`} role="img" aria-label={tr("応答ごとの量の推移", "Size per response over time")}>
              {guide && <line x1="0" x2={W} y1={H - (warnTokens / top) * H} y2={H - (warnTokens / top) * H} className="ctx-spark-guide" />}
              {spark.compactX.map((x, i) => (
                <line key={i} x1={x} x2={x} y1="0" y2={H} className="ctx-spark-compact" />
              ))}
              <path d={spark.d} className="ctx-spark-line" />
            </svg>
          </>
        )
      )}
      <table className="ctx-pop-tbl">
        <tbody>
          {run.ctxFirstTokens != null && (
            <tr>
              <th>{resumed ? tr("再開時", "At resume") : tr("起動時", "At start")}</th>
              <td>{fmtTokens(run.ctxFirstTokens)}</td>
            </tr>
          )}
          {resumed && a?.firstTokens != null && (
            <tr>
              <th>{tr("会話の始まり", "Conversation start")}</th>
              <td>{fmtTokens(a.firstTokens)}</td>
            </tr>
          )}
          {!resumed && est?.startTokens != null && (
            <tr>
              <th>{tr("起動時に読む指示", "Instructions read at start")}</th>
              <td>{tr(`${approx(est.startTokens)}（${est.files ?? 0}ファイル）`, `${approx(est.startTokens)} (${plural(est.files ?? 0, "file")})`)}</td>
            </tr>
          )}
          {run.ctxPeakTokens != null && (
            <tr>
              <th>{tr("最大", "Peak")}</th>
              <td>{fmtTokens(run.ctxPeakTokens)}</td>
            </tr>
          )}
          <tr>
            <th>{tr("圧縮", "Compactions")}</th>
            <td>{tr(`${compactions}回`, `${compactions}`)}</td>
          </tr>
          {run.adapter === "claude_code" && (
            <tr>
              <th>{tr("自動で圧縮する量", "Auto-compact at")}</th>
              <td>{auto ? fmtTokens(auto) : tr("CLIの既定", "CLI default")}</td>
            </tr>
          )}
          {warnTokens > 0 && (
            <tr>
              <th>{tr("目安（設定）", "Guide (Settings)")}</th>
              <td>
                {fmtTokens(warnTokens)}
                {left != null && <span className={left <= 0 ? "ctx-warn" : "dim"}>{left > 0 ? tr(`・あと ${fmtTokens(left)}`, ` · ${fmtTokens(left)} left`) : tr("・超えています", " · over")}</span>}
              </td>
            </tr>
          )}
        </tbody>
      </table>
      {subs.length > 0 && (
        <>
          <div className="ctx-pop-sub dim small">{tr("サブエージェント（それぞれ別のコンテキスト。上の量には足しません）", "Subagents (each has its own context; not added above)")}</div>
          <table className="ctx-pop-tbl">
            <tbody>
              {subs.slice(-6).map((x) => (
                <tr key={x.toolUseId}>
                  <th className="ellipsis" title={x.description}>
                    {x.description || x.agentType || "—"}
                  </th>
                  <td>{fmtTokens(x.ctxTokens)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {usage && usage.length > 0 && (
        <>
          <div className="ctx-pop-sub dim small">{tr("このセッションの合計（上の量とは別）", "This session's totals (separate from the size above)")}</div>
          <table className="ctx-pop-tbl">
            <tbody>
              {usage.map((u) => (
                <tr key={u.label} title={u.title}>
                  <th>{u.label}</th>
                  <td>{u.value}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <div className="ctx-pop-actions">
        {onDetails && (
          <Button size="sm" onClick={onDetails}>
            {tr("分析", "Analysis")}
          </Button>
        )}
        {onContinue && (
          <Button size="sm" variant={tone === "ok" ? undefined : "primary"} onClick={onContinue}>
            {tr("新しいセッションで続ける", "Continue in a new session")}
          </Button>
        )}
      </div>
    </div>
  );
}
