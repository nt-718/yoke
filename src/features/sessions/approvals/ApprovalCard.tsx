// 承認・質問への回答（DEC-20261130-chat-approvals-questions）・計画の承認（DEC-20261202-plan-approval-in-chat）：入力欄の上に出し、端末に切り替えずに答える。
// 中身はCLI・モデル由来の信頼しない文字列なので、文字としてだけ表示し、省略しない（長いものはカードの中でスクロール）。
// 端末の承認画面も同時に出ていて、先に答えた方が使われる。
import { useEffect, useRef, useState } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useNotifications } from "../../../shared/notifications/store";
import { Button, Markdown, Spinner } from "../../../shared/ui";
import { tr } from "../../../shared/i18n";
import { buildAnswers, emptyChoice, planHidesText, setOther, toggleOption, type Choice, type PendingApproval, type PlanMode } from "./approval";
import { cmtAttrs } from "../../comments/dom";
import { CommentChips, useCommentable, useCommentPaint } from "../../comments/Comments";
import { planBox, useBoxComments, useComments } from "../../comments/store";
import { buildCommentMessage } from "../../comments/model";

/** 出た直後の押し間違いを防ぐ（前の確認を押した続きのクリックが、次の確認に当たらないように） */
const GUARD_MS = 600;

export function ApprovalCard({ runId, p, more, onTerminal }: { runId: string; p: PendingApproval; more: number; /** 端末表示へ切り替える。スマホの画面には端末がないので渡さない（DEC-20261224-phone-remote） */ onTerminal?: () => void }) {
  const toast = useNotifications((s) => s.toast);
  const v = p.preview;
  const [ready, setReady] = useState(false);
  const [sent, setSent] = useState(p.answered);
  const [denying, setDenying] = useState(false);
  const [reason, setReason] = useState("");
  const [choices, setChoices] = useState<Choice[]>(() => v.questions.map(emptyChoice));
  // 計画：整えた表示で見えなくなる部分があれば、最初から原文
  const hides = v.plan !== null && planHidesText(v.plan);
  const [raw, setRaw] = useState(hides);
  useEffect(() => {
    const t = setTimeout(() => setReady(true), GUARD_MS);
    return () => clearTimeout(t);
  }, []);
  // 計画へのコメント（DEC-20261204-markdown-comments）：「直してもらう」で、伝える文の前にまとめる
  const box = planBox(runId, p.id);
  const answer = async (a: Record<string, unknown>) => {
    if (sent) return;
    setSent(true);
    try {
      await call("approval_answer", { runId, id: p.id, answer: a });
      // 答えたら計画へのコメントは使い終わり（承認したときも）
      const ids = (useComments.getState().boxes[box] ?? []).map((c) => c.id);
      if (ids.length) useComments.getState().remove(box, ids);
    } catch (e) {
      setSent(false);
      toast("error", errorMessage(e));
    }
  };
  const busy = sent || p.answered;
  const off = busy || !ready;
  const answers = buildAnswers(v.questions, choices);
  const update = (i: number, f: (c: Choice) => Choice) => setChoices((cs) => cs.map((c, j) => (j === i ? f(c) : c)));
  const isQuestion = v.answerable === "question";
  const isPlan = v.answerable === "plan";
  const label = isQuestion ? tr("質問", "Question") : isPlan ? tr("計画の確認", "Plan review") : tr("承認待ち", "Needs approval");
  const approvePlan = (mode: PlanMode) => answer({ decision: "plan", mode });
  const planRef = useRef<HTMLDivElement>(null);
  const comments = useBoxComments(isPlan ? box : null);
  useCommentable(planRef, isPlan && !busy ? box : null);
  useCommentPaint(planRef, isPlan ? box : null, raw);
  // コメントを付けたら、伝える欄を開く
  const count = comments.length;
  const prevCount = useRef(count);
  useEffect(() => {
    if (count > prevCount.current) setDenying(true);
    prevCount.current = count;
  }, [count]);
  const planReason = buildCommentMessage(comments, reason.trim()).trim();
  return (
    <section className="approval-card" role="alert" aria-label={label}>
      <div className="approval-card-head">
        <span className="chat-approval-label">{label}</span>
        {!isQuestion && !isPlan && <b className="mono">{v.tool}</b>}
        {v.path && (
          <span className="mono approval-path" title={v.path}>
            {isPlan ? v.path.split("/").pop() : v.path}
          </span>
        )}
        {isPlan && (
          <Button size="sm" variant="ghost" onClick={() => setRaw(!raw)} title={tr("整えた表示と原文を切り替えます", "Switch between the formatted view and the source text")}>
            {raw ? tr("整えて表示", "Formatted") : tr("原文", "Source")}
          </Button>
        )}
        <span className="spacer" />
        {more > 0 && <span className="dim small">{tr(`ほか${more}件`, `${more} more`)}</span>}
      </div>
      <div className="approval-card-body">
        {v.plan !== null &&
          (raw ? (
            <pre className="tool-io">{v.plan}</pre>
          ) : (
            <div className="approval-plan" ref={planRef} {...cmtAttrs({ kind: "plan", key: p.id, label: v.path ? (v.path.split("/").pop() ?? "") : "" })}>
              {hides && <div className="small amber">{tr("整えた表示では見えない部分（HTMLなど）があります。原文で確かめてください", "Some parts (such as HTML) are hidden in the formatted view. Check the source text")}</div>}
              <Markdown text={v.plan} sourceLines={0} />
            </div>
          ))}
        {v.command !== null && <pre className="tool-io">{`$ ${v.command}`}</pre>}
        {v.diff.length > 0 && (
          <div className="diff tool-diff">
            {v.diff.map((l, i) => (
              <div key={i} className={`dl dl-${l.tag === "+" ? "add" : "del"}`}>
                <span className="dt">{`${l.tag}${l.text || " "}`}</span>
              </div>
            ))}
          </div>
        )}
        {v.fields.length > 0 && (
          <dl className="approval-fields">
            {v.fields.map((f) => (
              <div key={f.key}>
                <dt>{f.key}</dt>
                <dd>{f.value}</dd>
              </div>
            ))}
          </dl>
        )}
        {v.questions.map((q, i) => (
          <fieldset key={i} className="approval-q" disabled={busy}>
            <legend>
              {q.header && <span className="dim small">{q.header} </span>}
              {q.question}
              {q.multiSelect && <span className="dim small"> {tr("複数選択可", "Choose any")}</span>}
            </legend>
            {q.options.map((o, j) => (
              <label key={j} className={`approval-opt${choices[i].selected.includes(j) ? " on" : ""}`}>
                <input type={q.multiSelect ? "checkbox" : "radio"} name={`${p.id}-${i}`} checked={choices[i].selected.includes(j)} onChange={() => update(i, (c) => toggleOption(q, c, j))} />
                <span className="approval-opt-text">
                  <b>{o.label}</b>
                  {o.description && <span className="muted"> {o.description}</span>}
                  {o.preview && <pre className="tool-io">{o.preview}</pre>}
                </span>
              </label>
            ))}
            <input
              type="text"
              className="approval-other"
              value={choices[i].other}
              placeholder={tr("その他（自由入力）", "Other (type your own)")}
              aria-label={tr(`${q.question}：その他`, `${q.question}: other`)}
              onChange={(e) => {
                const text = e.target.value;
                update(i, (c) => setOther(q, c, text));
              }}
            />
          </fieldset>
        ))}
        {v.answerable === "terminal" && <div className="small">{v.reason}</div>}
        {v.answerable === "terminal" && !onTerminal && <div className="small">{tr("Mac の端末で答えてください", "Answer in the terminal on your Mac")}</div>}
      </div>
      {denying && isPlan && comments.length > 0 && (
        <div className="composer-atts" aria-label={tr("伝えるコメント", "Comments to send")}>
          <CommentChips box={box} comments={comments} />
        </div>
      )}
      {denying && (
        <textarea
          className="approval-reason"
          rows={2}
          autoFocus
          value={reason}
          disabled={busy}
          placeholder={isPlan ? (comments.length > 0 ? tr("ほかに伝えること", "Anything else to say") : tr("直してほしいこと（空なら止めて待ちます）", "What should change (leave empty to stop and wait)")) : tr("伝えること（空なら止めて待ちます）", "Message to the agent (leave empty to stop and wait)")}
          aria-label={isPlan ? tr("計画で直してほしいこと", "What should change in the plan") : tr("拒否の理由", "Reason for denying")}
          onChange={(e) => setReason(e.target.value)}
        />
      )}
      <div className="approval-card-actions">
        {busy ? (
          <span className="dim small">
            <Spinner /> {tr("CLIへ渡しています", "Passing to the CLI")}
          </span>
        ) : denying ? (
          <>
            {isPlan ? (
              <Button size="sm" variant={planReason ? undefined : "danger"} disabled={off} onClick={() => answer({ decision: "deny", reason: planReason || null })}>
                {planReason ? tr("伝えて計画を続ける", "Send and keep planning") : tr("止める", "Stop")}
              </Button>
            ) : (
              <Button size="sm" variant="danger" disabled={off} onClick={() => answer({ decision: "deny", reason: reason.trim() || null })}>
                {reason.trim() ? tr("拒否して伝える", "Deny and tell the agent") : tr("拒否して止める", "Deny and stop")}
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => setDenying(false)}>
              {tr("戻る", "Back")}
            </Button>
          </>
        ) : v.answerable === "tool" ? (
          <>
            <Button size="sm" variant="primary" disabled={off} onClick={() => answer({ decision: "allow" })} title={tr("この1回だけ許可します", "Allows this one time only")}>
              {tr("許可", "Allow")}
            </Button>
            <Button size="sm" disabled={off} onClick={() => setDenying(true)}>
              {tr("拒否", "Deny")}
            </Button>
          </>
        ) : isPlan ? (
          <>
            <Button size="sm" variant="primary" disabled={off} onClick={() => approvePlan("acceptEdits")} title={tr("承認し、このセッションではファイルの編集を確認なしで進めます（端末の「Yes, auto-accept edits」）", "Approve and let this session edit files without asking (\"Yes, auto-accept edits\" in the terminal)")}>
              {tr("承認して編集を自動で許可", "Approve, auto-accept edits")}
            </Button>
            <Button size="sm" disabled={off} onClick={() => approvePlan("default")} title={tr("承認し、編集のたびに確認します（端末の「Yes, manually approve edits」）", "Approve and ask before each edit (\"Yes, manually approve edits\" in the terminal)")}>
              {tr("承認して毎回確認", "Approve, ask each time")}
            </Button>
            <Button size="sm" disabled={off} onClick={() => setDenying(true)}>
              {tr("直してもらう", "Request changes")}
            </Button>
          </>
        ) : isQuestion ? (
          <Button size="sm" variant="primary" disabled={off || !answers} onClick={() => (answers ? answer({ decision: "answer", answers }) : undefined)}>
            {tr("答える", "Answer")}
          </Button>
        ) : null}
        <span className="spacer" />
        {onTerminal && <Button size="sm" variant={v.answerable === "terminal" ? "amber" : "ghost"} icon="term" onClick={onTerminal} title={tr("端末で答える（「今後も許可」などもこちら）", "Answer in the terminal (also for options like \"always allow\")")} />}
      </div>
    </section>
  );
}
