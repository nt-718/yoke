// 任せた作業の「進み具合」（DEC-20261226-hand-off）：いま・次に声をかけるとき・工程・報告・条件・履歴。
// 合格と完了は yoke が決める（DEC-20261226-task-orchestration）。決めてもらう画面は AskPanel。
import { useContext, useState, type ReactNode } from "react";
import { call, IpcError, newRequestId } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { askConfirm } from "../../shared/confirm";
import { notifyOnFail, toastError } from "../../shared/notify";
import { fmtTime } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Button, Card, ErrorBox, Hint, Pill } from "../../shared/ui";
import { doneText, nextText, nowText, stepName, type ActiveWork } from "./active";
import { ArtifactView, type ArtifactRef } from "./ArtifactView";
import { AskPanel, Lines } from "./AskPanel";
import { actorLabel, eventLabel, execState, FINISHED, gateDetail, gateKind, gateOutcome, request, stepMark, stepState, stopped, unmetText } from "./model";
import { closeSheet, openWork, SheetBack, showSheet, useWorkSheets } from "./sheet";
import { useActiveWork } from "./useActive";
import "./executions.css";

export interface ExecutionState {
  /** このタスクの、任せた作業（新しい順） */
  rows: any[];
  /** 見ている回 */
  e: any | null;
  error: IpcError | null;
  reload: () => void;
  pick: (id: string) => void;
}

/** タスクの、任せた作業。決める画面・進み具合・セッションの呼び名が同じものを使う。execId：はじめに見せる回（既定は新しい回） */
export function useExecution(taskId: string, execId: string | null = null): ExecutionState {
  const list = useQuery(["executions"], () => call<any[]>("execution_list", { taskId }), [taskId]);
  const [picked, pick] = useState(execId);
  const rows = list.data ?? [];
  const id: string | null = rows.some((r) => r.id === picked) ? picked : (rows[0]?.id ?? null);
  const q = useQuery(["executions", "runs", "profiles"], () => (id ? call<any>("execution_get", { id }) : Promise.resolve(null)), [id]);
  return {
    rows,
    e: q.data?.id === id ? (q.data ?? null) : null,
    error: list.error ?? q.error,
    reload: () => {
      list.reload();
      q.reload();
    },
    pick,
  };
}

/** 止める・続ける・取り消す */
function useControls(e: any, reload: () => void) {
  const act = (cmd: "execution_pause" | "execution_cancel") => notifyOnFail(call(cmd, { request: request(e, newRequestId()) })).then(reload);
  const resume = async () => {
    try {
      let r: any;
      try {
        r = await call<any>("execution_resume", { request: request(e, newRequestId()) });
      } catch (err) {
        // 止まる前の操作に確かめる点があるときは、読んでから再開する
        if (!(err instanceof IpcError) || err.code !== "CONFLICT") throw err;
        if (!(await askConfirm({ title: tr("再開の確認", "Confirm resume"), message: err.message, label: tr("再開", "Resume") }))) return;
        const now = await call<any>("execution_get", { id: e.id });
        r = await call<any>("execution_resume", { request: request(now, newRequestId(), { confirmed: true }) });
      }
      // 起動し直したまとめ役の会話へ移り、進み具合はその上に出し続ける
      if (r.launched) openWork({ taskId: e.taskId, id: e.id, parentRunId: r.runId }, e.parentRunId ? [e.parentRunId] : []);
    } catch (err) {
      toastError(err);
    } finally {
      reload();
    }
  };
  const cancel = async () => {
    const ok = await askConfirm({ title: tr("任せた作業の取り消し", "Cancel this work"), message: tr("動いている担当を止めます。ここまでの結果と履歴は残りますが、続きからは再開できません", "Stops the workers. Results and history so far are kept, but it can't be resumed"), label: tr("取り消す", "Cancel the work") });
    if (ok) await act("execution_cancel");
  };
  return { resume, cancel, pause: () => act("execution_pause") };
}

/** 決めていただくこと。一番上に、幅いっぱいで出す。onTalk：会話を、この画面に重ねて見せる */
export function TaskAsk({ x, onTalk }: { x: ExecutionState; onTalk: (runId: string) => void }) {
  const [artifact, setArtifact] = useState<ArtifactRef | null>(null);
  const c = useControls(x.e, x.reload);
  if (x.error) return <ErrorBox error={x.error} onRetry={x.reload} />;
  if (!x.e) return null;
  return (
    <>
      <AskPanel e={x.e} onChanged={x.reload} onArtifact={setArtifact} onOpen={onTalk} onResume={c.resume} />
      {artifact && <ArtifactView execId={x.e.id} a={artifact} onClose={() => setArtifact(null)} />}
    </>
  );
}

