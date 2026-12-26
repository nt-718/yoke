// 活動履歴（DEC-20261126-activity-history-per-request）：依頼ごとに、ツール呼出（対象・結果・承認待ち・所要時間）と応答の1行目を並べる。
// データはRustの run_activity（会話ログ＋hooksの観測＋承認待ちの記録）。本文はDBに保存されていない。
import { useEffect } from "react";
import { call } from "../../../shared/api/ipc";
import { useQuery } from "../../../shared/api/useQuery";
import { ErrorBox, Loading, Pill } from "../../../shared/ui";
import { hm, outcomeLabel, stepTarget, toolMeta, toolStatusLabel, turnSummary, type Step, type Turn } from "./activityView";
import { tr } from "../../../shared/i18n";
import { fmtTokens } from "../../../shared/format";
import { fmtMs, shortModel, workStateLabel, type AgentList } from "./agentsView";

/** runの活動履歴を取得して表示する。新しい依頼を上に */
export function ActivityPanel({ runId, live }: { runId: string; live: boolean }) {
  const q = useQuery(["runs", "attention", "sessions"], () => call<any>("run_activity", { runId }), [runId]);
  // 会話ログはファイルへの追記で増え、変更通知がない（Codexはhooksもない）ので、稼働中は読み直す
  useEffect(() => {
    if (!live) return;
    const t = setInterval(q.reload, 3000);
    return () => clearInterval(t);
  }, [live, q.reload]);
  if (q.error) return <ErrorBox error={q.error} />;
  if (!q.data) return <Loading />;
  return (
    <>
      <AgentTree runId={runId} live={live} />
      <ActivityTimeline data={q.data} />
    </>
  );
}

/** サブエージェントの呼出（入れ子は字下げ）とバックグラウンドの作業の一覧（DEC-20261210-show-subagents-and-background）。なければ出さない */
function AgentTree({ runId, live }: { runId: string; live: boolean }) {
  const q = useQuery(["runs"], () => call<AgentList>("conversation_agents", { runId }), [runId]);
  useEffect(() => {
    if (!live) return;
    const t = setInterval(q.reload, 3000);
    return () => clearInterval(t);
  }, [live, q.reload]);
  const d = q.data;
  if (!d || (d.agents.length === 0 && d.background.length === 0)) return null;
  return (
    <div className="act-agents">
      <h4 className="ctx-h">{tr("サブエージェント・バックグラウンドの作業", "Subagents and background work")}</h4>
      <ol className="act-steps">
        {d.agents.map((a) => {
          const st = workStateLabel(a.state);
          const meta = [a.agentType, shortModel(a.model), a.toolUses != null ? tr(`ツール${a.toolUses}回`, `${a.toolUses} tools`) : null, a.ctxTokens != null ? `ctx ${fmtTokens(a.ctxTokens)}` : null, a.durationMs != null ? fmtMs(a.durationMs) : null].filter(Boolean);
          return (
            <li key={a.toolUseId} className="act-step" style={{ paddingLeft: `${(a.depth - 1) * 16}px` }}>
              <span className="act-time">{hm(a.startedAt)}</span>
              <span className="act-tool">{a.depth > 1 ? "↳ " : ""}{a.background ? tr("サブ（バックグラウンド）", "Sub (background)") : tr("サブ", "Sub")}</span>
              <span className="act-title ellipsis" title={a.description}>
                {a.description || "—"}
              </span>
              <span className="act-meta">
                <Pill tone={st.tone}>{st.label}</Pill>
                {meta.length > 0 && <span className="dim">{meta.join(tr("・", " · "))}</span>}
              </span>
            </li>
          );
        })}
        {d.background.map((b) => {
          const st = workStateLabel(b.state);
          return (
            <li key={b.toolUseId} className="act-step">
              <span className="act-time">{hm(b.startedAt)}</span>
              <span className="act-tool">{tr("バックグラウンド", "Background")} {b.name}</span>
              <span className="act-title ellipsis" title={b.summary ?? b.title}>
                {b.title || "—"}
              </span>
              <span className="act-meta">
                <Pill tone={st.tone}>{st.label}</Pill>
              </span>
            </li>
          );
        })}
      </ol>
    </div>
  );
}

/** run_activity の結果を表示する（取得はしない） */
export function ActivityTimeline({ data }: { data: any }) {
  const conv = data.conversation ?? {};
  const tl = data.timeline ?? { before: [], turns: [], turnsOmitted: 0 };
  const turns: Turn[] = [...tl.turns].reverse();
  const before: Step[] = tl.before ?? [];
  return (
    <div className="act">
      {!conv.available && <div className="notice small">{conv.reason || tr("会話ログなし", "No conversation log")}</div>}
      {conv.located === "estimated" && <div className="dim small">{tr("推定した会話ログ", "Inferred conversation log")}</div>}
      {turns.length === 0 && before.length === 0 && <div className="dim small">{tr("なし", "None")}</div>}
      {turns.map((t, i) => (
        <TurnCard key={t.index} t={t} open={i === 0} />
      ))}
      {tl.turnsOmitted > 0 && <div className="dim small">{tr(<>ほか {tl.turnsOmitted}</>, <>{tl.turnsOmitted} more</>)}</div>}
      {before.length > 0 && (
        <ol className="act-steps act-before">
          {before.map((s, i) => (
            <StepRow key={i} s={s} />
          ))}
        </ol>
      )}
    </div>
  );
}

function TurnCard({ t, open }: { t: Turn; open: boolean }) {
  const oc = outcomeLabel(t.outcome);
  return (
    <details className="act-turn" open={open}>
      <summary>
        <span className="act-head">
          <span className="act-time">{hm(t.startedAt)}</span>
          <span className="dim">{tr(<>依頼{t.index}</>, <>Request {t.index}</>)}</span>
          {oc && <Pill tone={oc.tone}>{oc.label}</Pill>}
        </span>
        <span className="act-prompt" title={t.prompt}>
          {t.prompt || tr("（本文なし）", "(No text)")}
        </span>
        <span className="act-sum">{turnSummary(t)}</span>
      </summary>
      <ol className="act-steps">
        {t.stepsOmitted > 0 && <li className="dim small">{tr(<>ほか {t.stepsOmitted}</>, <>{t.stepsOmitted} more</>)}</li>}
        {t.steps.map((s, i) => (
          <StepRow key={i} s={s} />
        ))}
        {t.reply && (
          <li className="act-reply" title={tr("この依頼への最後の応答の1行目", "First line of the last response to this request")}>
            {tr(<>応答: {t.reply}</>, <>Response: {t.reply}</>)}
          </li>
        )}
      </ol>
    </details>
  );
}

function StepRow({ s }: { s: Step }) {
  if (s.type === "note") {
    return (
      <li className={`act-step act-note tone-${s.tone}`}>
        <span className="act-time">{hm(s.ts)}</span>
        <span className="act-note-text">{s.text}</span>
      </li>
    );
  }
  const st = toolStatusLabel(s.status);
  const meta = toolMeta(s);
  return (
    <li className={`act-step is-${s.status}`}>
      <span className="act-time">{hm(s.ts)}</span>
      <span className="act-tool">{s.name}</span>
      <span className="act-title ellipsis" title={s.title}>
        {stepTarget(s.name, s.title) || "—"}
      </span>
      {(st || meta.length > 0) && (
        <span className="act-meta">
          {st && <Pill tone={st.tone}>{st.label}</Pill>}
          {meta.length > 0 && <span className="dim">{meta.join(tr("・", " · "))}</span>}
        </span>
      )}
    </li>
  );
}
