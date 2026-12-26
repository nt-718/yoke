// 人の判断を待っているもの（DEC-20261226-task-orchestration）：計画・質問・成果物・完了・担当の停滞。
// 承認は、画面で見た版と内容に結び付ける。会話中の「OK」や CLI の権限への回答は、ここの承認にならない。
import { useState } from "react";
import { call, newRequestId } from "../../shared/api/ipc";
import { toastError } from "../../shared/notify";
import { effectiveActivity } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Button, Pill } from "../../shared/ui";
import { ArtifactBody, type ArtifactRef } from "./ArtifactView";
import { gateDetail, gateKind, planChanges, request, waitingLabel } from "./model";

interface Props {
  e: any;
  onChanged: () => void;
  onArtifact: (a: ArtifactRef) => void;
  onOpen: (runId: string) => void;
}

export function Waiting({ e, onChanged, onArtifact, onOpen }: Props) {
  return (
    <>
      {(e.waiting ?? []).map((w: any) => (
        <div key={`${w.kind}.${w.stepId ?? ""}.${w.gateId ?? ""}.${w.digest ?? w.artifactVersion ?? w.planVersion ?? ""}`} className="exec-block exec-waiting">
          {w.kind === "questions" && (
            <>
              <div className="row">
                <Pill tone="amber">{waitingLabel("questions")}</Pill>
                <span className="dim small grow">{tr("親の会話で答えます", "Answer in the parent's conversation")}</span>
                {e.parentRunId && (
                  <Button size="sm" variant="primary" onClick={() => onOpen(e.parentRunId)}>
                    {tr("開いて答える", "Open and answer")}
                  </Button>
                )}
              </div>
              <ul className="exec-list">
                {(w.questions ?? []).map((x: string, i: number) => (
                  <li key={i}>{x}</li>
                ))}
              </ul>
            </>
          )}
          {w.kind === "worker" && (
            <div className="row">
              <Pill tone="amber">{w.stepId}</Pill>
              <span className="small grow">
                {w.activity === "response_finished" ? tr("担当が提出しないまま応答を終えました", "The worker finished responding without submitting") : effectiveActivity("running", w.activity).label}
              </span>
              <Button size="sm" variant="primary" onClick={() => onOpen(w.runId)}>
                {tr("担当を開く", "Open the worker")}
              </Button>
            </div>
          )}
          {w.kind === "plan" && (
            <Decide e={e} label={waitingLabel("plan")} extra={{ target: "plan", specVersion: w.specVersion, planVersion: w.planVersion }} onChanged={onChanged}>
              <Proposal p={e.proposal} />
            </Decide>
          )}
          {w.kind === "gate" && (
            <Decide
              e={e}
              label={`${w.stepId} ${waitingLabel("gate")}`}
              extra={{ target: "gate", stepId: w.stepId, gateId: w.gateId, planVersion: w.planVersion, artifactVersion: w.artifactVersion, artifactHash: w.artifactHash }}
              canApprove={w.readable}
              onChanged={onChanged}
            >
              {w.text && <div className="small">{tr(`見るところ：${w.text}`, `Look at: ${w.text}`)}</div>}
              <Conditions e={e} ids={w.criteria ?? []} />
              <ArtifactBody execId={e.id} a={{ artifactId: w.artifactId, version: w.artifactVersion }} />
            </Decide>
          )}
          {w.kind === "final" && (
            <Decide e={e} label={waitingLabel("final")} extra={{ target: "final", digest: w.digest }} onChanged={onChanged}>
              <div className="row row-wrap">
                {e.steps
                  .filter((s: any) => s.artifact?.current)
                  .map((s: any) => (
                    <Button key={s.id} size="sm" icon="file" onClick={() => onArtifact({ artifactId: s.artifact.artifactId, version: s.artifact.version })}>
                      {s.id} {s.title} v{s.artifact.version}
                    </Button>
                  ))}
              </div>
            </Decide>
          )}
        </div>
      ))}
    </>
  );
}

function Conditions({ e, ids }: { e: any; ids: string[] }) {
  const list = (e.criteria ?? []).filter((c: any) => ids.includes(c.id));
  if (list.length === 0) return null;
  return (
    <ul className="small exec-list">
      {list.map((c: any) => (
        <li key={c.id}>
          <span className="mono dim">{c.id}</span> {c.text}
        </li>
      ))}
    </ul>
  );
}

