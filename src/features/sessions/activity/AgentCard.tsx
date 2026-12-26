// チャットに出すサブエージェント・スキル・バックグラウンドの作業（DEC-20261210-show-subagents-and-background）。
// サブエージェントの会話は、開いたときだけ conversation_agent_read で読む（会話ログはDBに保存しない）。
// 本文・出力は信頼しない表示データ：MarkdownはHTMLを解釈しない。
import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { CopyButton, Markdown, Spinner } from "../../../shared/ui";
import { useUi } from "../../../app/navigation/store";
import { useDrafts } from "../../../shared/drafts";
import { useTick } from "../../../shared/api/useQuery";
import { fmtTokens } from "../../../shared/format";
import { plural, tr } from "../../../shared/i18n";
import { NowLine } from "./NowLine";
import { fmtSeconds } from "./activityView";
import { elapsedSec } from "./now";
import { bgBadgeLabel, fmtMs, shortModel, skillParts, workStateLabel, type AgentList, type AgentRow, type BgRow, type WorkState } from "./agentsView";

/** チャットの中で共有するもの：サブエージェントの一覧・入れ子の会話の描き方・項目へ移る操作 */
export interface AgentsShared {
  runId: string;
  live: boolean;
  byCall: Map<string, AgentRow>;
  /** サブエージェントの会話の項目を描く（チャットの項目と同じ描き方） */
  renderItems: (items: any[]) => ReactNode;
  /** 会話の項目へ移り、開く */
  focusItem: (itemId: string) => void;
}

export const AgentsContext = createContext<AgentsShared | null>(null);

/**
 * サブエージェントの一覧（conversation_agents）。呼出のある会話だけ読む。
 * 会話ログの版が進んだとき、動いているものがあれば2秒ごとに読み直す（サブエージェントの会話ログはメインの版を進めない）。
 */
export function useAgentList(runId: string, needed: boolean, rev: number | null, live: boolean): AgentList | null {
  const [list, setList] = useState<AgentList | null>(null);
  const running = !!list && (list.agents.some((a) => a.state === "running") || list.background.some((b) => b.state === "running"));
  useEffect(() => {
    if (!needed) {
      setList(null);
      return;
    }
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = async () => {
      try {
        const v = await call<AgentList>("conversation_agents", { runId });
        if (!stopped) setList(v);
      } catch {
        // 読めないときは前の値のまま（次の回に任せる）
      }
      if (!stopped && live && running) timer = setTimeout(tick, 2000);
    };
    void tick();
    return () => {
      stopped = true;
      if (timer) clearTimeout(timer);
    };
  }, [runId, needed, rev, live, running]);
  return list;
}

function StateMark({ state }: { state: WorkState }) {
  const s = workStateLabel(state);
  return (
    <span className={`tool-mark agent-mark-${state}`} aria-label={s.label} title={s.label}>
      {state === "running" ? <Spinner /> : s.mark}
    </span>
  );
}

/** 経過時間（動いている間は毎秒） */
function Elapsed({ since, until }: { since: string | null; until?: string | null }) {
  useTick(until ? 60_000 : 1000);
  if (!since) return null;
  const end = until ? Date.parse(until) : Date.now();
  const sec = elapsedSec(since, Number.isNaN(end) ? Date.now() : end);
  if (sec === null) return null;
  return <span className="agent-meta">{fmtSeconds(sec)}</span>;
}

interface ToolLike {
  callId: string;
  name: string;
  title: string;
  input: string | null;
  output: string | null;
  isError: boolean;
  done: boolean;
  doneTs?: string | null;
  agent?: { agentId: string | null; agentType: string | null; model: string | null; durationMs: number | null; totalTokens: number | null; toolUses: number | null } | null;
  background?: { taskId: string | null; status: string | null; summary: string | null; endedTs: string | null } | null;
}

