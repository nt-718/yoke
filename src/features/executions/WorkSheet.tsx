// 会話のペインに重ねて出す「進み具合」と、その中で見る担当の会話（DEC-20261226-work-sheet）。
// 覆うのはそのペインだけ。ほかのペイン・タブ・ショートカットは、そのまま使える（画面全体を止めるダイアログではない）。
import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { useUi } from "../../app/navigation/store";
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { PROCESS_STATE } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { isImeComposing } from "../../shared/ime";
import { Button, Empty, ErrorBox, Icon, Loading } from "../../shared/ui";
import { ChatView } from "../sessions/chat/ChatView";
import { useRunViews } from "../sessions/runView";
import * as L from "../workspace/layout";
import { useWorkspace } from "../workspace/store";
import { ExecutionPanel, TaskAsk, useExecution } from "./ExecutionPanel";
import { runRole } from "./model";
import { closeSheet, SheetBack, talkIn, useWorkSheets, type WorkSheetState } from "./sheet";
import "./executions.css";

/** 重ねる枠。`.run-stage` の中で、後ろに置く部品のすぐ次に置く */
function PaneSheet({ label, focused, tools, onBack, onClose, children }: { label: string; focused: boolean; tools?: ReactNode; onBack?: () => void; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLElement>(null);
  // 閉じたら、会話ならその入力欄へ、タスクの画面なら押したボタンへ戻る
  useEffect(() => {
    const behind = ref.current?.parentElement?.previousElementSibling;
    const opener = document.activeElement;
    return () => {
      const at = document.activeElement;
      if (!behind?.isConnected || (at && at !== document.body)) return;
      const to = behind.matches(".run-body") ? behind.querySelector("textarea") : opener;
      if (to instanceof HTMLElement && to !== document.body) to.focus({ preventScroll: true });
    };
  }, []);
  // 打ったキーが後ろの会話へ行かないよう、このペインを使っている間はここにいる。
  // 押したボタンが隠れると（「会話」「← 進み具合」）、フォーカスは少し後で外れるので、隠れたものも「いない」と数える
  useEffect(() => {
    const el = ref.current;
    const at = document.activeElement;
    if (focused && el && (!el.contains(at) || at?.closest("[hidden]"))) el.focus({ preventScroll: true });
  }, [focused, label]);
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.defaultPrevented || isImeComposing(e)) return;
    // 上に開いているもの（結果のダイアログ・メニューなど）を先に閉じる
    if (document.querySelector('.modal, .palette, [role="dialog"], [role="menu"]')) return;
    e.stopPropagation();
    // 入力中の Esc は、ほかの画面と同じく入力欄から抜けるだけ
    if ((e.target as HTMLElement).matches('textarea, select, input:not([type="radio"])')) ref.current?.focus({ preventScroll: true });
    else (onBack ?? onClose)();
  };
  return (
    <div className="pane-sheet-back" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <section ref={ref} className="pane-sheet" aria-label={label} tabIndex={-1} onKeyDown={onKeyDown}>
        <header className="pane-sheet-head">
          {onBack && (
            <Button size="sm" variant="ghost" onClick={onBack} title={tr("進み具合へ戻る（Esc）", "Back to the progress (Esc)")}>
              {tr("← 進み具合", "← Progress")}
            </Button>
          )}
          <b className="ellipsis grow">{label}</b>
          {tools}
          <button className="iconbtn" onClick={onClose} title={tr("閉じる", "Close")} aria-label={tr("閉じる", "Close")}>
            <Icon name="close" size={12} />
          </button>
        </header>
        {children}
      </section>
    </div>
  );
}

