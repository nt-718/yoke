// 決めてもらう画面（DEC-20261226-hand-off）：問い・おすすめ・理由・引き換えを先に、見るものをその横に、選ぶだけで答えられる質問を並べる。
// 返事は、画面で見た版と内容に結び付ける。会話中の「OK」や CLI の権限への回答は、ここの返事にならない。
import type { ReactNode } from "react";
import { call, newRequestId } from "../../shared/api/ipc";
import { notifyOnFail, toastError } from "../../shared/notify";
import { useViewState } from "../../shared/drafts";
import { effectiveActivity } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Button, KV } from "../../shared/ui";
import { afterText, agentName, initialPicks, replyLines, stepName, unanswered, type Ask } from "./active";
import { ArtifactBody, type ArtifactRef } from "./ArtifactView";
import { OpenItems } from "./OpenItems";
import { answersText, planChanges, request, stopped } from "./model";

interface Props {
  e: any;
  onChanged: () => void;
  onArtifact: (a: ArtifactRef) => void;
  onOpen: (runId: string) => void;
  onResume: () => Promise<void>;
}

/** 返事を待っているものがなければ、何も出さない */
export function AskPanel(p: Props) {
  const { e } = p;
  const items: any[] = e.waiting ?? [];
  return (
    <>
      {stopped(e) && (
        <Frame title={tr("止まっています。続けてよいですか", "It has stopped. Shall we continue?")}>
          <div className="exec-text">{e.stopReason?.text ?? e.stopReason?.code}</div>
          <div className="row row-wrap">
            <Button variant="primary" onClick={p.onResume}>
              {tr("続ける", "Continue")}
            </Button>
            <Consult {...p} />
          </div>
        </Frame>
      )}
      {items.map((w) => {
        const key = [e.id, w.kind, w.stepId, w.gateId, w.digest ?? w.artifactVersion ?? w.planVersion ?? e.proposal?.specVersion].filter((x) => x != null).join(".");
        switch (w.kind) {
          case "questions":
            return <Questions key={key} id={key} w={w} {...p} />;
          case "worker":
            return <StuckWorker key={key} w={w} {...p} />;
          case "lead":
            return <StuckLead key={key} w={w} {...p} />;
          case "plan":
            return <PlanAsk key={key} id={key} w={w} {...p} />;
          case "gate":
            return <GateAsk key={key} id={key} w={w} {...p} />;
          case "final":
            return <FinalAsk key={key} id={key} w={w} {...p} />;
          default:
            return null;
        }
      })}
    </>
  );
}

function Frame({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="ask" aria-label={tr("決めていただくこと", "Your decision")}>
      <h2 className="ask-title">{title}</h2>
      {children}
    </section>
  );
}

function Consult({ e, onOpen }: Props) {
  if (!e.parentRunId) return null;
  return (
    <Button variant="ghost" title={tr("まとめ役の会話を開きます。返事は、この画面で決めるまで伝わりません", "Opens the lead's conversation. Nothing is decided until you answer here")} onClick={() => onOpen(e.parentRunId)}>
      {tr("先に相談する", "Talk it over first")}
    </Button>
  );
}

/** 書きかけの言葉は、会話やファイルを見に行って戻っても残す */
function useNote(id: string): [string, (v: string) => void] {
  return useViewState(`ask.${id}.note`, "");
}

/** 返事を送る。見ていた版と違えば断られるので、読み直す */
function useDecide(p: Props, id: string, extra: Record<string, unknown>) {
  const [note, setNote] = useNote(id);
  const decide = async (decision: "approve" | "reject", more: Record<string, unknown> = {}) => {
    try {
      await call("execution_decide", { request: request(p.e, newRequestId(), { ...extra, ...more, decision, reason: note.trim() }) });
      setNote("");
    } catch (err) {
      toastError(err);
    } finally {
      p.onChanged();
    }
  };
  return { note, setNote, decide };
}

function Note({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <label className="ask-note">
      <span>{tr("伝えること", "Anything to add")}</span>
      <textarea rows={2} value={value} placeholder={tr("普段の言葉でどうぞ。例：全体にもう少し余白がほしい", "In your own words, e.g. a bit more spacing overall")} onChange={(ev) => onChange(ev.target.value)} />
    </label>
  );
}

