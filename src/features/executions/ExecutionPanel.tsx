// タスクの管理実行（DEC-20261226-task-orchestration）：今の状態・人の判断待ち・工程・受け入れ条件・報告・履歴。
// 合格と完了は yoke が決める。ここで人が行うのは、計画・成果物・完了の承認と、停止・再開・取り消しだけ。
import { useState } from "react";
import { call, IpcError, newRequestId } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { askConfirm } from "../../shared/confirm";
import { notifyOnFail, toastError } from "../../shared/notify";
import { fmtTime } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Button, Card, ErrorBox, Hint, Pill } from "../../shared/ui";
import { useUi } from "../../app/navigation/store";
import { ArtifactView, type ArtifactRef } from "./ArtifactView";
import { Waiting } from "./Waiting";
import { actorLabel, eventLabel, unmetText, execState, FINISHED, gateDetail, gateKind, gateOutcome, request, stepState } from "./model";
import "./executions.css";

export function ExecutionPanel({ taskId }: { taskId: string }) {
  const list = useQuery(["executions"], () => call<any[]>("execution_list", { taskId }), [taskId]);
  const [picked, setPicked] = useState<string | null>(null);
  const rows = list.data ?? [];
  if (list.error) return <ErrorBox error={list.error} onRetry={list.reload} />;
  if (rows.length === 0) return null;
  const id = rows.some((r) => r.id === picked) ? picked! : rows[0].id;
  return (
    <Execution
      key={id}
      id={id}
      picker={
        rows.length > 1 && (
          <select className="select-quiet" value={id} onChange={(e) => setPicked(e.target.value)} aria-label={tr("管理実行の回", "Managed task run")}>
            {rows.map((r) => (
              <option key={r.id} value={r.id}>
                {fmtTime(r.createdAt)} {execState(r.state).label}
              </option>
            ))}
          </select>
        )
      }
    />
  );
}

function Execution({ id, picker }: { id: string; picker: React.ReactNode }) {
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["executions", "runs"], () => call<any>("execution_get", { id }), [id]);
  const [artifact, setArtifact] = useState<ArtifactRef | null>(null);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  const e = q.data;
  if (!e) return null;
  const st = execState(e.state);
  const open = (runId: string) => navigate({ screen: "session", id: runId });
  const act = (cmd: "execution_pause" | "execution_cancel") => notifyOnFail(call(cmd, { request: request(e, newRequestId()) })).then(q.reload);
  const resume = async () => {
    try {
      let r: any;
      try {
        r = await call<any>("execution_resume", { request: request(e, newRequestId()) });
      } catch (err) {
        // 止まる前の操作に確かめる点があるときは、読んでから再開する
        if (!(err instanceof IpcError) || err.code !== "CONFLICT") throw err;
        if (!(await askConfirm({ title: tr("再開の確認", "Confirm resume"), message: err.message, label: tr("再開", "Resume") }))) return;
        const now = await call<any>("execution_get", { id });
        r = await call<any>("execution_resume", { request: request(now, newRequestId(), { confirmed: true }) });
      }
      if (r.launched) open(r.runId);
    } catch (err) {
      toastError(err);
    } finally {
      q.reload();
    }
  };
  const cancel = async () => {
    const ok = await askConfirm({ title: tr("管理実行の取り消し", "Cancel managed task"), message: tr("動いている担当を止めます。成果物と履歴は残り、この回は再開できません", "Stops running workers. Results and history are kept, but this run can't be resumed"), label: tr("取り消す", "Cancel the task") });
    if (ok) await act("execution_cancel");
  };
  const done = FINISHED.includes(e.state);
  return (
    <Card
      title={<Hint text={tr("合格と完了は yoke が判定します。AI の申告や終了だけでは完了になりません", "yoke judges what passes and when it's complete. An AI's claim or exit alone never completes it")}>{tr("管理実行", "Managed task")}</Hint>}
      actions={
        <span className="row">
          {picker}
          <Pill tone={st.tone}>{st.label}</Pill>
          {e.parentRunId && (
            <Button size="sm" onClick={() => open(e.parentRunId)}>
              {tr("親の会話", "Parent")}
            </Button>
          )}
          {!done && e.state !== "paused" && (
            <Button size="sm" onClick={() => act("execution_pause")} title={tr("新しい工程を始めません。動いている担当は止めません", "Starts no new steps. Running workers aren't stopped")}>
              {tr("一時停止", "Pause")}
            </Button>
          )}
          {e.state === "paused" && (
            <Button size="sm" variant="primary" onClick={resume}>
              {tr("再開", "Resume")}
            </Button>
          )}
          {!done && (
            <Button size="sm" variant="ghost" onClick={cancel}>
              {tr("取り消す", "Cancel")}
            </Button>
          )}
        </span>
      }
    >
      {e.stopReason && <div className="notice notice-amber small">{e.stopReason.text ?? e.stopReason.code}</div>}
      <Waiting e={e} onChanged={q.reload} onArtifact={setArtifact} onOpen={open} />
      {e.report && <Report e={e} onArtifact={setArtifact} onAgain={resume} />}
      {e.steps.length > 0 && <Steps e={e} onArtifact={setArtifact} onOpen={open} />}
      {e.spec && <Criteria e={e} />}
      <History id={id} />
      {artifact && <ArtifactView execId={id} a={artifact} onClose={() => setArtifact(null)} />}
    </Card>
  );
}

