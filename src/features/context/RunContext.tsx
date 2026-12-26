// セッションの「詳細」に出す文脈の振り返り（DEC-20261205-context-review）：起動時・見積もり・最大・圧縮、読まれた指示ファイル、大きかったツールの出力。
// analysis のときは会話ログの分析（DEC-20261212-context-trend-analysis）も出す（入力欄の右下の内訳の「分析」から開く）。
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { KV } from "../../shared/ui";
import { fmtTokens } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { approx } from "./ContextEstimate";
import { AnalysisDetail } from "./ContextAnalysis";
import type { Analysis } from "./analysis";

export function RunContext({ runId, analysis }: { runId: string; analysis?: boolean }) {
  const q = useQuery(["runs"], () => call<any>("run_context", { runId }), [runId]);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  // 会話ログの分析（DEC-20261212-context-trend-analysis）。会話ログ全体を読むので、変更の通知では読み直さない
  const an = useQuery<Analysis>([], () => (analysis ? call<Analysis>("context_analysis", { runId }) : Promise.resolve(undefined as unknown as Analysis)), [runId, analysis]);
  const d = q.data;
  if (!d) return null;
  // status line・フックの値がなければ、会話ログの分析（DEC-20261212-context-trend-analysis）で補う。再開では会話ログに前の起動の分も入るので、起動時・最大は補わない
  const a = an.data?.available ? an.data : null;
  const first = d.firstTokens ?? (!d.resumed ? (a?.firstTokens ?? null) : null);
  const peak = d.peakTokens ?? (!d.resumed && a && a.steps.length > 0 && a.stepsOmitted === 0 ? Math.max(...a.steps.map((s) => s.tokens)) : null);
  const now = d.current?.usedTokens ?? a?.current ?? null;
  const compactions = Math.max(d.compactions ?? 0, !d.resumed ? (a?.compactions.length ?? 0) : 0);
  const heavy: any[] = d.heavyOutputs ?? [];
  const totals: any[] = d.toolTotals ?? [];
  return (
    <>
      <h3>{tr("文脈", "Context")}</h3>
      <KV
        items={[
          [d.resumed ? tr("再開時", "At resume") : tr("起動時", "At start"), first != null ? `${fmtTokens(first)}${!d.resumed && d.estimate?.startTokens != null ? tr(`（見積もり ${approx(d.estimate.startTokens)}＋CLI本体）`, ` (estimate ${approx(d.estimate.startTokens)} + the CLI itself)`) : ""}` : "—"],
          [tr("最大", "Peak"), fmtTokens(peak)],
          [tr("今", "Now"), fmtTokens(now)],
          [tr("圧縮", "Compactions"), compactions != null ? tr(`${compactions}回`, `${compactions}`) : "—"],
        ]}
      />
      {analysis && an.data && <AnalysisDetail a={an.data} warnTokens={Number(settings.data?.contextWarnTokens ?? 200_000)} />}
      {d.loads.length > 0 && (
        <>
          <h4 className="ctx-h">{tr(`読まれた指示ファイル（${d.loads.length}件）`, `Instruction files read (${d.loads.length})`)}</h4>
          <table className="tbl ctx-tbl">
            <tbody>
              {d.loads.map((l: any) => (
                <tr key={l.path}>
                  <td className="fill">
                    <div className="mono small ellipsis" title={l.path}>
                      {l.path}
                    </div>
                  </td>
                  <td className="dim small nowrap">{l.loadReason ?? "—"}</td>
                  <td className="num small">{l.chars != null ? tr(`${l.chars}字`, `${l.chars} chars`) : "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {heavy.length > 0 && (
        <>
          <h4 className="ctx-h">{tr("大きかったツールの出力", "Largest tool outputs")}</h4>
          <table className="tbl ctx-tbl">
            <tbody>
              {heavy.map((o: any, i: number) => (
                <tr key={i}>
                  <td className="nowrap small">{o.tool}</td>
                  <td className="fill">
                    <div className="mono small ellipsis" title={o.summary}>
                      {o.summary || "—"}
                    </div>
                  </td>
                  <td className="num small">{fmtTokens(o.tokens)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {totals.length > 0 && (
            <div className="dim small">
              {totals
                .slice(0, 5)
                .map((t: any) => tr(`${t.tool} ${t.count}回・${fmtTokens(t.tokens)}`, `${t.tool} ×${t.count} · ${fmtTokens(t.tokens)}`))
                .join(tr("、", ", "))}
            </div>
          )}
        </>
      )}
    </>
  );
}

/** ダッシュボードの「重い会話」：最近30日の、最大の量が多いセッション */
export function RecentContext({ runs, onOpen, warnTokens }: { runs: any[]; onOpen: (runId: string) => void; warnTokens: number }) {
  return (
    <table className="tbl ctx-tbl">
      <thead>
        <tr>
          <th>{tr("セッション", "Session")}</th>
          <th className="num">{tr("起動時", "Start")}</th>
          <th className="num">{tr("最大", "Peak")}</th>
          <th className="num">{tr("圧縮", "Comp.")}</th>
        </tr>
      </thead>
      <tbody>
        {runs.map((r) => (
          <tr key={r.runId} className="click" onClick={() => onOpen(r.runId)}>
            <td className="fill">
              <div className="ellipsis">{r.sessionTitle ?? r.taskTitle}</div>
              <div className="dim small ellipsis">{r.projectName}</div>
            </td>
            <td className="num small">{fmtTokens(r.ctxFirstTokens ?? null)}</td>
            <td className={`num small ${warnTokens > 0 && r.ctxPeakTokens >= warnTokens ? "ctx-warn" : ""}`}>{fmtTokens(r.ctxPeakTokens)}</td>
            <td className="num small">{r.ctxCompactions}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