/** 担当が出した結果の判断 */
function GateAsk({ id, w, ...p }: Props & { id: string; w: any }) {
  const { e } = p;
  const ask: Ask = w.ask ?? { title: "" };
  const [picks, setPicks] = useViewState<(number | null)[]>(`ask.${id}.picks`, initialPicks(ask));
  const { note, setNote, decide } = useDecide(p, id, { target: "gate", stepId: w.stepId, gateId: w.gateId, planVersion: w.planVersion, artifactVersion: w.artifactVersion, artifactHash: w.artifactHash });
  const left = unanswered(ask, picks);
  const lines = replyLines(ask, picks, note);
  const criteria = (e.criteria ?? []).filter((c: any) => (w.criteria ?? []).includes(c.id));
  const facts: [ReactNode, ReactNode][] = [
    [tr("おすすめ", "Recommended"), ask.recommend],
    [tr("理由", "Why"), ask.why],
    [tr("引き換え", "Trade-off"), ask.tradeoff],
    [tr("まだ確かめていないこと", "Not checked yet"), (ask.unverified ?? []).join("\n")],
  ].filter((x): x is [string, string] => !!x[1]);
  const looks = (ask.open ?? []).length > 0;
  return (
    <Frame title={ask.title}>
      <div className="ask-cols">
        <div className="col">
          {facts.length > 0 && <KV items={facts} />}
          {(ask.questions ?? []).map((q, i) => (
            <fieldset key={i} className="ask-q">
              <legend>{q.text}</legend>
              {q.note && <div className="dim small">{q.note}</div>}
              <div className="ask-options">
                {q.options.map((o, n) => (
                  <label key={n} className={`ask-option ${picks[i] === n ? "on" : ""}`}>
                    <input type="radio" name={`${id}.${i}`} checked={picks[i] === n} onChange={() => setPicks((ask.questions ?? []).map((_, j) => (j === i ? n : (picks[j] ?? null))))} />
                    <span>{o}</span>
                    {o === q.recommended && <span className="dim small">{tr("おすすめ", "recommended")}</span>}
                  </label>
                ))}
              </div>
            </fieldset>
          ))}
          <Note value={note} onChange={setNote} />
          {lines.length > 0 && (
            <div className="ask-echo">
              <div className="dim small">{tr("このまま伝えます", "This is what gets passed on")}</div>
              {lines.map((l, i) => (
                <div key={i} className="exec-text">{l}</div>
              ))}
            </div>
          )}
          <div className="row row-wrap">
            <Button variant="primary" disabled={!w.readable || !!left} onClick={() => decide("approve", { answers: picks })}>
              {tr("これで進めて", "Go ahead")}
            </Button>
            <Button disabled={!note.trim()} title={note.trim() ? undefined : tr("直す所を「伝えること」に書いてください", "Write what to change in “Anything to add”")} onClick={() => decide("reject", { answers: picks })}>
              {tr("直してもらう", "Ask for changes")}
            </Button>
            <Consult {...p} />
          </div>
          <div className="dim small">
            {!w.readable ? tr("結果が変わったか、読めません。担当に出し直してもらってください", "The result changed or can't be read. Ask for it to be submitted again") : left ? tr(`「${left}」の答えを選んでください`, `Choose an answer for “${left}”`) : afterText(e.steps, w.stepId)}
          </div>
        </div>
        <div className="col">
          <OpenItems ask={ask} />
          <details className="advanced" open={!looks}>
            <summary>{tr("結果の全文", "Full result")}</summary>
            {w.text && w.text !== ask.title && <div className="small">{tr(`見るところ：${w.text}`, `Look at: ${w.text}`)}</div>}
            {criteria.length > 0 && <Lines items={criteria.map((c: any) => c.text)} />}
            <ArtifactBody execId={e.id} a={{ artifactId: w.artifactId, version: w.artifactVersion }} />
          </details>
        </div>
      </div>
    </Frame>
  );
}

