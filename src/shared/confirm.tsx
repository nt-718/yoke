// 取り消せない操作の前の確認（DEC-20261130-confirm-destructive-actions）。App に ConfirmHost を1つ置き、どこからでも askConfirm で尋ねる。
// 元に戻せる操作（タスクのアーカイブ・再配置できるスキルなど）には使わない。確認に慣れて読まずに押すのを避けるため。
import { useEffect, useRef } from "react";
import { create } from "zustand";
import { Button, Modal } from "./ui";
import { tr } from "./i18n";

export interface ConfirmRequest {
  title: string;
  /** 何が失われるか・何が残るか */
  message: string;
  /** 実行するボタンの語 */
  label: string;
}

interface Pending extends ConfirmRequest {
  id: number;
  done: (ok: boolean) => void;
}

let seq = 0;

export const useConfirm = create<{ pending: Pending | null }>(() => ({ pending: null }));

/** 確認して、実行を選んだときだけ true。開いている確認があれば、それは取り消しとして扱う。 */
export function askConfirm(req: ConfirmRequest): Promise<boolean> {
  answerConfirm(false);
  return new Promise((done) => useConfirm.setState({ pending: { ...req, id: ++seq, done } }));
}

export function answerConfirm(ok: boolean) {
  const p = useConfirm.getState().pending;
  if (!p) return;
  useConfirm.setState({ pending: null });
  p.done(ok);
}

export function ConfirmHost() {
  const p = useConfirm((s) => s.pending);
  return p ? <ConfirmDialog key={p.id} p={p} /> : null;
}

function ConfirmDialog({ p }: { p: Pending }) {
  const cancel = useRef<HTMLSpanElement>(null);
  // Enter の連打で実行しないよう、最初はキャンセルに置く。閉じたら元の場所（端末など）へ戻す
  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    cancel.current?.querySelector("button")?.focus();
    return () => before?.focus();
  }, []);
  return (
    <Modal
      title={p.title}
      onClose={() => answerConfirm(false)}
      footer={
        <>
          <span ref={cancel}>
            <Button onClick={() => answerConfirm(false)}>{tr("キャンセル", "Cancel")}</Button>
          </span>
          <Button variant="danger" onClick={() => answerConfirm(true)}>
            {p.label}
          </Button>
        </>
      }
    >
      <p style={{ whiteSpace: "pre-wrap" }}>{p.message}</p>
    </Modal>
  );
}

/** 未保存の編集を破棄する前の確認 */
export const askDiscard = (name: string) =>
  askConfirm({ title: tr("未保存の編集を破棄しますか？", "Discard unsaved changes?"), message: tr(`「${name.trim() || "名前なし"}」の編集内容は元に戻せません。`, `Your edits to “${name.trim() || "Untitled"}” can't be recovered.`), label: tr("破棄", "Discard") });

/** 残ったプロセスを終了する前の確認 */
export const askTerminate = () =>
  askConfirm({ title: tr("残ったプロセスを終了しますか？", "Terminate the remaining processes?"), message: tr("処理中の内容は失われることがあります。", "Work in progress may be lost."), label: tr("終了", "Terminate") });

/**
 * セッションの停止に確認が要るか。応答を終えて入力を待っていて、会話を再開できるなら失うものがないので尋ねない。
 * 状態がわからないときは尋ねる。
 */
export function stopNeedsConfirm(r: { features?: { resume?: boolean } | null; activityState?: string | null }): boolean {
  const finished = r.activityState === "response_finished";
  // 再開できるかは CLI の名前ではなく、Rust が能力から決めた値（DEC-20261212-feature-based-ui）
  const resumable = !!r.features?.resume;
  return !(finished && resumable);
}

export async function askStop(r: Parameters<typeof stopNeedsConfirm>[0]): Promise<boolean> {
  if (!stopNeedsConfirm(r)) return true;
  const resumable = !!r.features?.resume;
  return askConfirm({
    title: tr("セッションを停止しますか？", "Stop this session?"),
    message: resumable ? tr("途中の作業は中断されます。会話は「再開」で続けられます。", "Work in progress will be interrupted. You can continue the conversation with Resume.") : tr("途中の作業は中断されます。この会話は yoke から再開できません。", "Work in progress will be interrupted. This conversation can't be resumed from yoke."),
    label: tr("停止", "Stop"),
  });
}