/** 承認か差し戻し。差し戻しは理由が要る（計画は会話で直すので任意ではなく、親が読む） */
function Decide({ e, label, extra, canApprove = true, onChanged, children }: { e: any; label: string; extra: Record<string, unknown>; canApprove?: boolean; onChanged: () => void; children: React.ReactNode }) {
  const [reason, setReason] = useState("");
  const [stepId, setStepId] = useState("");
  const final = extra.target === "final";
  const targets = final ? e.steps.filter((s: any) => s.state === "passed") : [];
  const canReject = !!reason.trim() && (!final || targets.some((s: any) => s.id === stepId));
  const decide = async (decision: "approve" | "reject") => {
    if (decision === "reject" && !canReject) return;
    const target = final && decision === "reject" ? { ...extra, stepId } : extra;
    try {
      await call("execution_decide", { request: request(e, newRequestId(), { ...target, decision, reason: reason.trim() }) });
      setReason("");
    } catch (err) {
      toastError(err);
    } finally {
      onChanged();
    }
  };
  return (
    <>
      <div className="row">
        <Pill tone="amber">{label}</Pill>
      </div>
      {children}
      {final && (
        <label className="row small">
          {tr("差し戻し先", "Return to")}
          <select className="grow" value={stepId} onChange={(ev) => setStepId(ev.target.value)}>
            <option value="">{tr("差し戻す場合は工程を選択", "Select a step to send back")}</option>
            {targets.map((s: any) => (
              <option key={s.id} value={s.id}>{s.id} {s.title}</option>
            ))}
          </select>
        </label>
      )}
      <div className="row">
        <input className="grow" value={reason} placeholder={tr("差し戻す理由", "Reason to send it back")} aria-label={tr("差し戻す理由", "Reason to send it back")} onChange={(ev) => setReason(ev.target.value)} />
        <Button size="sm" disabled={!canReject} onClick={() => decide("reject")}>
          {tr("差し戻す", "Send back")}
        </Button>
        <Button size="sm" variant="primary" disabled={!canApprove} title={canApprove ? undefined : tr("成果物が変わったか、読めません", "The result changed or can't be read")} onClick={() => decide("approve")}>
          {tr("承認", "Approve")}
        </Button>
      </div>
    </>
  );
}

function Lines({ label, items }: { label: string; items?: string[] }) {
  if (!items || items.length === 0) return null;
  return (
    <div className="small">
      <span className="dim">{label}</span> {items.join(tr("／", " / "))}
    </div>
  );
}

/** 確定を待つ仕様と計画。やり直しの計画は、前から変わった工程も出す */
function Proposal({ p }: { p: any }) {
  const changes = planChanges(p.previousPlan, p.plan);
  const word = { added: tr("追加", "Added"), changed: tr("変更", "Changed"), removed: tr("削除", "Removed") };
  return (
    <div className="col">
      <div className="exec-text">{p.spec.goal}</div>
      {p.reason && <div className="small">{tr(`理由：${p.reason}`, `Reason: ${p.reason}`)}</div>}
      {changes.length > 0 && <Lines label={tr("前の計画から", "Since the last plan")} items={changes.map((c) => `${word[c.change]} ${c.id} ${c.title}`)} />}
      <Lines label={tr("対象外", "Out of scope")} items={p.spec.outOfScope} />
      <Lines label={tr("制約", "Constraints")} items={p.spec.constraints} />
      <Lines label={tr("前提", "Assumptions")} items={p.spec.assumptions} />
      <ul className="small exec-list">
        {p.spec.criteria.map((c: any) => (
          <li key={c.id}>
            <span className="mono dim">{c.id}</span> {c.text}
          </li>
        ))}
      </ul>
      <ol className="small exec-list">
        {p.plan.steps.map((s: any) => (
          <li key={s.id}>
            <span className="mono dim">{s.id}</span> {s.title}
            {(s.gates ?? []).map((g: any) => (
              <div key={g.id} className="dim">
                {gateKind(g.kind)} {gateDetail(g)} {(g.criteria ?? []).join(" ")}
              </div>
            ))}
          </li>
        ))}
      </ol>
    </div>
  );
}
