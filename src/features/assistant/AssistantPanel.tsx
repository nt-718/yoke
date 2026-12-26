// アシスタントのパネル（docs/16-assistant-plan.md、DEC-20261128-assistant-and-proposals）。アプリ全体の右端に置き、どの画面からも使う。
// 中身は「yoke 操作」エージェントで起動した普通の Claude Code の run（自前でモデルを呼ばない）。
// - パネルを開いただけでは起動しない（利用枠を使うため）
// - AIの変更案（proposal）はカードで出し、反映・却下は人がここで押す
// - 送信時に今見ている画面の文脈を1行添える（入力欄の上に表示し、外せる）
import { MODEL_ALIASES } from "../../shared/models";
import { labels, tr } from "../../shared/i18n";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery, useTick } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { useDrafts } from "../../shared/drafts";
import { isImeComposing } from "../../shared/ime";
import { PermissionNotes, type PermissionNote } from "../../shared/PermissionNotes";
import { askStop } from "../../shared/confirm";
import { Branch, Button, Icon, Pill, SendButton, Spinner, StatusDot } from "../../shared/ui";
import { effectiveActivity, fmtRelative, sessionLabel } from "../../shared/format";
import { ChatView } from "../sessions/chat/ChatView";
import { copyText } from "../sessions/objective";
import { withPrefix } from "../sessions/chat/composer/attachments";
import { showRunWithChanges } from "../workspace/actions";
import { TerminalView } from "../terminal/TerminalView";
import { useWorkspace } from "../workspace/store";
import * as WL from "../workspace/layout";
import { ASSISTANT_DEFAULT, useAssistant } from "./store";
import { AssistantPenguin } from "../../app/Penguin";
import { mascotState } from "../../app/mascot";
import { PROPOSAL_STATUS, applyLabel, contextLine, contextTargets, insertAsk, launchPlace, newNotes, splitProposals, validModel, type CtxNames, type CtxTarget } from "./context";

const LIVE = ["starting", "running", "stopping"];

// 画面の名前は、ワークスペースのページの名前（PAGE_LABEL）と同じ。ページでないのはワークスペースだけ（DEC-20261213-consistent-terms）
const SCREEN_NAME: Record<string, string> = labels(() => ({
  ...WL.PAGE_LABEL,
  workspace: tr("ワークスペース", "Workspace"),
  session: tr("ワークスペース", "Workspace"),
}));

/** 今見ている画面と、依頼の対象の候補（先頭が既定。DEC-20261129-prepare-diff-review） */
function useScreenContext(assistantRunId: string | null): { screen: string; targets: CtxTarget[] } {
  const route = useUi((s) => s.route);
  const ws = useWorkspace((s) => s.ws);
  const tab = WL.activeTab(ws);
  const runIds = tab ? WL.panesOf(tab.root).flatMap((p) => (p.runId && p.runId !== assistantRunId ? [p.runId] : [])) : [];
  const agentId = useDrafts((s) => (route.screen === "profiles" ? s.view["profiles.sel"] : null)) as string | null | undefined;
  const ptab = useDrafts((s) => (route.screen === "project" ? s.view[`project.${route.id}.tab`] : null));
  const file = useDrafts((s) => (route.screen === "project" && ptab === "files" ? s.view[`project.${route.id}.files.shown`] : null)) as { target: string; path: string } | null | undefined;
  const q = useQuery(
    ["tasks", "projects", "runs", "sessions", "profiles"],
    async (): Promise<CtxNames> => {
      const names: CtxNames = { runs: {} };
      if (route.screen === "task" && route.id) {
        const t = await call<any>("task_get", { id: route.id });
        names.task = { id: t.id, title: t.title ?? "", projectId: t.projectId ?? "", projectName: t.projectName ?? "" };
      }
      if (route.screen === "project" && route.id) {
        const p = await call<any>("project_get", { id: route.id });
        names.project = { id: p.id, name: p.displayName ?? "" };
      }
      if (agentId && agentId !== "new") {
        const a = (await call<any[]>("profile_list")).find((x) => x.id === agentId);
        if (a) names.agent = { id: a.id, name: a.name };
      }
      if (runIds.length) {
        for (const r of await call<any[]>("session_list", { filter: { runIds } })) {
          names.runs[r.runId] = { label: sessionLabel(r), taskId: r.taskId ?? null, taskTitle: r.taskTitle ?? null, projectId: r.projectId ?? null, projectName: r.projectName ?? null };
        }
      }
      return names;
    },
    [route.screen, route.id, agentId ?? "", runIds.join(",")],
  );
  const names = q.data ?? { runs: {} };
  // 読み直している間に、前の画面の対象を出さない
  const fresh: CtxNames = {
    runs: names.runs,
    task: names.task && route.id === names.task.id ? names.task : null,
    project: names.project && route.id === names.project.id ? names.project : null,
    agent: names.agent && names.agent.id === agentId ? names.agent : null,
    file: file ?? null,
  };
  return { screen: SCREEN_NAME[route.screen] ?? route.screen, targets: contextTargets(route, ws, fresh, assistantRunId) };
}

