// スマホの会話（DEC-230）：読む・答える・送る・止める。
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { tr } from "../shared/i18n";
import { call, errorMessage, onDomainChanged } from "../shared/ipc";
import { effectiveActivity } from "../shared/format";
import { notifyOnFail } from "../shared/notify";
import { useUi } from "../shared/store";
import { Button, ErrorBox, Loading, Pill, SendButton } from "../shared/ui";
import { useQuery } from "../shared/useQuery";
import { ApprovalCard } from "../features/sessions/ApprovalCard";
import type { PendingApproval } from "../features/sessions/approval";
import { ChatLog, type PhoneItem } from "./ChatLog";
import { asksLabel, isLive, needsAnswer, runName, type PhoneAttention, type PhoneRun } from "./model";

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

export function RunScreen({ runId }: { runId: string }) {
  const q = useQuery(["runs", "attention", "sessions", "tasks"], () => call<PhoneRun[]>("session_list", { runId }).then((v) => v[0] ?? null), [runId]);
  const attention = useQuery(["attention", "runs"], () => call<PhoneAttention[]>("attention_list"), []);
  const r = q.data;
  const live = !!r && isLive(r);
  const waiting = !!r && needsAnswer(r);
  const { conv, error } = useConversation(runId, live);
  const cards = useApprovals(runId, waiting);
  const [ending, setEnding] = useState(false);

  // いちばん下を見ているときだけ、新しい発言についていく
  const body = useRef<HTMLElement>(null);
  const [follow, setFollow] = useState(true);
  useLayoutEffect(() => {
    if (follow && body.current) body.current.scrollTop = body.current.scrollHeight;
  }, [conv, follow, cards.length, r === undefined]);

  const act = r ? effectiveActivity(r.processState, r.activityState) : null;
  const ask = (attention.data ?? []).find((a) => a.runId === runId);
  const stop = (mode: "interrupt" | "graceful") => notifyOnFail(call("session_stop", { runId, mode }));

  return (
    <>
      <header className="mb-head">
        <a className="mb-back" href="#/" aria-label={tr("一覧へ戻る", "Back to the list")}>
          ←
        </a>
        <div className="grow mb-head-text">
          <h1 className="ellipsis">{r ? runName(r) : " "}</h1>
          <div className="dim small ellipsis">{r && [r.projectName, r.branch].filter(Boolean).join(" · ")}</div>
        </div>
        {act && <Pill tone={act.tone}>{(waiting ? asksLabel(ask) : null) ?? act.label}</Pill>}
      </header>
      {live && (
        <div className="mb-tools">
          {ending ? (
            <>
              <span className="grow small">{tr("CLI を終了しますか？", "Quit the CLI?")}</span>
              {/* 「終了」と同じ位置には「やめる」を置く（二度押しで終わらせない） */}
              <Button size="sm" variant="danger" onClick={() => stop("graceful").then(() => setEnding(false))}>
                {tr("終了する", "Quit")}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setEnding(false)}>
                {tr("やめる", "Cancel")}
              </Button>
            </>
          ) : (
            <>
              <span className="spacer" />
              <Button size="sm" onClick={() => stop("interrupt")} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")}>
                {tr("中断", "Interrupt")}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setEnding(true)}>
                {tr("終了", "Quit")}
              </Button>
            </>
          )}
        </div>
      )}
      <main
        className="mb-body mb-chat"
        ref={body}
        onScroll={(e) => {
          const el = e.currentTarget;
          setFollow(el.scrollHeight - el.scrollTop - el.clientHeight < 40);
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
          <Composer runId={runId} onSent={() => setFollow(true)} />
        ) : (
          <div className="mb-note small">{tr("このCLIは承認待ちを確かめられないため、スマホからは送れません（見る・止めるだけ）", "yoke can't tell whether this CLI is waiting for approval, so you can only view and stop it here")}</div>
        )
      ) : null}
    </>
  );
}

function Composer({ runId, onSent }: { runId: string; onSent: () => void }) {
  const toast = useUi((s) => s.toast);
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
  return (
    <div className="mb-composer">
      <textarea rows={Math.min(6, Math.max(1, text.split("\n").length))} value={text} onChange={(e) => setText(e.target.value)} placeholder={tr("指示を書く", "Write an instruction")} aria-label={tr("指示", "Instruction")} />
      <SendButton disabled={!text.trim()} onClick={send} />
    </div>
  );
}