/** サブエージェントの呼出のカード。開くと依頼・結果、さらに「会話を見る」で中の会話を入れ子で出す */
export function AgentCard({ id, t, ts, pending, reveal }: { id: string; t: ToolLike; ts: string | null; pending: boolean; reveal: number }) {
  const shared = useContext(AgentsContext);
  const row = shared?.byCall.get(t.callId) ?? null;
  const [open, setOpen] = useState(false);
  const [showLog, setShowLog] = useState(false);
  useLayoutEffect(() => {
    if (reveal) setOpen(true);
  }, [reveal]);
  // 一覧がまだ読めていない間は、会話ログの記録から決める
  const state: WorkState = row?.state ?? (!t.done ? "running" : t.isError ? "failed" : t.background && !t.background.status ? "running" : "done");
  const st = workStateLabel(state);
  const type = row?.agentType ?? t.agent?.agentType ?? null;
  const model = shortModel(row?.model ?? t.agent?.model);
  const bg = row?.background ?? !!t.background;
  const tools = row?.toolUses ?? t.agent?.toolUses ?? null;
  const duration = t.agent?.durationMs ?? null;
  return (
    <div className={`tool agent-card agent-${state}${pending ? " tool-pending" : ""}`} data-find-id={id}>
      <button className="tool-head" onClick={() => setOpen(!open)} aria-expanded={open}>
        <StateMark state={state} />
        <span className="agent-chip" title={tr("サブエージェント（別のコンテキストで動くエージェント）", "Subagent (an agent that runs in its own context)")}>
          {type ?? tr("サブエージェント", "Subagent")}
        </span>
        <span className="tool-title ellipsis" title={t.title}>
          {t.title}
        </span>
        {bg && (
          <span className={`agent-bg${state === "running" ? " agent-bg-live" : ""}`} title={tr("バックグラウンドで動かしています。メインの応答が終わっても動き続けます", "Runs in the background. It keeps running after the main response ends")}>
            {bgBadgeLabel(state)}
          </span>
        )}
        {model && <span className="agent-meta">{model}</span>}
        {tools != null && <span className="agent-meta">{tr(`ツール${tools}回`, plural(tools, "tool"))}</span>}
        {row?.ctxTokens != null && (
          <span className="agent-meta" title={tr("このサブエージェントのコンテキストの量（メインの会話には足しません）", "This subagent's context size (not added to the main conversation)")}>
            ctx {fmtTokens(row.ctxTokens)}
          </span>
        )}
        {state === "running" ? <Elapsed since={row?.startedAt ?? ts} /> : duration != null ? <span className="agent-meta">{fmtMs(duration)}</span> : <Elapsed since={row?.startedAt ?? ts} until={row?.endedAt ?? t.doneTs ?? null} />}
        <span className="tool-caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
      </button>
      {state === "running" && row?.step && (
        <div className="agent-now">
          <NowLine step={row.step} />
        </div>
      )}
      {pending && <div className="tool-wait">{tr("承認待ち", "Needs approval")}</div>}
      {open && (
        <div className="tool-body">
          <div className="agent-facts small dim">
            {st.label}
            {t.agent?.totalTokens != null && tr(` · 使ったトークン ${fmtTokens(t.agent.totalTokens)}`, ` · ${fmtTokens(t.agent.totalTokens)} tokens used`)}
            {t.background?.summary && ` · ${t.background.summary}`}
          </div>
          {t.input && (
            <div className="code-wrap">
              <div className="agent-label">{tr("依頼", "Request")}</div>
              <pre className="tool-io">{t.input}</pre>
              <CopyButton text={() => t.input ?? ""} label={tr("依頼をコピー", "Copy request")} />
            </div>
          )}
          {t.output && !t.background && (
            <div className="agent-result">
              <div className="agent-label">{tr("結果", "Result")}</div>
              <Markdown text={t.output} sourceLines={0} />
            </div>
          )}
          {row?.hasLog ? (
            <button className="linklike agent-log-toggle" onClick={() => setShowLog(!showLog)} aria-expanded={showLog}>
              {showLog ? tr("サブエージェントの会話を閉じる", "Hide the subagent's conversation") : tr("サブエージェントの会話を見る", "Show the subagent's conversation")}
            </button>
          ) : (
            row && <div className="small dim">{tr("サブエージェントの会話ログはありません（この版のCLIは書かないか、まだ作られていません）", "No subagent conversation log (this CLI version doesn't write one, or it isn't created yet)")}</div>
          )}
          {showLog && row?.agentId && shared && <AgentLog runId={shared.runId} agentId={row.agentId} running={state === "running"} render={shared.renderItems} />}
        </div>
      )}
    </div>
  );
}

/** サブエージェントの会話（入れ子）。動いている間は読み直す */
function AgentLog({ runId, agentId, running, render }: { runId: string; agentId: string; running: boolean; render: (items: any[]) => ReactNode }) {
  const [data, setData] = useState<any | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const rev = useRef<number | null>(null);
  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    rev.current = null;
    const tick = async () => {
      try {
        const d = await call<any>("conversation_agent_read", { runId, agentId, knownRev: rev.current });
        if (stopped) return;
        setErr(null);
        if (!d.unchanged) {
          setData(d);
          rev.current = d.available ? d.rev : null;
        }
      } catch (e) {
        if (!stopped) setErr(errorMessage(e));
      }
      if (!stopped && running) timer = setTimeout(tick, 1500);
    };
    void tick();
    return () => {
      stopped = true;
      if (timer) clearTimeout(timer);
    };
  }, [runId, agentId, running]);
  if (err) return <div className="chat-note chat-err">{err}</div>;
  if (!data) {
    return (
      <div className="chat-note">
        <Spinner /> {tr("読み込み中", "Loading")}
      </div>
    );
  }
  if (!data.available) return <div className="chat-note">{data.reason}</div>;
  return (
    <div className="agent-log" aria-label={tr("サブエージェントの会話", "Subagent conversation")}>
      {(data.olderSkipped || data.omitted > 0) && <div className="chat-sys">{tr("-- 省略 --", "-- omitted --")}</div>}
      {render(data.items ?? [])}
    </div>
  );
}