function Report({ e, onArtifact, onAgain }: { e: any; onArtifact: (a: ArtifactRef) => void; onAgain: () => void }) {
  const claim = e.report.claim ?? {};
  // 完了の前は、親の申告だけがある
  const verified = e.state === "completed";
  return (
    <div className="exec-block">
      <div className="row">
        <b>{verified ? tr("報告", "Report") : tr("親の申告（判定前）", "Parent's claim (not judged)")}</b>
        <div className="spacer" />
        {verified && (
          <Button size="sm" variant="ghost" onClick={onAgain} title={tr("親の会話に、もう一度報告を頼みます", "Asks the parent to report again")}>
            {tr("もう一度報告", "Report again")}
          </Button>
        )}
      </div>
      <div className="exec-text">{claim.summary}</div>
      {(claim.limitations ?? []).length > 0 && (
        <ul className="small exec-list">
          {claim.limitations.map((l: string, i: number) => (
            <li key={i}>{tr(`制約：${l}`, `Limitation: ${l}`)}</li>
          ))}
        </ul>
      )}
      {(e.report.artifacts ?? []).length > 0 && (
        <div className="row row-wrap">
          {e.report.artifacts.map((a: any) => (
            <Button key={a.artifactId} size="sm" icon="file" onClick={() => onArtifact({ artifactId: a.artifactId, version: a.version })}>
              {a.artifactId} v{a.version}
            </Button>
          ))}
        </div>
      )}
    </div>
  );
}

