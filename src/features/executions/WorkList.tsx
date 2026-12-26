// ホームの「決めていただくこと」と「任せていること」（DEC-20261226-hand-off）。
import { tr } from "../../shared/i18n";
import { fmtRelative } from "../../shared/format";
import { Button, KV } from "../../shared/ui";
import { doneText, nextText, nowText, type ActiveWork } from "./active";
import { openWork } from "./sheet";
import "./executions.css";

/** 任せたことの問い1件。おすすめと引き換えまで見せ、決めるのはまとめ役の会話に重ねた画面で行う */
export function WorkAsk({ w }: { w: ActiveWork }) {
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
        <Button variant="primary" onClick={() => openWork(w)}>
          {tr("見て決める", "Look and decide")}
        </Button>
      </div>
    </div>
  );
}

/** 進んでいること1件：何をしているかと、次に声をかけるのはいつか */
export function WorkLine({ w }: { w: ActiveWork }) {
  return (
    <div className="work-line">
      <div>
        <div>{w.taskTitle}</div>
        <div className="dim small">{[nowText(w), nextText(w)].filter(Boolean).join(tr("。", ". "))}</div>
      </div>
      <span className="row">
        {w.stepsTotal ? <span className="dim small nowrap">{doneText(w.stepsDone ?? 0, w.stepsTotal)}</span> : null}
        <Button size="sm" variant="ghost" onClick={() => openWork(w)}>
          {tr("様子を見る", "Take a look")}
        </Button>
      </span>
    </div>
  );
}