/** 始める前の進め方の確認 */
function PlanAsk({ id, w, ...p }: Props & { id: string; w: any }) {
  const v = p.e.proposal;
  const { note, setNote, decide } = useDecide(p, id, { target: "plan", specVersion: w.specVersion, planVersion: w.planVersion });
  const changes = planChanges(v.previousPlan, v.plan);
  const omitted = (p.e.base?.steps ?? []).filter((s: any) => Object.hasOwn(v.plan.omitted ?? {}, s.id));
  const word = { added: tr("足した", "Added"), changed: tr("変えた", "Changed"), removed: tr("外した", "Removed") };
  const say = (l?: string[]) => (l ?? []).join("\n");
  const facts = (
    [
      [tr("目的", "Goal"), v.spec.goal],
      [tr("今回外す工程と理由", "Steps left out and why"), omitted.map((s: any) => {
        const criterion = p.e.base.criteria.find((c: any) => c.id === `PB-${s.id}` && c.id !== "PB-done");
        return [s.title, v.plan.omitted[s.id], criterion && !v.spec.criteria.some((c: any) => c.id === criterion.id) && tr(`外す条件：${criterion.text}`, `Excluded criterion: ${criterion.text}`)].filter(Boolean).join("\n");
      }).join("\n\n")],
      [tr("変えた理由", "Why it changed"), v.reason],
      [tr("前からの違い", "Differences"), changes.map((c) => tr(`${word[c.change]}：${c.title}`, `${word[c.change]}: ${c.title}`)).join("\n")],
      [tr("やらないこと", "Not included"), say(v.spec.outOfScope)],
      [tr("守ること", "Limits"), say(v.spec.constraints)],
      [tr("前提にしたこと", "Assumptions"), say(v.spec.assumptions)],
    ] as [string, string][]
  ).filter((x) => !!x[1]);
  return (
    <Frame title={tr("この進め方で始めてよいですか", "Can we start this way?")}>
      <div className="ask-cols">
        <div className="col">
          <KV items={facts} />
          <Note value={note} onChange={setNote} />
          <div className="row row-wrap">
            <Button variant="primary" onClick={() => decide("approve")}>
              {omitted.length ? tr("この範囲で始めて", "Start with this scope") : tr("この進め方で始めて", "Start this way")}
            </Button>
            <Button disabled={!note.trim()} title={note.trim() ? undefined : tr("直す所を「伝えること」に書いてください", "Write what to change in “Anything to add”")} onClick={() => decide("reject")}>
              {tr("直してもらう", "Ask for changes")}
            </Button>
            <Consult {...p} />
          </div>
        </div>
        <div className="col">
          <ol className="exec-list">
            {v.plan.steps.map((s: any) => (
              <li key={s.id}>
                {s.title} <span className="dim small">{agentName({ agent: v.agents?.[s.id] })}</span>{" "}
                {(s.gates ?? []).some((g: any) => g.kind === "approval") && <span className="ask-you small">{tr("あなたが決めます", "You decide")}</span>}
              </li>
            ))}
          </ol>
          <details className="advanced">
            <summary>{tr("できあがりの条件", "What counts as done")}</summary>
            <Lines items={v.spec.criteria.map((c: any) => c.text)} />
          </details>
        </div>
      </div>
    </Frame>
  );
}

/** できあがりの確認 */
function FinalAsk({ id, w, ...p }: Props & { id: string; w: any }) {
  const { e, onArtifact } = p;
  const { note, setNote, decide } = useDecide(p, id, { target: "final", digest: w.digest });
  const [stepId, setStepId] = useViewState(`ask.${id}.step`, "");
  const targets = e.steps.filter((s: any) => s.state === "passed");
  const claim = e.report?.claim ?? {};
  const facts = (
    [
      [tr("できたこと", "What was done"), claim.summary],
      [tr("まだのこと", "Not done"), (claim.limitations ?? []).join("\n")],
    ] as [string, string][]
  ).filter((x) => !!x[1]);
  const canReject = !!note.trim() && targets.some((s: any) => s.id === stepId);
  return (
    <Frame title={tr("できあがりました。完了にしてよいですか", "It's ready. Can we call it done?")}>
      <KV items={facts} />
      <div className="row row-wrap">
        {e.steps
          // 確かめただけの工程は、下の「進み具合」から開ける
          .filter((s: any) => s.artifact?.current && !(s.gates ?? []).some((g: any) => g.kind === "review"))
          .map((s: any) => (
            <Button key={s.id} size="sm" onClick={() => onArtifact({ artifactId: s.artifact.artifactId, version: s.artifact.version })}>
              {tr(`「${s.title}」の結果`, `Result of “${s.title}”`)}
            </Button>
          ))}
      </div>
      <Note value={note} onChange={setNote} />
      <div className="row row-wrap">
        <Button
          variant="primary"
          disabled={!!note.trim()}
          title={note.trim() ? tr("書いたことは「直してもらう」で伝わります。このまま完了にするなら、消してください", "What you wrote is sent with “Ask for changes”. Clear it to call this done") : undefined}
          onClick={() => decide("approve")}
        >
          {tr("完了にする", "Call it done")}
        </Button>
        <Button disabled={!canReject} title={canReject ? undefined : tr("直す所を書き、どこからやり直すかを選んでください", "Write what to change and choose where to redo from")} onClick={() => decide("reject", { stepId })}>
          {tr("直してもらう", "Ask for changes")}
        </Button>
        <select value={stepId} aria-label={tr("どこからやり直すか", "Redo from")} onChange={(ev) => setStepId(ev.target.value)}>
          <option value="">{tr("どこからやり直すか", "Redo from")}</option>
          {targets.map((s: any) => (
            <option key={s.id} value={s.id}>
              {s.title}
            </option>
          ))}
        </select>
        <Consult {...p} />
      </div>
    </Frame>
  );
}