function Steps({ e, onArtifact, onOpen }: { e: any; onArtifact: (a: ArtifactRef) => void; onOpen: (runId: string) => void }) {
  return (
    <table className="tbl exec-steps">
      <tbody>
        {e.steps.map((s: any) => {
          const st = stepState(s.state);
          const last = s.attempts[s.attempts.length - 1];
          return (
            <tr key={s.id}>
              <td className="dim mono nowrap">{s.id}</td>
              <td className="fill">
                <div>
                  {s.title} {!s.required && <span className="dim small">{tr("省略可", "Optional")}</span>}
                </div>
                {s.reason?.unmet?.length > 0 && s.state !== "passed" && (
                  <div className="small amber">{unmetText(s)}</div>
                )}
                {s.gates.map((g: any) => {
                  const o = gateOutcome(g.outcome);
                  return (
                    <div key={g.id} className="row small exec-gate" title={(g.detail ?? []).join("\n")}>
                      <Pill tone={o.tone}>{o.label}</Pill>
                      <span className="nowrap">{gateKind(g.kind)}</span>
                      <span className="dim ellipsis">
                        {g.target !== s.id && `${g.target} `}
                        {gateDetail(g)}
                        {g.outcome !== "passed" && g.outcome !== "missing" && g.reason?.text ? ` — ${g.reason.text}` : ""}
                      </span>
                    </div>
                  );
                })}
              </td>
              <td className="nowrap">
                <Pill tone={st.tone}>{st.label}</Pill>
                {s.attemptsUsed > 0 && <div className="dim small">{tr(`${s.attemptsUsed}/${s.attemptsMax} 回`, `Attempt ${s.attemptsUsed}/${s.attemptsMax}`)}</div>}
              </td>
              <td className="nowrap">
                {s.artifact && (
                  <Button size="sm" icon="file" title={s.artifact.current ? s.artifact.summary : tr("前の試行の成果物です", "From an earlier attempt")} onClick={() => onArtifact({ artifactId: s.artifact.artifactId, version: s.artifact.version })}>
                    v{s.artifact.version}
                  </Button>
                )}
                {last?.runId && (
                  <Button size="sm" variant="ghost" onClick={() => onOpen(last.runId)}>
                    {tr("担当", "Worker")}
                  </Button>
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function Criteria({ e }: { e: any }) {
  return (
    <details className="advanced" open={e.state === "final_review"}>
      <summary>
        {tr("受け入れ条件", "Acceptance criteria")} <span className="dim small">{e.criteria.filter((c: any) => c.gates.length > 0 && c.gates.every((g: any) => g.passed)).length}/{e.criteria.length}</span>
      </summary>
      <div className="small exec-text">{e.spec.goal}</div>
      <ul className="small exec-list">
        {e.criteria.map((c: any) => (
          <li key={c.id}>
            <span className="mono dim">{c.id}</span> {c.text}{" "}
            {c.gates.map((g: any) => (
              <Pill key={`${g.stepId}.${g.gateId}`} tone={g.passed ? "done" : "muted"}>
                {g.stepId} {gateKind(g.kind)}
              </Pill>
            ))}
          </li>
        ))}
      </ul>
    </details>
  );
}

function History({ id }: { id: string }) {
  const [open, setOpen] = useState(false);
  return (
    <details className="advanced" onToggle={(ev) => setOpen(ev.currentTarget.open)}>
      <summary>{tr("履歴", "History")}</summary>
      {open && <Events id={id} />}
    </details>
  );
}

function Events({ id }: { id: string }) {
  const q = useQuery(["executions"], () => call<any[]>("execution_events", { id, after: 0 }), [id]);
  return (
    <>
      <ErrorBox error={q.error} onRetry={q.reload} />
      <table className="tbl exec-events">
        <tbody>
          {(q.data ?? []).map((x) => (
            <tr key={x.seq}>
              <td className="dim small nowrap">{fmtTime(x.at)}</td>
              <td className="small nowrap">{actorLabel(x.actor)}</td>
              <td className="small nowrap mono">{x.stepId ?? ""}</td>
              <td className="small fill">
                {eventLabel(x.kind)}
                {x.toState && x.kind !== "parent_replaced" && <span className="dim"> → {x.kind === "step" ? stepState(x.toState).label : execState(x.toState).label}</span>}
                {x.reason && <span className="dim mono"> {x.reason}</span>}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** 会話の見出しから、入っている管理実行のタスクへ移る。管理実行の会話でなければ出さない */
export function ExecutionLink({ runId }: { runId: string }) {
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["executions"], () => call<any>("execution_for_run", { runId }), [runId]);
  const e = q.data;
  if (!e) return null;
  const st = e.stepId ? stepState(e.attemptState === "returned" ? "rework" : e.attemptState) : execState(e.state);
  return (
    <button className="pane-guide-plan ellipsis" title={tr("タスクの管理実行を開く", "Open the managed task")} onClick={() => navigate({ screen: "task", id: e.taskId })}>
      {e.stepId ? tr(`担当 ${e.stepId}`, `Worker ${e.stepId}`) : tr("管理実行の親", "Managed parent")} <Pill tone={st.tone}>{st.label}</Pill>
    </button>
  );
}
