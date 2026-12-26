// 稼働中のセッションが今していることと、計画の今・残り（DEC-20261226-phone-fewer-taps）。言葉は Mac のペインの見出し・いまの動きと同じ規則を使う。
import { useEffect, useState } from "react";
import { tr } from "../shared/i18n";
import { call } from "../shared/api/ipc";
import { StatusDot } from "../shared/ui";
import { useTick } from "../shared/api/useQuery";
import { fmtSeconds } from "../features/sessions/activity/activityView";
import { planProgress } from "../features/sessions/activity/guidance";
import { elapsedSec, stepText, type NowStep } from "../features/sessions/activity/now";

export interface PhoneNow {
  /** 実行中のツール・考え中。分からないときは null */
  step: NowStep | null;
  /** 作業フォルダで始めた作業の計画。ないときは null。done は済んだ数 */
  plan: { now: string[]; next: string[]; done: number } | null;
}

const POLL_MS = 3000;

/** 前に読んだ値。画面を行き来した直後も、読み直すまでの間はこれを出す（行の高さを変えない） */
let last: Record<string, PhoneNow> = {};

/** 稼働中のセッションの今（runId → 値）。動いているものがある間だけ読む */
export function usePhoneNow(active: boolean): Record<string, PhoneNow> {
  const [all, setAll] = useState(last);
  useEffect(() => {
    if (!active) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = async () => {
      clearTimeout(timer);
      if (!document.hidden) {
        try {
          const v = await call<Record<string, PhoneNow>>("session_now");
          last = v;
          if (!stopped) setAll(v);
        } catch {
          // つながらないことは上の帯で知らせる。表示は前の値のまま
        }
      }
      if (!stopped) timer = setTimeout(tick, POLL_MS);
    };
    void tick();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [active]);
  return all;
}

const planOf = (n: PhoneNow | undefined) => (n?.plan ? planProgress(n.plan.now, n.plan.next, n.plan.done) : null);
const leftLabel = (n: number) => tr(`残り ${n}`, `${n} left`);

/** 一覧の行：計画の今と残り。計画がなければ実行中のツール。どちらも分からなければ出さない */
export function NowBrief({ now }: { now: PhoneNow | undefined }) {
  const plan = planOf(now);
  const step = now?.step ? stepText(now.step) : null;
  if (!plan && !step) return null;
  return (
    <span className="mb-row-now">
      <span className="mb-now-label">{plan ? plan.label : tr("今", "Now")}</span>
      <span className="grow ellipsis">{plan ? plan.text : step && `${step.head} ${step.detail}`}</span>
      {plan && plan.left > 0 && <span className="dim">{leftLabel(plan.left)}</span>}
    </span>
  );
}

/** 長いコマンドは2行まで。full なら全文 */
function StepLine({ step, full }: { step: NowStep; full: boolean }) {
  useTick(1000);
  const t = stepText(step);
  const sec = elapsedSec(step.since, Date.now());
  return (
    <span className="mb-now-step">
      <span className={full ? undefined : "mb-now-cmd"}>{`${t.head} ${t.detail}`}</span>
      {sec !== null && <span className="dim">{fmtSeconds(sec)}</span>}
    </span>
  );
}

/** 会話の下：計画の今と、実行中のツール・経過。計画があれば、押すと残りを出す */
export function NowBar({ now }: { now: PhoneNow | undefined }) {
  const [open, setOpen] = useState(false);
  const plan = planOf(now);
  if (!now || (!plan && !now.step)) return null;
  const body = (
    <>
      <StatusDot tone="teal" live />
      <span className="grow mb-now-text">
        {plan && (
          <span className={open ? undefined : "ellipsis"}>
            <span className="mb-now-label">{plan.label}</span> {plan.text}
          </span>
        )}
        {now.step && <StepLine step={now.step} full={open} />}
      </span>
      {plan && (
        <span className="dim mb-now-left">
          {leftLabel(plan.left)} {open ? "▴" : "▾"}
        </span>
      )}
    </>
  );
  return (
    <div className="mb-now">
      {plan ? (
        <button type="button" className="mb-now-head" aria-expanded={open} onClick={() => setOpen(!open)}>
          {body}
        </button>
      ) : (
        <div className="mb-now-head">{body}</div>
      )}
      {open && now.plan && <PlanList plan={now.plan} />}
    </div>
  );
}

/** 計画の残りと、済んだ数 */
export function PlanList({ plan }: { plan: NonNullable<PhoneNow["plan"]> }) {
  return (
    <div className="mb-plan">
      {plan.now.length > 1 && (
        <ul>
          {plan.now.map((x, i) => (
            <li key={i}>{x}</li>
          ))}
        </ul>
      )}
      {plan.next.length > 0 && (
        <ol>
          {plan.next.map((x, i) => (
            <li key={i}>{x}</li>
          ))}
        </ol>
      )}
      <div className="dim small">{tr(`済み ${plan.done}`, `${plan.done} done`)}</div>
    </div>
  );
}
