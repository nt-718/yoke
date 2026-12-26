// スマホの会話（DEC-20261224-phone-remote・DEC-20261226-phone-fewer-taps）：読む・答える・送る・止める。答えたら、次の対応待ちへ進める。
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { tr } from "../shared/i18n";
import { call, errorMessage, onDomainChanged } from "../shared/api/ipc";
import { ADAPTER, effectiveActivity } from "../shared/format";
import { notifyOnFail } from "../shared/notify";
import { useNotifications } from "../shared/notifications/store";
import { Button, ErrorBox, Loading, Pill, SendButton, StopButton } from "../shared/ui";
import { useQuery } from "../shared/api/useQuery";
import { ApprovalCard } from "../features/sessions/approvals/ApprovalCard";
import type { PendingApproval } from "../features/sessions/approvals/approval";
import { useArmed } from "./armed";
import { ChatLog, type PhoneItem } from "./ChatLog";
import { asksLabel, isIdle, isLive, needsAnswer, nextWaiting, runName, type PhoneAttention, type PhoneRun } from "./model";
import { goBack, replaceRoute } from "./nav";
import { NowBar, PlanList, usePhoneNow, type PhoneNow } from "./now";

interface Conv {
  available: boolean;
  unchanged?: boolean | null;
  reason?: string | null;
  rev?: number;
  items?: PhoneItem[] | null;
  omitted?: number | null;
  olderSkipped?: boolean | null;
}

/** 書きかけ（一覧へ戻っても消さない。画面を閉じるまで） */
const drafts = new Map<string, string>();

/** 会話ログ。変わったときだけ中身を受け取る */
function useConversation(runId: string, live: boolean) {
  const [conv, setConv] = useState<Conv | null>(null);
  const [error, setError] = useState<unknown>(null);
  useEffect(() => {
    let stopped = false;
    let busy = false;
    let again = false;
    let rev: number | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = async () => {
      if (busy) {
        again = true;
        return;
      }
      busy = true;
      clearTimeout(timer);
      if (!document.hidden) {
        try {
          const d = await call<Conv>("conversation_read", { runId, knownRev: rev });
          if (stopped) return;
          setError(null);
          if (!d.unchanged) {
            setConv(d);
            rev = d.available ? (d.rev ?? null) : null;
          }
        } catch (e) {
          if (!stopped) setError(e);
        }
      }
      busy = false;
      if (stopped) return;
      if (again) {
        again = false;
        void tick();
      } else timer = setTimeout(tick, live ? 2500 : 15_000);
    };
    void tick();
    const off = onDomainChanged((entity, id) => {
      if (entity === "runs" && (id === null || id === runId)) void tick();
    });
    const wake = () => !document.hidden && void tick();
    document.addEventListener("visibilitychange", wake);
    return () => {
      stopped = true;
      clearTimeout(timer);
      off();
      document.removeEventListener("visibilitychange", wake);
    };
  }, [runId, live]);
  return { conv, error };
}

