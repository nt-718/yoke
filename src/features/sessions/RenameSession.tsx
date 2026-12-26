// エージェント（セッション）の名前を変える。ペインの「⋯」メニュー・タブのダブルクリック・サイドメニューから開く。
// 名前はyoke内の表示名で、CLIには送らない。空にするとタスク名の表示に戻る。
import { useState } from "react";
import { create } from "zustand";
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { Button, Field, Modal } from "../../shared/ui";
import { tr } from "../../shared/i18n";

export const SESSION_NAME_MAX = 40;

interface Target {
  sessionId: string;
  current: string | null;
  taskTitle: string;
}

const useRename = create<{ target: Target | null; set: (t: Target | null) => void }>((set) => ({ target: null, set: (target) => set({ target }) }));

/** session_list の行から名前の変更を開く。 */
export function openRenameSession(r: { sessionId?: string; sessionTitle?: string | null; taskTitle?: string | null } | null | undefined) {
  if (!r?.sessionId) return;
  useRename.getState().set({ sessionId: r.sessionId, current: r.sessionTitle ?? null, taskTitle: r.taskTitle ?? "" });
}

/** App に1つだけ置く。 */
export function RenameSessionHost() {
  const target = useRename((s) => s.target);
  const close = () => useRename.getState().set(null);
  return target ? <RenameDialog key={target.sessionId} target={target} onClose={close} /> : null;
}

function RenameDialog({ target, onClose }: { target: Target; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const [name, setName] = useState(target.current ?? "");
  const [busy, setBusy] = useState(false);
  const save = async (value: string) => {
    setBusy(true);
    try {
      await call("session_rename", { sessionId: target.sessionId, name: value });
      onClose();
    } catch (e) {
      toast("error", errorMessage(e));
      setBusy(false);
    }
  };
  const tooLong = name.trim().length > SESSION_NAME_MAX;
  return (
    <Modal
      title={tr("名前", "Name")}
      onClose={onClose}
      footer={
        <>
          {target.current && (
            <Button variant="ghost" disabled={busy} onClick={() => void save("")} title={tr("タスク名に戻します", "Goes back to the task name")}>
              {tr("外す", "Remove")}
            </Button>
          )}
          <div className="spacer" />
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button variant="primary" disabled={busy || tooLong} onClick={() => void save(name)}>
            {tr("保存", "Save")}
          </Button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!busy && !tooLong) void save(name);
        }}
      >
        <Field label={tr("名前", "Name")} hint={tr(`${SESSION_NAME_MAX}文字まで。空ならタスク名`, `Up to ${SESSION_NAME_MAX} characters. Uses the task name if empty`)}>
          <input autoFocus value={name} maxLength={SESSION_NAME_MAX + 10} placeholder={target.taskTitle ?? ""} onChange={(e) => setName(e.target.value)} />
        </Field>
      </form>
    </Modal>
  );
}