/** スキルを、スキル画面の検索に入れて開く */
export function openSkill(name: string) {
  const { skill } = skillParts(name);
  useDrafts.getState().setView("skills.q", skill);
  useDrafts.getState().setView("skills.sel", null);
  useUi.getState().navigate({ screen: "skills" });
}

/** スキルの呼出のカード：名前・出どころ・引数。名前を押すとスキル画面で探す */
export function SkillCard({ id, t, pending }: { id: string; t: ToolLike; pending: boolean }) {
  const { plugin, skill } = skillParts(t.title);
  const state = !t.done ? (pending ? "pending" : "running") : t.isError ? "error" : "ok";
  const mark = { ok: "✓", error: "✗", running: "…", pending: "!" }[state];
  return (
    <div className={`tool tool-${state} skill-card`} data-find-id={id}>
      <div className="tool-head skill-head">
        <span className="tool-mark" aria-hidden="true">
          {mark}
        </span>
        <span className="skill-chip">{tr("スキル", "Skill")}</span>
        <button className="linklike skill-name" onClick={() => openSkill(t.title)} title={tr("スキル画面で探す", "Find it on the Skills screen")}>
          {skill || "—"}
        </button>
        {plugin && <span className="agent-meta" title={tr("プラグインのスキル", "A plugin's skill")}>{plugin}</span>}
        {t.input && (
          <span className="tool-title ellipsis mono" title={t.input}>
            {t.input}
          </span>
        )}
      </div>
      {pending && <div className="tool-wait">{tr("承認待ち", "Needs approval")}</div>}
      {t.isError && t.output && <pre className="tool-io tool-out tool-out-err">{t.output}</pre>}
    </div>
  );
}

/** スラッシュコマンド・スキルを利用者が呼んだ行（`/名前 引数`）。kind はスラッシュの候補の出どころ（分かれば） */
export function CmdLine({ id, cmd, text, kind }: { id: string; cmd: string; text: string; kind: "skill" | "command" | null }) {
  const args = text.startsWith(cmd) ? text.slice(cmd.length).trim() : "";
  return (
    <div className="chat-cmd" data-find-id={id}>
      <span className={kind === "skill" ? "skill-chip" : "cmd-chip"}>{kind === "skill" ? tr("スキル", "Skill") : tr("コマンド", "Command")}</span>
      {kind === "skill" ? (
        <button className="linklike skill-name" onClick={() => openSkill(cmd)} title={tr("スキル画面で探す", "Find it on the Skills screen")}>
          {cmd}
        </button>
      ) : (
        <span className="mono">{cmd}</span>
      )}
      {args && <span className="ellipsis dim mono">{args}</span>}
    </div>
  );
}

/**
 * いま動いているもの（入力欄の上）：メインの今していることと、動いているサブエージェント・バックグラウンドの作業。
 * 応答が終わってもバックグラウンドで動いているものがあれば出し、「応答の終わり」と「作業の終わり」を分けて見せる。
 * 行は帯の下に並ぶもの自体がメイン以外の作業なので、行ごとの「バックグラウンド」の印は付けない（DEC-20261212-background-work-wording）。
 */
export function AgentTray({ working, main, agents, background, onFocus }: { working: boolean; main: ReactNode; agents: AgentRow[]; background: BgRow[]; onFocus: (itemId: string) => void }) {
  const n = agents.length + background.length;
  if (!working && n === 0) return null;
  return (
    <div className="chat-working agent-tray" aria-live="polite">
      {working ? (
        <div className="agent-tray-main">
          <Spinner /> {main}
        </div>
      ) : (
        <div className="agent-tray-main dim">{tr(`応答は完了・バックグラウンドで${n}件実行中`, `Response done · ${plural(n, "task")} running in the background`)}</div>
      )}
      {agents.map((a) => (
        <button key={a.toolUseId} className="agent-tray-row" style={{ paddingLeft: `${a.depth * 14}px` }} onClick={() => onFocus(a.itemId)} title={tr("会話のこの呼出へ移る", "Go to this call in the conversation")}>
          <span className="agent-tray-arrow" aria-hidden="true">
            ↳
          </span>
          <span className="agent-chip">{a.agentType ?? tr("サブエージェント", "Subagent")}</span>
          <span className="ellipsis agent-tray-desc">{a.description}</span>
          {a.step ? <NowLine step={a.step} /> : <Elapsed since={a.startedAt} />}
        </button>
      ))}
      {background.map((b) => (
        <button key={b.toolUseId} className="agent-tray-row" style={{ paddingLeft: "14px" }} onClick={() => onFocus(b.itemId)} title={tr("会話のこの呼出へ移る", "Go to this call in the conversation")}>
          <span className="agent-tray-arrow" aria-hidden="true">
            ↳
          </span>
          <span className="tool-name">{b.name}</span>
          <span className="ellipsis agent-tray-desc mono">{b.title}</span>
          <Elapsed since={b.startedAt} />
        </button>
      ))}
    </div>
  );
}
