// ホームの「決めていただくこと」と「任せていること」（DEC-20261226-hand-off）。
import { tr } from "../../shared/i18n";
import { fmtRelative } from "../../shared/format";
import { Button, KV } from "../../shared/ui";
import { useUi } from "../../app/navigation/store";
import { doneText, nextText, nowText, type ActiveWork } from "./active";
import "./executions.css";

/** 任せたことの問い1件。おすすめと引き換えまで見せ、決めるのは専用の画面で行う */
export function WorkAsk({ w }: { w: ActiveWork }) {
  const navigate = useUi((s) => s.navigate);
  const a = w.ask;
  const facts = (
    [
      [tr("おすすめ", "Recommended"), a?.recommend],
      [tr("理由", "Why"), a?.why],
      [tr("引き換え", "Trade-off"), a?.tradeoff],
    ] as [string, string | undefined][]
  ).filter((x): x is [string, string] => !!x[1]);
  return (
    <div className="ask">
      <div>
        <div className="row dim small">
          <span className="ellipsis grow">{tr(`${w.taskTitle} ・ ${w.projectName}`, `${w.taskTitle} · ${w.projectName}`)}</span>
          <span className="nowrap">{fmtRelative(w.updatedAt)}</span>
        </div>
        <h2 className="ask-title">{a?.title || w.taskTitle}</h2>
      </div>
      {facts.length > 0 && <KV items={facts} />}
      <div className="row">
        <Button variant="primary" onClick={() => navigate({ screen: "task", id: w.taskId })}>
          {tr("見て決める", "Look and decide")}
        </Button>
      </div>
    </div>
  );
}

/** 進んでいること1件：何をしているかと、次に声をかけるのはいつか */
export function WorkLine({ w }: { w: ActiveWork }) {
  const navigate = useUi((s) => s.navigate);
  return (
    <div className="work-line">
      <div>
        <div>{w.taskTitle}</div>
        <div className="dim small">{[nowText(w), nextText(w)].filter(Boolean).join(tr("。", ". "))}</div>
      </div>
      <span className="row">
        {w.stepsTotal ? <span className="dim small nowrap">{doneText(w.stepsDone ?? 0, w.stepsTotal)}</span> : null}
        <Button size="sm" variant="ghost" onClick={() => navigate({ screen: "task", id: w.taskId })}>
          {tr("様子を見る", "Take a look")}
        </Button>
      </span>
    </div>
  );
}
