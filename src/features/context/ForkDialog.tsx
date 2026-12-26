// 会話の途中から分岐（DEC-20261212-branch-from-message）。選んだ発言までのテキストを編集し、同じ作業フォルダで新しく起動する。
import { useEffect, useRef, useState } from "react";
import { call, errorMessage, newRequestId } from "../../shared/api/ipc";
import { plural, tr } from "../../shared/i18n";
import { useUi } from "../../app/navigation/store";
import { Button, ErrorBox, Field, Loading, Modal } from "../../shared/ui";
import type { ContinuationAdapter } from "./continuation";
import { FIRST_MESSAGE_MAX, forkRequest, messageChars, type ForkDraft } from "./fork";

export function ForkDialog({ run, itemId, onClose, onLaunched }: { run: any; itemId: string; onClose: () => void; onLaunched: (runId: string) => void }) {
  const toast = useUi(s => s.toast);
  const [draft, setDraft] = useState<ForkDraft | null>(null);
  const [adapter, setAdapter] = useState<ContinuationAdapter>(run.adapter);
  const [text, setText] = useState("");
  const [err, setErr] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const starting = useRef(false);
  useEffect(() => {
    let stopped = false;
    setDraft(null);
    setErr(null);
    call<ForkDraft>("session_fork_draft", { runId: run.runId, itemId })
      .then(d => { if (!stopped) { setDraft(d); setText(d.text); setAdapter(d.adapter); } })
      .catch(e => { if (!stopped) setErr(e); });
    return () => { stopped = true; };
  }, [run.runId, itemId]);
  const chars = messageChars(text);
  const valid = !!draft && !!text.trim() && chars <= FIRST_MESSAGE_MAX;
  const launch = async () => {
    if (!draft || !valid || starting.current) return;
    starting.current = true;
    setBusy(true);
    try {
      const plan = await call<any>("session_plan_launch", { request: forkRequest(draft, adapter, text) });
      if (!plan.initialPrompt?.send) throw new Error(tr(`分岐の会話を送れません：${plan.initialPrompt?.reason ?? "CLIが未対応です"}`, `Can't send the branch context: ${plan.initialPrompt?.reason ?? "the CLI doesn't support it"}`));
      const launched = await call<any>("session_launch", { requestId: newRequestId(), planId: plan.planId });
      onLaunched(launched.runId);
      onClose();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      starting.current = false;
      setBusy(false);
    }
  };
  return <Modal title={tr("ここから分岐", "Branch from here")} wide onClose={() => { if (!starting.current) onClose(); }} footer={<>
    <Button disabled={busy} onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
    <Button variant="primary" icon="fork" disabled={busy || !valid} onClick={launch}>{tr("分岐を開く", "Open branch")}</Button>
  </>}>
    {err ? <ErrorBox error={err} /> : !draft ? <Loading /> : <div className="col">
      <p className="dim small">{tr("選んだ発言までの会話をテキストで引き継ぎ、同じタスクに新しいチャットを開きます。元のチャットは残ります。作業フォルダは共有し、ファイルは現在の状態で続けます。", "Carries over the conversation through the selected message as text and opens a new chat in the same task. The original chat stays open. Both chats share the working folder and its current files.")}</p>
      <Field label="CLI"><select disabled={busy} value={adapter} onChange={e => setAdapter(e.target.value as ContinuationAdapter)}>
        <option value="claude_code">Claude Code</option><option value="codex">Codex</option>
      </select></Field>
      <div className="small dim">{tr("思考・ツールの結果・画像・CLI内部の状態は引き継ぎません。必要な情報や分岐後の依頼を、下の文に追記できます。", "Reasoning, tool results, images, and internal CLI state are not carried over. Add any needed details or a request for the branch to the text below.")}</div>
      {draft.located === "estimated" && <div className="notice notice-amber small" role="status">{tr("作業フォルダと開始時刻から推定した会話ログです。分岐する内容を確認してください。", "This log was inferred from the working folder and start time. Check the content before branching.")}</div>}
      {(draft.olderSkipped || draft.omittedMessages > 0 || draft.truncatedMessages > 0 || draft.imagesOmitted > 0) && <div className="notice notice-amber small" role="status">
        {tr(`省略：古い発言 ${draft.omittedMessages}件、短縮 ${draft.truncatedMessages}件、画像 ${draft.imagesOmitted}枚。${draft.olderSkipped ? "ログの古い部分も読み込み範囲外です。" : ""}`, `Omitted: ${draft.omittedMessages} older ${plural(draft.omittedMessages, "message", "messages")}, ${draft.truncatedMessages} shortened ${plural(draft.truncatedMessages, "message", "messages")}, ${draft.imagesOmitted} ${plural(draft.imagesOmitted, "image", "images")}.${draft.olderSkipped ? " The oldest part of the log was also outside the read range." : ""}`)}
      </div>}
      <Field label={tr("引き継ぐ会話と依頼", "Conversation and request to carry over")}>
        <textarea className="handoff-text" rows={16} value={text} disabled={busy} onChange={e => setText(e.target.value)} spellCheck={false} aria-label={tr("引き継ぐ会話と依頼", "Conversation and request to carry over")} />
      </Field>
      <div className={`small ${chars > FIRST_MESSAGE_MAX ? "notice notice-red" : "dim"}`} role={chars > FIRST_MESSAGE_MAX ? "alert" : undefined}>
        {tr(`${chars.toLocaleString()} / ${FIRST_MESSAGE_MAX.toLocaleString()}文字`, `${chars.toLocaleString()} / ${FIRST_MESSAGE_MAX.toLocaleString()} characters`)}
      </div>
    </div>}
  </Modal>;
}