/** 答えを待っている承認・質問。待ちがある間だけ読む */
function useApprovals(runId: string, waiting: boolean): PendingApproval[] {
  const [cards, setCards] = useState<PendingApproval[]>([]);
  useEffect(() => {
    if (!waiting) {
      setCards([]);
      return;
    }
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = async () => {
      try {
        const v = await call<PendingApproval[]>("approval_pending", { runId });
        if (!stopped) setCards(v);
      } catch {
        // つながらない間は、出ているカードをそのまま残す（答えの失敗は押したときに知らせる）
      }
      if (!stopped) timer = setTimeout(tick, 1000);
    };
    void tick();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [runId, waiting]);
  return cards;
}

/** ほかに答えを待っているセッション。待ちの知らせがあるときだけ、一覧を読む */
function useNextWaiting(runId: string, attention: PhoneAttention[] | undefined) {
  const others = (attention ?? []).filter((a) => a.runId !== runId).map((a) => a.runId);
  const key = Array.from(new Set(others)).sort().join(",");
  const q = useQuery(["attention"], () => (key ? call<PhoneRun[]>("session_list") : Promise.resolve([])), [key]);
  return nextWaiting(q.data ?? [], runId);
}

export function RunScreen({ runId }: { runId: string }) {
  const q = useQuery(["runs", "attention", "sessions", "tasks"], () => call<PhoneRun[]>("session_list", { runId }).then((v) => v[0] ?? null), [runId]);
  const attention = useQuery(["attention", "runs"], () => call<PhoneAttention[]>("attention_list"), []);
  const r = q.data;
  const live = !!r && isLive(r);
  const waiting = !!r && needsAnswer(r);
  const { conv, error } = useConversation(runId, live);
  const cards = useApprovals(runId, waiting);
  const next = useNextWaiting(runId, attention.data);
  const now = usePhoneNow(live)[runId];
  const [menu, setMenu] = useState(false);

  // いちばん下を見ているときだけ、新しい発言についていく
  const body = useRef<HTMLElement>(null);
  const [follow, setFollow] = useState(true);
  const working = live && !waiting && !!r && !isIdle(r);
  useLayoutEffect(() => {
    if (follow && body.current) body.current.scrollTop = body.current.scrollHeight;
  }, [conv, follow]);
  // 下の帯・承認カード・キーボードで会話の高さが変わっても、いちばん下を見せ続ける
  const height = useRef(0);
  useEffect(() => {
    const el = body.current;
    if (!el) return;
    const o = new ResizeObserver(() => {
      height.current = el.clientHeight;
      if (follow) el.scrollTop = el.scrollHeight;
    });
    o.observe(el);
    return () => o.disconnect();
  }, [follow]);

  const act = r ? effectiveActivity(r.processState, r.activityState) : null;
  const askOf = (id: string) => (attention.data ?? []).find((a) => a.runId === id);
  const ask = askOf(runId);
  const stop = (mode: "interrupt" | "graceful") => notifyOnFail(call("session_stop", { runId, mode }));

  return (
    <>
      <header className="mb-head">
        <button type="button" className="mb-back" onClick={goBack} aria-label={tr("一覧へ戻る", "Back to the list")}>
          ←
        </button>
        <div className="grow mb-head-text">
          <h1>{r ? runName(r) : " "}</h1>
          <div className="mb-head-sub">
            <span className="dim small ellipsis">{r?.projectName}</span>
            {act && <Pill tone={act.tone}>{(waiting ? asksLabel(ask) : null) ?? act.label}</Pill>}
          </div>
        </div>
        {r && (
          <button type="button" className="mb-more" aria-expanded={menu} aria-label={live ? tr("詳細・中断・終了", "Details, interrupt and quit") : tr("詳細", "Details")} onClick={() => setMenu(!menu)}>
            ⋯
          </button>
        )}
      </header>
      {menu && r && <RunMenu r={r} plan={live && !working ? now?.plan : null} live={live} onStop={(mode) => stop(mode).then(() => setMenu(false))} />}
      <main
        className="mb-body mb-chat"
        ref={body}
        onScroll={(e) => {
          const el = e.currentTarget;
          // 高さが変わったためのずれは、人が送ったものではない（上の ResizeObserver が合わせる）
          if (el.clientHeight === height.current) setFollow(el.scrollHeight - el.scrollTop - el.clientHeight < 40);
        }}
      >
        <ErrorBox error={q.error ?? (conv ? null : error)} onRetry={q.reload} />
        {!conv && !error && <Loading />}
        {q.data === null && <p className="dim">{tr("このセッションは見つかりません", "This session wasn't found")}</p>}
        {conv && !conv.available && <p className="dim">{conv.reason || tr("会話はまだありません", "No conversation yet")}</p>}
        {conv?.available && ((conv.omitted ?? 0) > 0 || conv.olderSkipped) && <p className="dim small">{tr("これより前の会話は Mac で見られます", "Earlier messages are available on your Mac")}</p>}
        {conv?.items && <ChatLog items={conv.items} />}
        {r?.failureMessage && <p className="mb-err">{r.failureMessage}</p>}
      </main>
      {!follow && (
        <button className="chat-jump mb-jump" onClick={() => setFollow(true)}>
          {tr("↓ 最新へ", "↓ Latest")}
        </button>
      )}
      {working && <NowBar now={now} />}
      {!waiting && cards.length === 0 && next.run && <NextWaiting r={next.run} more={next.more} ask={askOf(next.run.runId)} />}
      {/* keyで作り直す：次の確認に、前の確認の入力や押せる状態を引き継がない */}
      {cards.length > 0 ? (
        <ApprovalCard key={cards[0].id} runId={runId} p={cards[0]} more={cards.length - 1} />
      ) : waiting ? (
        <div className="mb-note" role="alert">
          <b>{tr("Mac の端末で答えてください", "Answer in the terminal on your Mac")}</b>
          {ask?.summary && <div className="small">{ask.summary}</div>}
        </div>
      ) : live && r ? (
        r.features.sendPrompt ? (
          <Composer runId={runId} busy={r.activityState === "working"} onSent={() => setFollow(true)} onStop={() => stop("interrupt").then(() => undefined)} />
        ) : (
          <div className="mb-note mb-note-plain mb-readonly small">
            <span className="grow">{tr("このCLIは承認待ちを確かめられないため、スマホからは送れません（見る・止めるだけ）", "yoke can't tell whether this CLI is waiting for approval, so you can only view and stop it here")}</span>
            {r.activityState === "working" && <StopButton onClick={() => stop("interrupt").then(() => undefined)} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")} />}
          </div>
        )
      ) : r ? (
        <div className="mb-note mb-note-plain small">{tr("終了しています。続きは Mac で", "This session has ended. Continue it on your Mac")}</div>
      ) : null}
    </>
  );
}

/** 「⋯」：ふだんは要らない詳細と、止める操作 */
function RunMenu({ r, plan, live, onStop }: { r: PhoneRun; plan: PhoneNow["plan"] | undefined; live: boolean; onStop: (mode: "interrupt" | "graceful") => Promise<void> }) {
  const [ending, setEnding] = useState(false);
  return (
    <div className="mb-menu">
      <dl className="mb-kv">
        {r.branch && (
          <>
            <dt>{tr("ブランチ", "Branch")}</dt>
            <dd>{r.branch}</dd>
          </>
        )}
        <dt>{tr("エージェント", "Agent")}</dt>
        <dd>{r.agentName ?? ADAPTER[r.adapter]}</dd>
        {plan && plan.now.length + plan.next.length + plan.done > 0 && (
          <>
            <dt>{tr("計画", "Plan")}</dt>
            <dd>
              {plan.now[0]}
              <PlanList plan={plan} />
            </dd>
          </>
        )}
      </dl>
      {live &&
        (ending ? (
          <div className="mb-menu-act">
            <span className="grow small">{tr("CLI を終了しますか？", "Quit the CLI?")}</span>
            {/* 「終了」と同じ位置には「やめる」を置く（二度押しで終わらせない） */}
            <Button size="sm" variant="danger" onClick={() => onStop("graceful")}>
              {tr("終了する", "Quit")}
            </Button>
            <Button size="sm" onClick={() => setEnding(false)}>
              {tr("やめる", "Cancel")}
            </Button>
          </div>
        ) : (
          <div className="mb-menu-act">
            <span className="grow" />
            <Button size="sm" onClick={() => onStop("interrupt")} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")}>
              {tr("中断", "Interrupt")}
            </Button>
            <Button size="sm" onClick={() => setEnding(true)}>
              {tr("終了", "Quit")}
            </Button>
          </div>
        ))}
    </div>
  );
}

/** 次の対応待ちへ。一覧へ戻らずに進み、「←」では一覧に戻る */
function NextWaiting({ r, more, ask }: { r: PhoneRun; more: number; ask?: PhoneAttention }) {
  const act = effectiveActivity(r.processState, r.activityState);
  return (
    <button type="button" className="mb-next" onClick={() => replaceRoute({ screen: "run", runId: r.runId })}>
      <span className="grow mb-next-text">
        <span className="mb-next-label">
          {tr("次の対応待ち", "Next to answer")} <Pill tone={act.tone}>{asksLabel(ask) ?? act.label}</Pill>
          {more > 0 && <span> {tr(`ほか${more}件`, `${more} more`)}</span>}
        </span>
        <b className="ellipsis">{runName(r)}</b>
      </span>
      <span className="mb-next-arrow" aria-hidden="true">
        →
      </span>
    </button>
  );
}

function Composer({ runId, busy, onSent, onStop }: { runId: string; busy: boolean; onSent: () => void; onStop: () => Promise<void> }) {
  const toast = useNotifications((s) => s.toast);
  const [text, setTextState] = useState(drafts.get(runId) ?? "");
  const setText = (v: string) => {
    drafts.set(runId, v);
    setTextState(v);
  };
  const send = async () => {
    try {
      await call("session_send_prompt", { runId, text });
      setText("");
      onSent();
    } catch (e) {
      // 書いた文は残す
      toast("error", errorMessage(e));
    }
  };
  // 応答中で入力が空なら、送信の位置に中断を出す（Mac のチャットと同じ。DEC-20261212-merge-status-into-input）
  const stops = busy && !text.trim();
  const armed = useArmed(stops);
  return (
    <div className="mb-composer">
      <textarea rows={Math.min(6, Math.max(1, text.split("\n").length))} value={text} onChange={(e) => setText(e.target.value)} placeholder={tr("指示を書く", "Write an instruction")} aria-label={tr("指示", "Instruction")} />
      {stops ? <StopButton disabled={!armed} onClick={onStop} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")} /> : <SendButton disabled={!text.trim()} onClick={send} />}
    </div>
  );
}
