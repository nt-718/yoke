// 新しいセッションで続ける（DEC-20261205-continue-in-new-session）。会話が長くなったセッションを区切り、引き継ぎメモを最初のメッセージにして
// 同じ作業フォルダで、CLIを選んで起動する。メモは AI に要約させず、記録（依頼・途中の指示・最後の返答・変更したファイル）から作る。
import { useEffect, useState } from "react";
import { call, errorMessage, newRequestId } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { Button, ErrorBox, Field, Loading, Modal, Toggle } from "../../shared/ui";
import { tr } from "../../shared/i18n";
import { approx } from "./ContextEstimate";
import { fmtTokens } from "../../shared/format";
import { estimateTokens } from "./gauge";
import { continuationRequest, type ContinuationAdapter, type HandoffDraft } from "./continuation";

export function ContinueDialog({ run, initialAdapter, onClose, onLaunched }: { run: any; initialAdapter?: ContinuationAdapter; onClose: () => void; onLaunched: (runId: string) => void }) {
  const toast = useUi((s) => s.toast);
  const [draft, setDraft] = useState<HandoffDraft | null>(null);
  const [adapter, setAdapter] = useState<ContinuationAdapter>(initialAdapter ?? run.adapter);
  const [err, setErr] = useState<unknown>(null);
  const [text, setText] = useState("");
  const [stopOld, setStopOld] = useState(true);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let stopped = false;
    setDraft(null);
    setErr(null);
    call<HandoffDraft>("session_handoff_draft", { runId: run.runId })
      .then((d) => {
        if (stopped) return;
        setDraft(d);
        setAdapter(initialAdapter ?? d.adapter);
        setText(d.text);
        setStopOld(d.live);
      })
      .catch((e) => { if (!stopped) setErr(e); });
    return () => { stopped = true; };
  }, [run.runId, initialAdapter]);
  const launch = async () => {
    if (!draft) return;
    setBusy(true);
    try {
      const request = continuationRequest(draft, adapter, text);
      const plan = await call<any>("session_plan_launch", { request });
      if (!plan.initialPrompt?.send) throw new Error(tr(`引き継ぎメモを送れません：${plan.initialPrompt?.reason ?? "CLIが未対応です"}`, `Can't send the handoff note: ${plan.initialPrompt?.reason ?? "the CLI doesn't support it"}`));
      const r = await call<any>("session_launch", { requestId: newRequestId(), planId: plan.planId });
      if (stopOld && draft.live) await call("session_stop", { runId: run.runId, mode: "graceful" }).catch((e) => toast("error", errorMessage(e)));
      onLaunched(r.runId);
      onClose();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const now = run.context?.usedTokens ?? null;
  return (
    <Modal
      title={tr("新しいセッションで続ける", "Continue in a new session")}
      onClose={() => { if (!busy) onClose(); }}
      wide
      footer={
        <>
          <Button disabled={busy} onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button variant="primary" icon="play" disabled={!draft || busy || !text.trim()} onClick={launch}>
            {adapter !== run.adapter ? tr("切り替えて続ける", "Switch and continue") : tr("起動", "Launch")}
          </Button>
        </>
      }
    >
      {err ? (
        <ErrorBox error={err} />
      ) : !draft ? (
        <Loading />
      ) : (
        <div className="col">
          <Field label="CLI">
            <select value={adapter} disabled={busy} onChange={(e) => setAdapter(e.target.value as ContinuationAdapter)}>
              <option value="claude_code">Claude Code</option>
              <option value="codex">Codex</option>
            </select>
          </Field>
          <div className="dim small">
            {now !== null
              ? tr(`今の会話 ${fmtTokens(now)} → 引き継ぎメモ ${approx(estimateTokens(text))}＋起動時の分`, `Current conversation ${fmtTokens(now)} → handoff note ${approx(estimateTokens(text))} + the startup context`)
              : tr("同じタスク・作業フォルダで、引き継ぎメモを最初のメッセージにして続けます", "Continues in the same task and working folder with the handoff note as the first message")}
          </div>
          <textarea className="handoff-text" rows={16} value={text} disabled={busy} onChange={(e) => setText(e.target.value)} spellCheck={false} aria-label={tr("引き継ぎメモ", "Handoff note")} />
          {draft.live && <Toggle checked={stopOld} onChange={setStopOld} disabled={busy} label={tr("元のセッションを止める", "Stop the original session")} hint={tr("起動できたら、元のセッションに終了を送ります", "Sends quit to the original session once the new one starts")} />}
        </div>
      )}
    </Modal>
  );
}
