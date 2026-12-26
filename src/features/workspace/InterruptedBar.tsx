// 途切れたセッション（yoke の終了・クラッシュで止まったもの）をまとめて再開する帯（DEC-20261201-resume-interrupted-sessions）。
// 再開できるものがあるときだけ、どの画面でも上に出す。依頼は送らず、会話の続きを開くだけ。
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Button, Icon } from "../../shared/ui";
import { plural, tr } from "../../shared/i18n";
import { barText, resumeToast, type Interrupted, type ResumeResult } from "./interrupted";
import * as L from "./layout";
import { wsApply } from "./store";

export function InterruptedBar() {
  const toast = useUi((s) => s.toast);
  const q = useQuery<Interrupted[]>(["runs", "sessions", "tasks", "projects"], () => call<Interrupted[]>("interrupted_list"), []);
  const list = q.data ?? [];
  const text = barText(list);
  if (!text) return null;
  const resume = async () => {
    try {
      const r = await call<ResumeResult>("interrupted_resume", { runIds: list.filter((x) => x.resumable).map((x) => x.runId) });
      // 前のセッションを表示していたペインを、そのまま新しいものに替える（表示していなければ開かない）
      wsApply((ws) => L.replaceRuns(ws, Object.fromEntries(r.resumed.map((x) => [x.oldRunId, x.runId]))));
      const t = resumeToast(r);
      toast(t.kind, t.text);
    } catch (e) {
      toast("error", errorMessage(e));
    }
    q.reload();
  };
  return (
    <div className="interrupted-bar" role="status">
      <Icon name="history" size={14} />
      <span className="grow ellipsis" title={text.detail}>
        {tr(<>途切れたセッション {text.count}件</>, <>{plural(text.count, "interrupted session")}</>)} <span className="dim">{text.names}</span>
      </span>
      <Button size="sm" variant="primary" icon="play" onClick={resume} title={tr("すべて再開", "Resume all")} />
      <button
        className="iconbtn"
        title={tr("消す（1つずつの再開はできます）", "Dismiss (you can still resume them one by one)")}
        aria-label={tr("消す", "Dismiss")}
        onClick={() => {
          call("interrupted_dismiss")
            .then(q.reload)
            .catch((e) => toast("error", errorMessage(e)));
        }}
      >
        <Icon name="close" size={12} />
      </button>
    </div>
  );
}