/** 始める前の質問。まとめ役の会話へ、質問と答えを並べて送る */
function Questions({ id, w, e, onOpen }: Props & { id: string; w: any }) {
  const list: string[] = w.questions ?? [];
  const [answers, setAnswers] = useViewState<string[]>(`ask.${id}.answers`, list.map(() => ""));
  const [sent, setSent] = useViewState(`ask.${id}.sent`, false);
  const ready = answers.some((a) => a.trim());
  const send = async () => {
    const r = await notifyOnFail(call("session_send_prompt", { runId: e.parentRunId, text: answersText(list, answers), attachments: [] }).then(() => true));
    if (r) setSent(true);
  };
  return (
    <Frame title={tr("始める前に、教えてください", "A few questions before we start")}>
      {sent ? (
        <div>{tr("お返事を送りました。まとめ役が読んで、進め方を直します。進まないときは、会話を見てください", "Your answers were sent. The lead will read them and update the plan. If nothing happens, check the conversation")}</div>
      ) : (
        list.map((q, i) => (
          <label key={i} className="ask-note">
            <span>{q}</span>
            <textarea rows={2} value={answers[i] ?? ""} onChange={(ev) => setAnswers(list.map((_, j) => (j === i ? ev.target.value : (answers[j] ?? ""))))} />
          </label>
        ))
      )}
      <div className="row row-wrap">
        {!sent && (
          <Button variant="primary" disabled={!ready || !e.parentRunId} onClick={send}>
            {tr("この答えを送る", "Send these answers")}
          </Button>
        )}
        {e.parentRunId && (
          <Button variant="ghost" onClick={() => onOpen(e.parentRunId)}>
            {tr("会話を開く", "Open the conversation")}
          </Button>
        )}
      </div>
    </Frame>
  );
}

/** 担当の会話が、人を待って止まっている */
function StuckWorker({ w, e, onOpen }: Props & { w: any }) {
  const i = e.steps.findIndex((s: any) => s.id === w.stepId);
  const s = e.steps[i];
  const who = s ? `${stepName({ index: i + 1, agent: s.agent })}` : tr("担当", "The worker");
  return (
    <Frame title={tr(`${who}の会話を見てください`, `Check ${who}'s conversation`)}>
      <div>{w.activity === "response_finished" ? tr("結果を出さないまま、応答を終えています。続きを頼むか、止まった理由を確かめてください", "It finished responding without giving a result. Ask it to continue, or find out why it stopped") : effectiveActivity("running", w.activity).label}</div>
      <div className="row row-wrap">
        <Button variant="primary" onClick={() => onOpen(w.runId)}>
          {tr("会話を開く", "Open the conversation")}
        </Button>
      </div>
    </Frame>
  );
}

/** 次へ進む番のまとめ役が、応答を終えたまま動いていない */
function StuckLead({ w, onOpen, onResume }: Props & { w: any }) {
  return (
    <Frame title={w.limit ? tr("次の担当に頼めません", "The next worker can't start") : tr("まとめ役が、次に進まないまま止まっています", "The lead stopped without moving on")}>
      <div>
        {w.limit
          ? tr(`同時に動かせるセッションの上限（${w.limit}）に達しています。使っていないセッションを終了してから、続けてもらってください`, `The limit of ${w.limit} running sessions is reached. End a session you're not using, then ask it to continue`)
          : tr("続けてもらうか、会話で理由を確かめてください", "Ask it to continue, or check the conversation for the reason")}
      </div>
      <div className="row row-wrap">
        <Button variant="primary" onClick={onResume}>
          {tr("続けてもらう", "Ask it to continue")}
        </Button>
        <Button variant="ghost" onClick={() => onOpen(w.runId)}>
          {tr("会話を開く", "Open the conversation")}
        </Button>
      </div>
    </Frame>
  );
}

export function Lines({ items }: { items: string[] }) {
  return (
    <ul className="small exec-list">
      {items.map((x, i) => (
        <li key={i}>{x}</li>
      ))}
    </ul>
  );
}