/** その run の会話。読むだけでなく、承認・質問に答え、続きを頼める */
function Talk({ runId, onPane }: { runId: string; onPane: () => void }) {
  const q = useQuery(["runs", "sessions", "usage", "attention", "tasks"], () => call<any[]>("session_list", { filter: { runIds: [runId] } }), [runId]);
  const att = useQuery(["attention", "runs"], () => call<any[]>("attention_list", { includeClosed: false }), []);
  // 隣のペインに同じ会話が出ていれば、入力欄はそちらの1つだけにする（書きかけが2つに分かれないように）
  const beside = useWorkspace((s) => L.visibleTabs(s.ws).some((t) => L.panesOf(t.root).some((p) => p.runId === runId && (!t.zoom || t.zoom === p.id))));
  const r = q.data?.[0];
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  if (!r) return <Empty title={tr("セッションなし", "No sessions")} />;
  const live = ["starting", "running", "stopping"].includes(r.processState);
  const terminal = () => {
    useRunViews.getState().setView(runId, "term");
    onPane();
  };
  return (
    <>
      <ChatView
        run={r}
        live={live}
        input={!beside}
        approvals={(att.data ?? []).filter((a) => a.runId === runId && (a.kind === "approval" || a.kind === "input"))}
        onTerminal={terminal}
        // 端末は1か所にしか出せないので、ここには出さず、ペインで開いてもらう
        fallback={
          <div className="chat-note">
            <Button size="sm" onClick={terminal}>
              {tr("端末をペインで開く", "Open the terminal in a pane")}
            </Button>
          </div>
        }
      />
      {live && beside && <div className="chat-note">{tr("この会話は隣のペインにも出ています。続きは、そちらの入力欄から頼めます", "This conversation is also open in another pane. Use the input there to continue it")}</div>}
      {!live && (
        <div className="ended-bar" role="status">
          {PROCESS_STATE[r.processState]?.label ?? tr("終了", "Exited")}
        </div>
      )}
    </>
  );
}

function PaneButton({ onClick }: { onClick: () => void }) {
  return (
    <Button size="sm" variant="ghost" onClick={onClick} title={tr("この会話をペインで開きます（端末や変更も見るとき）", "Opens this conversation in a pane, with its terminal and changes")}>
      {tr("ペインで開く", "Open in a pane")}
    </Button>
  );
}

/** 会話のペインに重ねる進み具合。asking：この会話の承認・入力待ちが、後ろに隠れている */
export function WorkSheet({ runId, title, focused, asking }: { runId: string; title: string; focused: boolean; asking: boolean }) {
  const s = useWorkSheets((x) => x.open[runId]);
  return s ? <Sheet key={`${s.taskId}.${s.execId}`} runId={runId} s={s} title={title} focused={focused} asking={asking} /> : null;
}

function Sheet({ runId, s, title, focused, asking }: { runId: string; s: WorkSheetState; title: string; focused: boolean; asking: boolean }) {
  const navigate = useUi((x) => x.navigate);
  const x = useExecution(s.taskId, s.execId);
  const close = () => closeSheet(runId);
  const back = () => talkIn(runId, null);
  // このペインの会話なら、閉じれば後ろにある
  const talk = (id: string) => (id === runId ? close() : talkIn(runId, id));
  const id = s.talk;
  const pane = () => {
    back();
    if (id) navigate({ screen: "session", id });
  };
  return (
    <PaneSheet
      label={id ? runRole(x.e, id) : title}
      focused={focused}
      onBack={id ? back : undefined}
      onClose={close}
      tools={
        id ? (
          <PaneButton onClick={pane} />
        ) : (
          <Button size="sm" variant="ghost" onClick={() => navigate({ screen: "task", id: s.taskId })} title={tr("頼んだこと・起動の設定・ほかのセッションを見ます", "Shows the request, launch settings and other sessions")}>
            {tr("タスクを開く", "Open the task")}
          </Button>
        )
      }
    >
      {/* 会話を見て戻ったときに、見ていた所と開いた所を残す */}
      <div className="pane-sheet-body" hidden={!!id}>
        {asking && (
          <div className="notice notice-amber row row-wrap">
            <span>{tr("後ろの会話が、承認か入力を待っています", "The conversation behind this is waiting for approval or input")}</span>
            <Button size="sm" variant="amber" onClick={close}>
              {tr("会話に戻る", "Back to it")}
            </Button>
          </div>
        )}
        <TaskAsk x={x} onTalk={talk} />
        {!x.e && !x.error && <Loading />}
        <ExecutionPanel x={x} onTalk={talk} />
      </div>
      {id && (
        <SheetBack.Provider value={back}>
          <Talk key={id} runId={id} onPane={pane} />
        </SheetBack.Provider>
      )}
    </PaneSheet>
  );
}

/** タスクの画面に重ねる会話 */
export function TalkSheet({ runId, e, focused, onClose }: { runId: string; e: any; focused: boolean; onClose: () => void }) {
  const navigate = useUi((x) => x.navigate);
  const pane = () => {
    onClose();
    navigate({ screen: "session", id: runId });
  };
  return (
    <PaneSheet label={runRole(e, runId)} focused={focused} onClose={onClose} tools={<PaneButton onClick={pane} />}>
      <SheetBack.Provider value={onClose}>
        <Talk key={runId} runId={runId} onPane={pane} />
      </SheetBack.Provider>
    </PaneSheet>
  );
}