/** 入力欄の上の「対象」：名前を出し、押すと選び直せる。× で添えない */
function ContextChip({ screen, targets, current, onPick }: { screen: string; targets: CtxTarget[]; current: CtxTarget | null; onPick: (key: string) => void }) {
  const withContext = useAssistant((s) => s.withContext);
  const setWithContext = useAssistant((s) => s.setWithContext);
  if (!withContext) {
    return (
      <button className="ctx-add" title={tr("今見ている対象（差分・ファイル・タスクなど）を送信時に添えます", "Attaches what you're looking at (diff, file, task, etc.) when you send")} onClick={() => setWithContext(true)}>
        {tr("＋ 対象", "+ Context")}
      </button>
    );
  }
  const line = contextLine(screen, current?.parts ?? []);
  return (
    <div className="att-chip ctx-chip" title={tr(`送信時に先頭へ添えます：\n${line}`, `Added at the start when you send:\n${line}`)}>
      <span className="ctx-tag">{tr("対象", "Context")}</span>
      {targets.length > 1 ? (
        <select className="ctx-select" aria-label={tr("依頼の対象", "What the request is about")} value={current?.key ?? ""} onChange={(e) => onPick(e.target.value)}>
          {targets.map((t) => (
            <option key={t.key} value={t.key}>
              {t.chip}
            </option>
          ))}
        </select>
      ) : (
        <span className="att-name ellipsis">{current?.chip ?? screen}</span>
      )}
      <button className="iconbtn" aria-label={tr("対象を添えない", "Don't attach context")} title={tr("外す", "Remove")} onClick={() => setWithContext(false)}>
        ×
      </button>
    </div>
  );
}

/** 起動前の入力欄（DEC-20261129-prepare-diff-review）：最初の送信で起動する。依頼は起動時の引数で渡す */
function StartComposer({ top, prefix, resumable, onSend, onResume }: { top: React.ReactNode; prefix: string | null; resumable: boolean; onSend: (text: string, sent: string, resume: boolean) => Promise<void>; onResume: () => Promise<void> }) {
  const text = useAssistant((s) => s.startDraft);
  const setText = useAssistant((s) => s.setStartDraft);
  const pendingText = useAssistant((s) => s.pendingText);
  const clearPending = useAssistant((s) => s.clearPending);
  const wantFocus = useAssistant((s) => s.wantFocus);
  const focused = useAssistant((s) => s.focused);
  const ref = useRef<HTMLTextAreaElement>(null);
  const busy = useRef(false);
  // ほかの画面からの依頼（課題・覚えることなど）を入力欄に入れる。送信は人
  useEffect(() => {
    if (!pendingText) return;
    const st = useAssistant.getState();
    if (st.pendingText !== pendingText) return;
    setText(insertAsk(st.startDraft, pendingText));
    clearPending();
    ref.current?.focus();
  }, [pendingText]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!wantFocus) return;
    ref.current?.focus();
    focused();
  }, [wantFocus]); // eslint-disable-line react-hooks/exhaustive-deps
  const send = async (resume: boolean) => {
    const t = text.trim();
    if (!t || busy.current) return;
    busy.current = true;
    try {
      await onSend(t, withPrefix(prefix, t), resume);
    } finally {
      busy.current = false;
    }
  };
  return (
    <div className="composer-box">
      <div className="composer">
        <div className="composer-atts" aria-label={tr("送信時に添えるもの", "Attached to your message")}>
          {top}
        </div>
        <textarea
          ref={ref}
          rows={3}
          value={text}
          aria-label={tr("アシスタントへの依頼", "Request to the assistant")} title={tr("Enterで送信（Claude Code を起動し、CLIの利用枠を使います）", "Enter to send (starts Claude Code and uses the CLI's usage limits)")}
          placeholder={tr("頼むこと", "Request")}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (isImeComposing(e)) return;
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send(false);
            }
          }}
        />
        <div className="composer-bar">
          <span className="spacer" />
          <SendButton onClick={() => send(false)} disabled={!text.trim()} title={tr("送信（Enter。Claude Code を起動します）", "Send (Enter; starts Claude Code)")} busyLabel={tr("起動中", "Starting")} />
        </div>
      </div>
      {resumable && (
        <div className="row small">
          <button className="linklike" title={tr("前回の会話を開きます", "Opens the previous conversation")} onClick={() => void (text.trim() ? send(true) : onResume())}>
            {text.trim() ? tr("続きで送る", "Send as a follow-up") : tr("再開", "Resume")}
          </button>
        </div>
      )}
    </div>
  );
}