export function ExecutionPanel({ x, onTalk }: { x: ExecutionState; onTalk: (runId: string) => void }) {
  if (!x.e) return null;
  return <Progress key={x.e.id} x={x} onTalk={onTalk} />;
}

function Progress({ x, onTalk }: { x: ExecutionState; onTalk: (runId: string) => void }) {
  const e = x.e;
  const c = useControls(e, x.reload);
  const [artifact, setArtifact] = useState<ArtifactRef | null>(null);
  const active = useActiveWork();
  const w = active.data?.find((a) => a.id === e.id) ?? null;
  const st = execState(e.state);
  const done = FINISHED.includes(e.state);
  const total = e.steps.length;
  const passed = e.steps.filter((s: any) => ["passed", "skipped"].includes(s.state)).length;
  return (
    <Card
      title={<Hint text={tr("合格と完了は yoke が判定します。AI の申告や終了だけでは完了になりません", "yoke judges what passes and when it's complete. An AI's claim or exit alone never completes it")}>{tr("進み具合", "Progress")}</Hint>}
      actions={
        <span className="row">
          {x.rows.length > 1 && (
            <select className="select-quiet" value={e.id} onChange={(ev) => x.pick(ev.target.value)} aria-label={tr("任せた回", "Which time")}>
              {x.rows.map((r) => (
                <option key={r.id} value={r.id}>
                  {fmtTime(r.createdAt)} {execState(r.state).label}
                </option>
              ))}
            </select>
          )}
          {total > 0 && <span className="dim small">{doneText(passed, total)}</span>}
          {(done || e.state === "paused") && <Pill tone={st.tone}>{st.label}</Pill>}
          {!done && e.state !== "paused" && (
            <Button size="sm" onClick={c.pause} title={tr("新しい工程を始めません。動いている担当は止めません", "Starts no new steps. Running workers aren't stopped")}>
              {tr("一時停止", "Pause")}
            </Button>
          )}
          {e.state === "paused" && !stopped(e) && (
            <Button size="sm" variant="primary" onClick={c.resume}>
              {tr("再開", "Resume")}
            </Button>
          )}
        </span>
      }
    >
      <div className="col">
        {total > 0 && !done && (
          <div className="exec-bar" aria-hidden="true">
            {e.steps.map((s: any) => (
              <i key={s.id} className={`exec-bar-${stepMark(s.state).tone}`} />
            ))}
          </div>
        )}
        {w && <Now w={w} />}
        {done && e.stopReason && <div className="notice notice-amber small">{e.stopReason.text ?? e.stopReason.code}</div>}
        {e.report && e.state !== "final_review" && <Report e={e} onAgain={c.resume} />}
        {total > 0 && <Steps e={e} onArtifact={setArtifact} onOpen={onTalk} />}
        <details className="advanced">
          <summary>{tr("進み方をくわしく見る", "See the details")}</summary>
          {e.spec && <Criteria e={e} />}
          <div className="row row-wrap">
            {e.parentRunId && (
              <Button size="sm" onClick={() => onTalk(e.parentRunId)}>
                {tr("まとめ役の会話", "The lead's conversation")}
              </Button>
            )}
            {!done && (
              <Button size="sm" variant="ghost" onClick={c.cancel}>
                {tr("任せた作業を取り消す", "Cancel this work")}
              </Button>
            )}
          </div>
          <History id={e.id} steps={e.steps} />
        </details>
      </div>
      {artifact && <ArtifactView execId={e.id} a={artifact} onClose={() => setArtifact(null)} />}
    </Card>
  );
}

function Now({ w }: { w: ActiveWork }) {
  const next = nextText(w);
  return (
    <div>
      <b className={w.waitingFor ? "ask-you" : undefined}>{nowText(w)}</b>
      {next && <div className="dim small">{next}</div>}
    </div>
  );
}

