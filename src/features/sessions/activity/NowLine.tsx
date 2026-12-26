// いまの動き（DEC-20261202-live-activity-in-overview）の1行：ツール名と対象（または「考え中」）と経過秒。動きが変わるたびに、ふわっと入れ替える。
import { useTick } from "../../../shared/api/useQuery";
import { fmtSeconds } from "./activityView";
import { elapsedSec, stepKey, stepText, type NowStep } from "./now";

export function NowLine({ step }: { step: NowStep }) {
  useTick(1000);
  const { head, detail, full } = stepText(step);
  const sec = elapsedSec(step.since, Date.now());
  return (
    <span className={`now-line now-${step.kind}`} title={full}>
      <span key={stepKey(step)} className="now-text">
        <span className="now-head">{head}</span>
        {detail && <span className="now-detail">{detail}</span>}
      </span>
      {sec !== null && <span className="now-sec">{fmtSeconds(sec)}</span>}
    </span>
  );
}