export function AssistantPanel() {
  const setOpen = useAssistant((s) => s.setOpen);
  const withContext = useAssistant((s) => s.withContext);
  const pendingText = useAssistant((s) => s.pendingText);
  const clearPending = useAssistant((s) => s.clearPending);
  const wantFocus = useAssistant((s) => s.wantFocus);
  const focused = useAssistant((s) => s.focused);
  const startSent = useAssistant((s) => s.startSent);
  const toast = useUi((s) => s.toast);
  const navigate = useUi((s) => s.navigate);
  useTick(5000);
  const st = useQuery(["assistant", "runs", "sessions", "settings", "profiles", "agents", "attention"], () => call<any>("assistant_state"), []);
  const att = useQuery(["attention", "runs"], () => call<any[]>("attention_list", { includeClosed: false }), []);
  const s = st.data;
  const run = s?.run ?? null;
  const live = !!run && LIVE.includes(run.processState);
  const ctx = useScreenContext(run?.runId ?? null);
  // 選び直した対象。見ているものが変わったら（既定の対象が変わったら）、選び直しは捨てる
  const [picked, setPicked] = useState<string | null>(null);
  const first = ctx.targets[0]?.key ?? null;
  useEffect(() => setPicked(null), [first]);
  const target = ctx.targets.find((t) => t.key === picked) ?? ctx.targets[0] ?? null;
  const prefix = withContext ? contextLine(ctx.screen, target?.parts ?? []) : null;
  const chip = <ContextChip screen={ctx.screen} targets={ctx.targets} current={target} onPick={setPicked} />;
  const [view, setView] = useState<"chat" | "term">("chat");
  const ws = useWorkspace((x) => x.ws);
  const shownInWorkspace = !!run && WL.allRunIds(ws).includes(run.runId);
  const approvals = (att.data ?? []).filter((a) => a.runId === run?.runId && (a.kind === "approval" || a.kind === "input"));
  const act = run ? effectiveActivity(run.processState, run.activityState) : null;
  // ヘッダーのペンギン（DEC-20261213-assistant-penguin）：動いている間だけ、この run の状態で動く。状態の決め方は左上のペンギンと同じ
  const penguin = live ? mascotState([{ adapter: "assistant", processState: run.processState, activityState: run.activityState, openApprovals: approvals.length }]).state : null;

  // 依頼が来たらチャットを見せる（入力欄に入る。DEC-20261129-ai-entry-and-library）
  useEffect(() => {
    if (pendingText) setView("chat");
  }, [pendingText]);

  const start = async (resume: boolean) => {
    try {
      await call("assistant_start", { request: { resume } });
      setView("chat");
      st.reload();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  // 最初の送信で起動する。渡せなかった依頼（再開・CLIが未対応など）は、会話の入力欄に入れて人が送る
  const startWith = async (text: string, sent: string, resume: boolean) => {
    const a = useAssistant.getState();
    try {
      const r = await call<any>("assistant_start", { request: { resume, prompt: sent } });
      a.setStartDraft("");
      if (r.promptSent) a.setStartSent({ runId: r.runId, text });
      else {
        a.ask(text);
        if (!resume) toast("info", tr(`依頼はまだ送っていません：${r.promptReason ?? "理由不明"}`, `The request hasn't been sent: ${r.promptReason ?? "unknown reason"}`));
      }
      setView("chat");
      st.reload();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  // 会話が始まらずに終了したら（フォルダの信頼を断ったなど）、依頼を入力欄へ戻す
  const runLive = startSent && run?.runId === startSent.runId ? live : null;
  useEffect(() => {
    if (!startSent || runLive !== false) return;
    const sent = startSent;
    useAssistant.getState().setStartSent(null);
    call<any>("conversation_read", { runId: sent.runId, knownRev: null })
      .then((c) => c.available && (c.items ?? []).some((x: any) => x.kind === "user"))
      .catch(() => false)
      .then((began) => {
        if (began) return;
        const a = useAssistant.getState();
        a.setStartDraft(insertAsk(a.startDraft, sent.text));
        toast("info", tr("会話が始まらなかったため、依頼を入力欄に戻しました", "The conversation didn't start, so your request was put back in the input"));
      });
  }, [startSent, runLive, toast]);
  const stop = async () => {
    if (!run || !(await askStop(run))) return;
    try {
      await call("session_stop", { runId: run.runId, mode: "graceful" });
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  return (
    <aside className="ast" aria-label={tr("アシスタント", "Assistant")}>
      <PanelResizer />
      <div className="ast-head">
        {penguin && <AssistantPenguin state={penguin} dot={1.5} label={null} />}
        <span className="ast-title">
          {tr(<>{s?.agent?.icon ? `${s.agent.icon} ` : ""}アシスタント</>, <>{s?.agent?.icon ? `${s.agent.icon} ` : ""}Assistant</>)}
        </span>
        {run && act && (
          <span className="ast-state" title={run.activityReason ?? ""}>
            <StatusDot tone={approvals.length ? "amber" : act.tone} /> {approvals.length ? tr("承認待ち", "Needs approval") : act.label}
          </span>
        )}
        <div className="spacer" />
        <button className="iconbtn" onClick={() => setOpen(false)} title={tr("アシスタントを隠す (⇧⌘I)", "Hide assistant (⇧⌘I)")} aria-label={tr("アシスタントを隠す", "Hide assistant")}>
          <Icon name="close" size={14} />
        </button>
      </div>
      <div className="ast-bar">
        <ModelPicker current={s?.model ?? ""} running={live ? (run?.modelLabel ?? null) : null} />
        {s?.agent && (
          <a
            href="#"
            className="ast-agent ellipsis"
            title={tr("エージェントの設定（役割の指示・追加の引数）を開く", "Open agent settings (role instructions, additional arguments)")}
            onClick={(e) => {
              e.preventDefault();
              navigate({ screen: "profiles" });
            }}
          >
            {s.agent.name}
          </a>
        )}
        <div className="spacer" />
        {live && (
          <>
            <div className="view-toggle" role="group" aria-label={tr("表示", "View")}>
              <button className={view === "chat" ? "on" : ""} aria-pressed={view === "chat"} onClick={() => setView("chat")} title={tr("チャット表示", "Chat view")} aria-label={tr("チャット", "Chat")}>
                <Icon name="chat" size={14} />
              </button>
              <button className={view === "term" ? "on" : ""} aria-pressed={view === "term"} onClick={() => setView("term")} title={tr("端末表示", "Terminal view")} aria-label={tr("端末", "Terminal")}>
                <Icon name="term" size={14} />
              </button>
            </div>
            <Button size="sm" variant="danger" onClick={stop} title={tr("停止（中断→猶予→終了）", "Stop (interrupt → grace period → terminate)")}>
              {tr("停止", "Stop")}
            </Button>
          </>
        )}
      </div>
      {s && !s.controlAvailable && (
        <div className="notice notice-amber small ast-notice">
          {tr("yoke を操作できません（制御ソケットなし）", "Can't operate yoke (no control socket)")}
        </div>
      )}
      {pendingText && (live || (s && !s.available)) && (
        // 入力欄がまだない間（起動前・最初の会話の前・ワークスペースで表示中）だけ残る。入力欄に入れたら消える
        <div className="notice small ast-notice">
          <div className="ast-pending">{pendingText}</div>
          <div className="row row-wrap" style={{ marginTop: 6 }}>
            <span className="grow" />
            <Button size="sm" icon="copy" onClick={() => void copyText(pendingText)} title={tr("コピー", "Copy")} />
            <Button size="sm" onClick={clearPending}>
              {tr("取消", "Discard")}
            </Button>
          </div>
        </div>
      )}
      <Proposals assistantRunId={run?.runId ?? null} />
      <div className="ast-body">
        {!s ? (
          <div className="ast-empty">
            <Spinner /> {tr("読み込み中", "Loading")}
          </div>
        ) : !live ? (
          <div className="ast-empty">
            {s.available ? (
              <>
                <div className="ast-hello">
                  <AssistantPenguin state="hello" dot={4} label={null} className="ast-hello-penguin" />
                  <div className="ast-hello-text">{tr("何をしましょうか？", "What can I help with?")}</div>
                </div>
                <StartComposer top={chip} prefix={prefix} resumable={!!s.resumeSessionId} onSend={startWith} onResume={() => start(true)} />
              </>
            ) : (
              <div className="notice notice-amber small">{s.reason}</div>
            )}
          </div>
        ) : view === "term" || shownInWorkspace ? (
          shownInWorkspace ? (
            <div className="ast-empty small muted">{tr("ワークスペースで表示中", "Shown in the workspace")}</div>
          ) : (
            <TerminalView runId={run.runId} live={live} autoFocus />
          )
        ) : (
          <ChatView
            key={run.runId}
            run={run}
            live={live}
            approvals={approvals}
            onTerminal={() => setView("term")}
            fallback={<TerminalView runId={run.runId} live={live} />}
            prefix={prefix}
            insert={pendingText}
            onInserted={clearPending}
            wantFocus={wantFocus}
            onFocused={focused}
            composerTop={chip}
          />
        )}
      </div>
    </aside>
  );
}

/** モデルの選択。次の起動から使う（稼働中のrunのモデルは変えない）。 */
function ModelPicker({ current, running }: { current: string; running: string | null }) {
  const toast = useUi((s) => s.toast);
  const known = current === "" || MODEL_ALIASES.includes(current);
  const [custom, setCustom] = useState(!known);
  const [text, setText] = useState(known ? "" : current);
  useEffect(() => {
    const k = current === "" || MODEL_ALIASES.includes(current);
    setCustom(!k);
    if (!k) setText(current);
  }, [current]);
  const save = async (m: string) => {
    if (!validModel(m)) {
      toast("error", tr("モデル名に使えない文字があります（例: sonnet、opus）", "The model name has invalid characters (e.g. sonnet, opus)"));
      return;
    }
    try {
      await call("settings_update", { patch: { assistantModel: m } });
      if (running !== null) toast("info", tr("モデルは次の起動から使います", "The model takes effect from the next launch"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const tip = tr(`次の起動で --model に渡します${running ? `（稼働中：${running}）` : ""}。「既定のモデル」はエージェントのモデル、なければ設定の既定`, `Passed to --model at the next launch${running ? ` (running: ${running})` : ""}. Default model means the agent's model, or the default in Settings`);
  return (
    <span className="ast-model" title={tip}>
      <select
        aria-label={tr("モデル", "Model")}
        value={custom ? "__custom__" : current}
        onChange={(e) => {
          const v = e.target.value;
          if (v === "__custom__") {
            setCustom(true);
            return;
          }
          setCustom(false);
          void save(v);
        }}
      >
        <option value="">{tr("既定のモデル", "Default model")}</option>
        {MODEL_ALIASES.map((m) => (
          <option key={m} value={m}>
            {m}
          </option>
        ))}
        <option value="__custom__">{tr("その他", "Other")}</option>
      </select>
      {custom && (
        <input
          className="ast-model-input"
          value={text}
          placeholder="claude-…"
          aria-label={tr("モデル名", "Model name")}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !isImeComposing(e)) void save(text.trim());
          }}
          onBlur={() => text.trim() !== current && void save(text.trim())}
        />
      )}
    </span>
  );
}

/** 変更案の一覧。確認待ちを先に、最近決まったものは畳んで出す。 */
function Proposals({ assistantRunId }: { assistantRunId: string | null }) {
  const q = useQuery(["proposals"], () => call<any[]>("proposal_list", { filter: { limit: 30 } }), []);
  const [showRecent, setShowRecent] = useState(false);
  const { pending, recent } = useMemo(() => splitProposals(q.data ?? [], 5), [q.data]);
  if (pending.length === 0 && recent.length === 0) return null;
  return (
    <div className="ast-props" aria-label={tr("変更案", "Proposals")}>
      {pending.map((p) => (
        <ProposalCard key={p.id} p={p} fromAssistant={!!assistantRunId && p.callerRunId === assistantRunId} onChanged={q.reload} />
      ))}
      {recent.length > 0 && (
        <button className="ast-recent-toggle" aria-expanded={showRecent} onClick={() => setShowRecent(!showRecent)}>
          {tr(<>{showRecent ? "▾" : "▸"} 最近 {recent.length}</>, <>{showRecent ? "▾" : "▸"} Recent {recent.length}</>)}
        </button>
      )}
      {showRecent && recent.map((p) => <ProposalCard key={p.id} p={p} fromAssistant={false} onChanged={q.reload} />)}
    </div>
  );
}

function ProposalCard({ p: listed, fromAssistant, onChanged }: { p: any; fromAssistant: boolean; onChanged: () => void }) {
  // 直した直後は、一覧の読み直しを待たずに新しい版を出す
  const [saved, setSaved] = useState<any | null>(null);
  const p = saved && saved.revision > listed.revision ? saved : listed;
  const { toast, navigate, requestLaunch, openNewWork } = useUi();
  const [rejecting, setRejecting] = useState(false);
  const [reason, setReason] = useState("");
  const [showObjective, setShowObjective] = useState(false);
  const reasonRef = useRef<HTMLInputElement>(null);
  const pv = p.preview ?? {};
  // メモリの案：人が直した内容と、持たせるエージェント（作業したエージェントを最初から選んでおく。DEC-20261129-memory-proposals）
  const [mem, setMem] = useState<MemoryValue>({ title: pv.title ?? "", body: pv.body ?? "", agentIds: pv.agent?.id ? [pv.agent.id] : [] });
  const st = PROPOSAL_STATUS[p.status] ?? { label: p.status, tone: "muted" };
  const pending = p.status === "pending";
  const res = p.result ?? null;
  useEffect(() => {
    if (rejecting) reasonRef.current?.focus();
  }, [rejecting]);

  // カードで直す（DEC-20261129-prepare-diff-review）：順番に保存し、確認していない注意が増えたら反映しない
  const latest = useRef(p);
  if (p.revision >= latest.current.revision) latest.current = p;
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const edit = useCallback(
    (patch: Record<string, unknown>): Promise<any> => {
      const next = queue.current.then(async () => {
        const r = await call<any>("proposal_edit", { id: latest.current.id, expectedRevision: latest.current.revision, patch });
        latest.current = r;
        setSaved(r);
        return r;
      });
      queue.current = next.catch(() => undefined);
      return next;
    },
    [],
  );
  const flush = useRef<() => Record<string, unknown>>(() => ({}));

  const applyEdited = async () => {
    const shown = p.preview;
    await queue.current;
    const patch = flush.current();
    if (Object.keys(patch).length) await edit(patch);
    const added = newNotes(shown, latest.current.preview);
    if (added.length) throw new Error(tr(`確認していない注意があります。内容を確かめてからもう一度押してください：${added.join(" / ")}`, `There are new warnings. Review them and press again: ${added.join(" / ")}`));
    return call<any>("proposal_apply", { id: p.id, expectedRevision: latest.current.revision });
  };
  const apply = async () => {
    try {
      const r =
        p.kind === "memory"
          ? await call<any>("proposal_apply_memory", { id: p.id, expectedRevision: p.revision, title: mem.title, body: mem.body, agentIds: mem.agentIds })
          : await applyEdited();
      const out = r.result ?? {};
      if (out.knowledgeId) {
        const names = (out.agents ?? []).map((a: any) => a.name).join(tr("、", ", "));
        toast("success", names ? tr(`覚えました（${names} に次の起動から渡します）`, `Saved to memory (passed to ${names} from the next launch)`) : tr("覚えました（どのエージェントにも渡していません）", "Saved to memory (not passed to any agent)"));
        (out.warnings ?? []).forEach((w: string) => toast("error", w));
        return;
      }
      if (out.runId) {
        toast("success", tr(`${latest.current.title}：起動しました`, `${latest.current.title}: launched`));
        if (out.showChanges) showRunWithChanges(out.runId, out.showChanges);
      } else if ((out.launchBlockers ?? []).length > 0) {
        // 作業フォルダとタスクは作った。起動は起動ダイアログで確かめてもらう（「新しい作業」と同じ）
        toast("info", tr(`起動内容を確認してください：${out.launchBlockers[0]}`, `Review the launch details: ${out.launchBlockers[0]}`));
        requestLaunch(out.taskId, out.unitId ?? undefined, out.workspace ? { profileId: out.agentId ?? null, workspace: launchPlace(out.workspace), by: tr("変更案", "Proposal") } : undefined);
        navigate({ screen: "task", id: out.taskId });
      } else {
        toast("success", tr(`${p.title}：反映しました`, `${p.title}: applied`));
      }
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      onChanged();
    }
  };
  const reject = async () => {
    try {
      await call("proposal_reject", { id: p.id, reason: reason.trim() || null });
      setRejecting(false);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      onChanged();
    }
  };
  const handoff = async () => {
    try {
      await queue.current;
      const unsaved = flush.current();
      await call("proposal_handoff", { id: p.id });
      const pl = { ...p.payload, ...unsaved };
      const repos: string[] = (pv.repos ?? []).map((r: any) => r.repo).filter(Boolean);
      openNewWork(pl.projectId ?? null, {
        repos: repos.length ? repos : (pl.repos ?? []),
        title: pl.title ?? pv.title ?? "",
        objective: pl.objective ?? pv.objective ?? "",
        branch: pl.branch ?? "",
        base: pl.base ?? "",
        issues: pl.issues ?? [],
      });
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      onChanged();
    }
  };

  const agent = pv.agent;
  // 起動しない案ではエージェントの権限は関係ない。注意の一覧と重なるものは一覧から外す（DEC-20261129-confirm-agent-rule-changes）
  const permission: PermissionNote[] = p.kind === "launch" || (p.kind === "work" && pv.launch) ? (agent?.permissionNotes ?? []) : [];
  const warnings: string[] = [...(pv.warnings ?? []), ...(pv.launchWarnings ?? [])].filter((w) => !permission.some((n) => n.message === w));
  return (
    <div className={`ast-card ${pending ? "pending" : ""}`}>
      <div className="ast-card-head">
        <Pill tone={st.tone}>{st.label}</Pill>
        <span className="ast-card-title" title={p.title}>
          {p.title}
        </span>
      </div>
      <div className="ast-card-meta dim small">
        {tr(<>{p.callerKind === "run" ? (fromAssistant ? "アシスタント" : (p.callerLabel ?? "セッション")) : "yoke-cli（人）"}・{fmtRelative(p.createdAt)}</>, <>{p.callerKind === "run" ? (fromAssistant ? "Assistant" : (p.callerLabel ?? "session")) : "yoke-cli (person)"} · {fmtRelative(p.createdAt)}</>)}
      </div>
      {p.payload?.reason && <div className="ast-card-reason small">{p.payload.reason}</div>}
      {pending && p.kind === "memory" && <MemoryForm pv={pv} value={mem} onChange={setMem} />}
      {pending && p.kind !== "memory" && (
        <dl className="ast-kv small">
          {p.kind === "work" && pv.at ? (
            <>
              <dt>{tr("プロジェクト", "Project")}</dt>
              <dd>{pv.project?.name}</dd>
              <dt>{tr("場所", "Location")}</dt>
              <dd className="ellipsis" title={pv.at.cwdDisplay}>
                {pv.at.label}
              </dd>
            </>
          ) : p.kind === "work" ? (
            <>
              <dt>{tr("プロジェクト", "Project")}</dt>
              <dd>{pv.project?.name}</dd>
              <dt>{tr("リポジトリ", "Repository")}</dt>
              <dd>
                {(pv.repos ?? []).map((r: any) => (
                  <div key={r.repo} title={r.modeLabel ?? ""}>
                    {r.repo} <Branch>{r.branch ?? pv.branch}</Branch> <span className="dim">{r.modeLabel}</span>
                  </div>
                ))}
              </dd>
              <dt>{tr("作業フォルダ", "Working folder")}</dt>
              <dd className="ellipsis" title={pv.displayPath}>
                {pv.sharedUnit ? pv.sharedUnit.slug : pv.displayPath}
              </dd>
              {(pv.issues ?? []).length > 0 && (
                <>
                  <dt>{tr("課題", "Issues")}</dt>
                  <dd>{pv.issues.join(tr("、", ", "))}</dd>
                </>
              )}
            </>
          ) : (
            <>
              <dt>{tr("タスク", "Task")}</dt>
              <dd>
                {pv.task?.title} <span className="dim">{pv.task?.projectName}</span>
              </dd>
              <dt>{tr("作業フォルダ", "Working folder")}</dt>
              <dd className="ellipsis" title={pv.cwdDisplay}>
                {pv.cwdDisplay}
              </dd>
            </>
          )}
          {p.kind === "launch" && pv.task?.objective && (
            <>
              <dt>{tr("頼むこと", "Request")}</dt>
              <dd>
                <button className="linklike" onClick={() => setShowObjective(!showObjective)}>
                  {showObjective ? tr("隠す", "Hide") : tr("表示", "Show")}
                </button>
                {showObjective && <pre className="ast-objective">{pv.task.objective}</pre>}
              </dd>
            </>
          )}
        </dl>
      )}
      {pending && <PermissionNotes notes={permission} />}
      {pending && warnings.length > 0 && (
        <ul className="ast-warn small">
          {warnings.map((w) => (
            <li key={w}>
              <Icon name="alert" size={12} /> {w}
            </li>
          ))}
        </ul>
      )}
      {pending && (p.kind === "work" || p.kind === "launch") && <ProposalForm p={p} edit={edit} flush={flush} />}
      {pending && pv.usesCliQuota && <Pill tone="amber" title={tr("反映するとセッションを起動します", "Applying this launches a session")}>{tr("利用枠を使用", "Uses usage limits")}</Pill>}
      {!pending && p.message && <div className="small muted">{p.message}</div>}
      {!pending && res && (
        <div className="row row-wrap small">
          {res.runId && (
            <Button size="sm" onClick={() => navigate({ screen: "session", id: res.runId })}>
              {tr("セッション", "Session")}
            </Button>
          )}
          {res.knowledgeId && (
            <Button
              size="sm"
              onClick={() => {
                useDrafts.getState().setView("knowledge.memory.sel", res.knowledgeId);
                navigate({ screen: "knowledge", id: "memory" });
              }}
            >
              {tr("メモリ", "Memory")}
            </Button>
          )}
          {res.taskId && (
            <Button size="sm" onClick={() => navigate({ screen: "task", id: res.taskId })}>
              {tr("タスク", "Task")}
            </Button>
          )}
        </div>
      )}
      {pending &&
        (rejecting ? (
          <div className="row ast-reject">
            <input
              ref={reasonRef}
              className="grow"
              value={reason}
              maxLength={500}
              placeholder={tr("理由", "Reason")}
              aria-label={tr("却下の理由", "Reason for rejecting")}
              onChange={(e) => setReason(e.target.value)}
              onKeyDown={(e) => {
                if (isImeComposing(e)) return;
                if (e.key === "Enter") void reject();
                if (e.key === "Escape") setRejecting(false);
              }}
            />
            <Button size="sm" onClick={reject}>
              {tr("却下", "Reject")}
            </Button>
            <Button size="sm" onClick={() => setRejecting(false)}>
              {tr("戻る", "Back")}
            </Button>
          </div>
        ) : (
          <div className="row ast-actions">
            <Button size="sm" onClick={() => setRejecting(true)}>
              {tr("却下", "Reject")}
            </Button>
            {p.kind === "work" && !pv.at && (
              <Button size="sm" onClick={handoff} title={tr("「新しい作業」に値を入れて開きます（そこで直してから作成）", "Opens New work with these values (edit there, then create)")}>
                {tr("編集", "Edit")}
              </Button>
            )}
            <div className="spacer" />
            <Button size="sm" variant="primary" onClick={apply} busyLabel={tr("反映中…", "Applying…")}>
              {applyLabel(p)}
            </Button>
          </div>
        ))}
    </div>
  );
}

/** 作業・起動の案をその場で直す（DEC-20261129-prepare-diff-review）。選択はすぐ、文字は欄を離れたとき（と反映の前）に保存して計画を作り直す */
function ProposalForm({ p, edit, flush }: { p: any; edit: (patch: Record<string, unknown>) => Promise<any>; flush: React.RefObject<() => Record<string, unknown>> }) {
  const toast = useUi((s) => s.toast);
  const agents = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const pl = p.payload ?? {};
  const pv = p.preview ?? {};
  const work = p.kind === "work";
  const [title, setTitle] = useState<string>(pl.title ?? "");
  const [objective, setObjective] = useState<string>(pl.objective ?? "");
  const [busy, setBusy] = useState(false);
  const dirty = (): Record<string, unknown> => (work ? { ...(title.trim() !== (pl.title ?? "") ? { title } : {}), ...(objective.trim() !== (pl.objective ?? "") ? { objective } : {}) } : {});
  flush.current = dirty;
  // パネルを隠しても、書きかけを捨てない（確認済みの案への保存は断られるだけ）
  useEffect(
    () => () => {
      const d = flush.current();
      if (Object.keys(d).length) edit(d).catch(() => undefined);
    },
    [edit, flush],
  );
  const save = async (patch: Record<string, unknown>) => {
    if (Object.keys(patch).length === 0) return;
    setBusy(true);
    try {
      await edit(patch);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const launch = !work || !!pv.launch;
  const agentId: string = pl.agent && pv.agent ? pv.agent.id : "";
  const fallback = pl.agent ? tr("プロジェクトの既定", "Project default") : tr(`プロジェクトの既定（${pv.agent?.name ?? "なし"}）`, `Project default (${pv.agent?.name ?? "none"})`);
  return (
    <div className="ast-memory small">
      {work && <input value={title} maxLength={200} aria-label={tr("タスク名", "Task name")} onChange={(e) => setTitle(e.target.value)} onBlur={() => void save(dirty())} />}
      {work && <textarea rows={3} value={objective} aria-label={tr("頼むこと", "Request")} placeholder={tr("頼むこと", "Request")} onChange={(e) => setObjective(e.target.value)} onBlur={() => void save(dirty())} />}
      <div className="row row-wrap">
        <select aria-label={tr("エージェント", "Agent")} value={agentId} disabled={!launch} onChange={(e) => void save({ agent: e.target.value || null })}>
          <option value="">{fallback}</option>
          {(agents.data ?? [])
            .filter((a) => !a.archivedAt || a.id === agentId)
            .map((a) => (
              <option key={a.id} value={a.id}>
                {a.config?.icon ? `${a.config.icon} ` : ""}
                {a.name}
              </option>
            ))}
        </select>
        {busy && <Spinner />}
      </div>
      <div className="row row-wrap">
      {work ? (
        <label className="toggle">
          <input type="checkbox" checked={launch} onChange={(e) => void save({ launch: e.target.checked })} /> {tr("起動", "Launch")}
        </label>
      ) : (
        pv.task?.objective && (
          <label className="toggle">
            <input type="checkbox" checked={!!pl.prompt} onChange={(e) => void save({ prompt: e.target.checked })} /> {tr("頼むことを送る", "Send the request")}
          </label>
        )
      )}
      {work && launch && pv.hasChanges && (
        <label className="toggle">
          <input type="checkbox" checked={!!pv.showChanges} onChange={(e) => void save({ showChanges: e.target.checked })} /> {tr("差分を並べる", "Show diff alongside")}
        </label>
      )}
      </div>
    </div>
  );
}

interface MemoryValue {
  title: string;
  body: string;
  agentIds: string[];
}

/** メモリの案（DEC-20261129-memory-proposals）：題名・本文を直し、持たせるエージェントを選ぶ。選ばなければ保存だけ */
function MemoryForm({ pv, value, onChange }: { pv: any; value: MemoryValue; onChange: (v: MemoryValue) => void }) {
  const agents = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const toggle = (id: string, on: boolean) => onChange({ ...value, agentIds: on ? [...value.agentIds, id] : value.agentIds.filter((x) => x !== id) });
  return (
    <div className="ast-memory small">
      <div className="dim">{pv.project?.name}</div>
      <input value={value.title} maxLength={200} aria-label={tr("メモリの題名", "Memory title")} onChange={(e) => onChange({ ...value, title: e.target.value })} />
      <textarea rows={5} value={value.body} maxLength={4000} aria-label={tr("メモリの本文", "Memory body")} onChange={(e) => onChange({ ...value, body: e.target.value })} />
      <div className="dim" title={tr("起動のたびに全文を渡します。選ばなければ保存だけです（あとからエージェント画面で紐づけられます）", "The full text is passed at every launch. If none are selected, it's only saved (you can link it later on the Agents screen)")}>
        {tr("エージェント", "Agents")}
      </div>
      {agents.data?.length === 0 && <div className="dim">—</div>}
      {(agents.data ?? []).map((a) => (
        <label key={a.id} className="toggle">
          <input type="checkbox" checked={value.agentIds.includes(a.id)} onChange={(e) => toggle(a.id, e.target.checked)} /> {a.config?.icon ? `${a.config.icon} ` : ""}
          {a.name}
          {a.id === pv.agent?.id && <Pill title={tr("この作業をしたエージェント", "The agent that did this work")}>{tr("担当", "Worked on this")}</Pill>}
        </label>
      ))}
    </div>
  );
}

/** パネルの左端：ドラッグで幅を変える（ダブルクリックで元の幅）。 */
function PanelResizer() {
  const width = useAssistant((s) => s.width);
  const setWidth = useAssistant((s) => s.setWidth);
  const ref = useRef<HTMLDivElement>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    const el = ref.current;
    const panel = el?.parentElement;
    const app = panel?.parentElement;
    if (!el || !panel || !app || e.button !== 0) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const startCss = useAssistant.getState().width;
    const rect = panel.getBoundingClientRect().width;
    const ratio = rect > 0 ? startCss / rect : 1;
    const startX = e.clientX;
    let last = startCss;
    document.body.classList.add("resizing-col");
    const move = (ev: PointerEvent) => {
      last = Math.round(Math.min(720, Math.max(300, startCss - (ev.clientX - startX) * ratio)));
      app.style.setProperty("--ast-w", `${last}px`);
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      document.body.classList.remove("resizing-col");
      setWidth(last);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };
  return (
    <div
      ref={ref}
      className="ast-resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label={tr("アシスタントの幅", "Assistant width")}
      aria-valuenow={width}
      tabIndex={0}
      title={tr("ドラッグで幅を変更（ダブルクリックで元の幅）", "Drag to resize (double-click to reset)")}
      onPointerDown={onPointerDown}
      onDoubleClick={() => setWidth(ASSISTANT_DEFAULT)}
      onKeyDown={(e) => {
        const next = e.key === "ArrowLeft" ? width + 16 : e.key === "ArrowRight" ? width - 16 : e.key === "Home" ? ASSISTANT_DEFAULT : null;
        if (next === null) return;
        e.preventDefault();
        e.stopPropagation();
        setWidth(next);
      }}
    />
  );
}