/** 報告：できたこと・まだのこと（結果は、下の工程の行から開く）。完了の前は、まとめ役の申告 */
function Report({ e, onAgain }: { e: any; onAgain: () => void }) {
  const claim = e.report.claim ?? {};
  const verified = e.state === "completed";
  return (
    <div className="exec-report">
      <div className="row">
        <b>{verified ? tr("できあがりました", "It's done") : tr("まとめ役の申告（判定の前）", "What the lead reported (not judged yet)")}</b>
        <div className="spacer" />
        {verified && (
          <Button size="sm" variant="ghost" onClick={onAgain} title={tr("まとめ役の会話に、もう一度報告を頼みます", "Asks the lead to report again")}>
            {tr("もう一度報告", "Report again")}
          </Button>
        )}
      </div>
      <div className="exec-text">{claim.summary}</div>
      {(claim.limitations ?? []).length > 0 && (
        <div className="small">
          <span className="dim">{tr("まだのこと", "Not done")}</span>
          <Lines items={claim.limitations} />
        </div>
      )}
    </div>
  );
}

/** 終わった工程は1行、進んでいる工程だけ条件まで、これからの工程は担当と「あなたが決めます」だけを出す */
function Steps({ e, onArtifact, onOpen }: { e: any; onArtifact: (a: ArtifactRef) => void; onOpen: (runId: string) => void }) {
  return (
    <ol className="exec-steps">
      {e.steps.map((s: any, index: number) => {
        const m = stepMark(s.state);
        const last = s.attempts[s.attempts.length - 1];
        const continued = last?.runId && e.steps[index - 1]?.attempts.at(-1)?.runId === last.runId;
        const now = m.tone === "now" || m.tone === "wait";
        // 返事待ちの理由は上の「決めていただくこと」にある。「空でない」の検査は、合わないときだけ出す
        const unmet = m.tone === "now" ? unmetText(s) : "";
        const gates = m.tone === "now" ? s.gates.filter((g: any) => g.check?.type !== "exists" || g.outcome === "failed" || g.outcome === "unavailable") : [];
        const mine = s.gates.some((g: any) => g.kind === "approval");
        const reused = s.state === "skipped" && s.reason?.reused;
        return (
          <li key={s.id} className={`exec-step exec-step-${m.tone}`}>
            <span className="exec-mark" title={stepState(s.state).label}>
              {m.mark}
              <span className="sr-only">{stepState(s.state).label}</span>
            </span>
            <div className="exec-step-body">
              <div className="row row-wrap">
                <span className="grow">
                  {s.title} <span className="dim small">{s.agent?.name ?? ""}</span>
                  {continued && <span className="dim small"> {tr("前の工程と同じ担当", "Same worker as the previous step")}</span>}
                </span>
                {mine && m.tone !== "done" && s.state !== "skipped" && <span className="ask-you small nowrap">{tr("あなたが決めます", "You decide")}</span>}
                {reused && (
                  <Button size="sm" variant="ghost" onClick={() => onArtifact({ artifactId: reused.artifactId, version: reused.version })}>
                    {tr("再利用した結果", "Reused result")}
                  </Button>
                )}
                {s.artifact && (
                  <Button size="sm" variant="ghost" title={s.artifact.current ? s.artifact.summary : tr("前にやったときの結果です", "From an earlier try")} onClick={() => onArtifact({ artifactId: s.artifact.artifactId, version: s.artifact.version })}>
                    {tr("結果", "Result")}
                  </Button>
                )}
                {last?.runId && (
                  <Button size="sm" variant="ghost" onClick={() => onOpen(last.runId)}>
                    {tr("会話", "Conversation")}
                  </Button>
                )}
              </div>
              {s.state === "skipped" && s.reason?.skipped && <div className="small dim">{s.reason.skipped}</div>}
              {unmet && <div className="small dim">{unmet}</div>}
              {gates.map((g: any) => {
                const o = gateOutcome(g.outcome);
                return (
                  <div key={g.id} className="small exec-gate" title={(g.detail ?? []).join("\n")}>
                    <Pill tone={o.tone}>{o.label}</Pill>
                    <span className="dim">
                      {gateKind(g.kind)} {gateDetail(g)}
                      {g.outcome !== "passed" && g.outcome !== "missing" && g.reason?.text ? tr(`：${g.reason.text}`, `: ${g.reason.text}`) : ""}
                    </span>
                  </div>
                );
              })}
              {now && s.attemptsUsed > 1 && <div className="dim small">{tr(`${s.attemptsUsed}回目（${s.attemptsMax}回まで）`, `Try ${s.attemptsUsed} of ${s.attemptsMax}`)}</div>}
            </div>
          </li>
        );
      })}
    </ol>
  );
}

function Criteria({ e }: { e: any }) {
  const ok = (c: any) => c.gates.length > 0 && c.gates.every((g: any) => g.passed);
  return (
    <div className="col">
      <div>
        {tr("完了の条件", "What counts as done")} <span className="dim small">{`${e.criteria.filter(ok).length} / ${e.criteria.length}`}</span>
      </div>
      <div className="small dim exec-text">{e.spec.goal}</div>
      <ul className="small exec-criteria">
        {e.criteria.map((c: any) => (
          <li key={c.id}>
            <span className={ok(c) ? "exec-ok" : "dim"}>{ok(c) ? tr("済", "Met") : tr("まだ", "Not yet")}</span> {c.text}
          </li>
        ))}
      </ul>
    </div>
  );
}

function History({ id, steps }: { id: string; steps: any[] }) {
  const [open, setOpen] = useState(false);
  return (
    <details className="advanced" onToggle={(ev) => setOpen(ev.currentTarget.open)}>
      <summary>{tr("履歴", "History")}</summary>
      {open && <Events id={id} steps={steps} />}
    </details>
  );
}

function Events({ id, steps }: { id: string; steps: any[] }) {
  const q = useQuery(["executions"], () => call<any[]>("execution_events", { id, after: 0 }), [id]);
  const titleOf = (stepId: string | null): ReactNode => steps.find((s) => s.id === stepId)?.title ?? stepId ?? "";
  return (
    <>
      <ErrorBox error={q.error} onRetry={q.reload} />
      <table className="tbl exec-events">
        <tbody>
          {(q.data ?? []).map((v) => (
            <tr key={v.seq}>
              <td className="dim small nowrap">{fmtTime(v.at)}</td>
              <td className="small nowrap">{actorLabel(v.actor)}</td>
              <td className="small fill">
                {eventLabel(v.kind)}
                {v.toState && v.kind !== "parent_replaced" && <span className="dim"> → {v.kind === "step" ? stepState(v.toState).label : execState(v.toState).label}</span>}
                {v.stepId && <div className="dim">{titleOf(v.stepId)}</div>}
                {v.reason && <div className="dim">{v.reason === "CONTEXT_LIMIT" ? tr("会話が長くなったため", "Context is getting long") : v.reason === "WORKER_HANDOFF" ? tr("担当からの申し出", "Requested by the worker") : v.reason}</div>}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** 会話の見出しから、進み具合をこのペインに重ねて出す（もう一度押すと閉じる）。任せた作業の会話でなければ出さない */
export function ExecutionLink({ runId }: { runId: string }) {
  const open = useWorkSheets((s) => !!s.open[runId]);
  const q = useQuery(["executions"], () => call<any>("execution_for_run", { runId }), [runId]);
  const e = q.data;
  if (!e) return null;
  const st = e.stepId ? stepState(e.attemptState === "returned" ? "rework" : e.attemptState) : execState(e.state);
  return (
    <button className="pane-guide-plan ellipsis" aria-expanded={open} title={open ? tr("進み具合を閉じる", "Close the progress") : tr("進み具合を、このペインで見る", "See the progress in this pane")} onClick={() => (open ? closeSheet(runId) : showSheet(runId, { taskId: e.taskId, execId: e.id }))}>
      {e.stepId ? (e.step ? stepName(e.step) : tr("担当", "Worker")) : tr("まとめ役", "Lead")} <Pill tone={st.tone}>{st.label}</Pill>
    </button>
  );
}

/** まとめ役の会話で、返事を待っているとき。ここの入力欄ではなく、決める画面で答える */
export function WorkAskBar({ runId }: { runId: string }) {
  const back = useContext(SheetBack);
  const q = useActiveWork();
  const w = q.data?.find((a) => a.waitingFor && a.waitingFor !== "worker" && a.waitingFor !== "lead" && a.parentRunId === runId);
  if (!w) return null;
  return (
    <div className="chat-approval" role="status">
      <span className="chat-approval-label">{tr("決めていただくこと", "Your decision")}</span>
      <span className="ellipsis grow" title={w.ask?.title}>
        {w.ask?.title}
      </span>
      <Button size="sm" variant="amber" onClick={() => (back ? back() : showSheet(runId, { taskId: w.taskId, execId: w.id }))}>
        {tr("見て決める", "Look and decide")}
      </Button>
    </div>
  );
}
