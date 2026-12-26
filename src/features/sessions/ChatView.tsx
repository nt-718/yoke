// 会話表示（DEC-20261126-chat-view）：CLIの会話ログを、Cursor・Codexデスクトップのようなチャット形式で表示する。
// CLIは裏のPTYで動き続ける。入力は端末へ貼り付けてEnterを送る。承認・質問にはここで答えられる（DEC-20261130-chat-approvals-questions）。初回の確認などCLI固有の画面は端末表示で行う。
// 本文・出力は信頼しない表示データ：MarkdownはHTMLを解釈せず、リンクはhttp(s)だけを外部ブラウザで開く。
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { call, errorMessage, onDomainChanged } from "../../shared/ipc";
import { insertAsk } from "../assistant/context";
import { useUi } from "../../shared/store";
import { Button, ComposerAddButton, CopyButton, Icon, Markdown, Modal, SendButton, Spinner, StopButton, type CodeLink } from "../../shared/ui";
import { useFileLink } from "./fileLink";
import { applyCompletion, enterAction, rankCommands, slashQuery, type SlashCommand, type SlashList } from "./slash";
import { applyMention, mentionQuery, rankSubagents, type Subagent, type SubagentList } from "./mention";
import { foldedText } from "../../shared/mdFold";
import { bytesToBase64, canSend, formatSize, IMAGES_PER_MESSAGE, kindLabel, splitAttachmentMentions, splitFiles, withPrefix, type Attachment } from "./attachments";
import { plural, tr } from "../../shared/i18n";
import { SessionControls } from "./SessionControls";
import { acceptsSuggestion, visibleSuggestion, type Suggestion } from "./suggest";
import { activeRecall, addSent, promptHistory, recallDirection, stepRecall, type Recall, type SentPrompt } from "./promptHistory";
import { ApprovalCard } from "./ApprovalCard";
import type { PendingApproval } from "./approval";
import { ChatFind } from "../find/ChatFind";
import { useNow } from "./now";
import { NowLine } from "./NowLine";
import { useFind, useFindSurface } from "../find/store";
import { hiddenTextOf } from "./chatFindText";
import { foldLongText } from "./longText";
import { collapsedText, groupHeadline, groupItems, summarize, toolHeadline, type ChatEntry } from "./toolGroups";
import { fmtTime } from "../../shared/format";
import { cmtAttrs } from "../comments/dom";
import { CommentChips, useCommentable, useCommentPaint } from "../comments/Comments";
import { runBox, useBoxComments, useComments } from "../comments/store";
import { buildCommentMessage } from "../comments/model";
import { AgentCard, AgentsContext, AgentTray, CmdLine, SkillCard, useAgentList, type AgentsShared } from "./AgentCard";
import { bgBadgeLabel, bgStateOf, heavyLevel, turnGrowth, type AgentCall, type AgentRow, type Background, type CtxPoint, type Growth } from "./agentsView";
import { CtxMeter } from "../context/CtxMeter";
import type { RunFeatures } from "./runFeatures";
import { effectiveGauge, lastCtxTokens, type ConvCtx, type CtxGauge } from "../context/gauge";
import { useQuery } from "../../shared/useQuery";
import { fmtTokens } from "../../shared/format";
import { bookmarkLabel, byItem, toggleBookmark, useBookmarkJump, useBookmarks, type Bookmark } from "./bookmarks";

interface DiffLine {
  tag: string;
  text: string;
  oldNo: number | null;
  newNo: number | null;
}
interface ToolCall {
  callId: string;
  name: string;
  title: string;
  /** 呼出に添えた目的の1行（Bash の description。DEC-20261215-group-tool-calls） */
  description?: string | null;
  /** Bash 以外の「何をしたか」の1文（DEC-20261218-tool-card-headings） */
  action?: string | null;
  input: string | null;
  output: string | null;
  isError: boolean;
  done: boolean;
  doneTs?: string | null;
  path: string | null;
  diff: DiffLine[] | null;
  additions: number;
  deletions: number;
  /** 結果の量の概算トークン（DEC-20261210-context-size-breakdown） */
  outTokens?: number;
  /** サブエージェントの呼出（DEC-20261210-show-subagents-and-background） */
  agent?: AgentCall;
  /** 裏で動かした作業（DEC-20261210-show-subagents-and-background） */
  background?: Background;
}
interface ImageRef {
  index: number;
  mediaType: string | null;
  stored: boolean;
}
interface Item {
  id: string;
  kind: "user" | "assistant" | "thinking" | "tool" | "system";
  ts: string | null;
  text: string | null;
  tool: ToolCall | null;
  images?: ImageRef[];
  /** この応答を作ったときのコンテキストの量（DEC-20261210-context-size-breakdown） */
  ctx?: number;
  /** スラッシュコマンド・スキルを呼んだ行（DEC-20261210-show-subagents-and-background） */
  cmd?: string;
  skill?: boolean;
  compact?: boolean;
}
interface Conv {
  available: boolean;
  unchanged?: boolean;
  reason?: string;
  rev: number;
  located?: "exact" | "estimated" | "demo";
  file?: string | null;
  olderSkipped?: boolean;
  omitted?: number;
  items?: Item[];
  /** 応答ごとのコンテキストの量（グラフ用に間引いたもの。DEC-20261210-context-size-breakdown） */
  ctxPoints?: CtxPoint[];
  /** コンテキストの窓の大きさ（Codex の会話ログから） */
  ctxWindow?: number | null;
}

/** 入力中の下書き（表示の切替やペインの移動で消さない。アプリの実行中だけ保持） */
const drafts = new Map<string, string>();
/** この画面から送った文と、↑↓ で呼び戻している途中の状態（DEC-20261224-input-history。どちらもアプリの実行中だけ。保存しない） */
const sentPrompts = new Map<string, SentPrompt[]>();
const recalls = new Map<string, Recall>();

/**
 * prefix：送信時に本文の先頭へ添える1行（アシスタントの画面の文脈。DEC-20261128-assistant-and-proposals）。スラッシュコマンドには添えない。
 * insert：入力欄へ入れる文（送信はしない。入れたら onInserted。DEC-20261129-ai-entry-and-library）
 * wantFocus：入力欄へ移る（アシスタントを開いたとき。移ったら onFocused。DEC-20261129-prepare-diff-review）
 * composerTop：入力欄の上の「添えるもの」の並び（画像の添付と同じ行）に出すチップ（画面の文脈など）
 * onContinue・onDetails：入力欄の右下のコンテキストの内訳から「新しいセッションで続ける」「詳細」を開く（DEC-20261210-context-size-breakdown）
 */
/**
 * セッションのペインの下の帯を入力欄へまとめるときの部品（DEC-20261212-merge-status-into-input）。
 * lead は入力欄の下の行の左（切替・状態・経過）、usage は ctx の円の内訳に足す合計、onStop は送信ボタンの位置の中断。
 * status は入力欄が出ないとき（会話ログがまだない）にそのまま出す帯。アシスタントは渡さない
 */
export type ChatBar = {
  lead: ReactNode;
  usage: { label: string; value: string; title: string }[];
  onStop: () => void | Promise<void>;
  stopExtra: ReactNode;
  status: ReactNode;
};

export function ChatView({ run, live, approvals, bar, onTerminal, fallback, prefix, composerTop, insert, onInserted, wantFocus, onFocused, onContinue, onDetails, onFork, gauge: gaugeProp, onConvCtx }: { run: any; live: boolean; approvals: any[]; bar?: ChatBar; onTerminal: () => void; fallback: ReactNode; prefix?: string | null; composerTop?: ReactNode; insert?: string | null; onInserted?: () => void; wantFocus?: boolean; onFocused?: () => void; onContinue?: () => void; onDetails?: () => void; onFork?: (itemId: string) => void; gauge?: CtxGauge | null; onConvCtx?: (c: ConvCtx) => void }) {
  const runId: string = run.runId;
  const [conv, setConv] = useState<Conv | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const rev = useRef<number | null>(null);
  const logRef = useRef<HTMLDivElement>(null);
  const [atBottom, setAtBottomState] = useState(true);
  const atBottomRef = useRef(true);
  const setAtBottom = (v: boolean) => {
    atBottomRef.current = v;
    setAtBottomState(v);
  };
  /** 最下部にいるかを測り直す。長い依頼を開いて伸びたときに、次の更新で最下部へ引き戻さない（DEC-20261223-collapse-long-requests） */
  const syncBottom = useCallback(() => {
    const el = logRef.current;
    if (el) setAtBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 24);
  }, []);
  const fileLink = useFileLink(`run:${runId}`);
  // 画像のドロップ（DEC-20261128-chat-image-input）：チャット全体で受け、入力欄の添付に渡す
  const dropRef = useRef<((files: File[]) => void) | null>(null);
  const [dragOver, setDragOver] = useState(false);
  // ⌘F の検索（DEC-20261201-chat-terminal-search）
  const rootRef = useRef<HTMLDivElement>(null);
  const findKey = useId();
  useFindSurface(findKey, rootRef, !!conv?.available);
  const finding = useFind((s) => s.open === findKey);
  /** 検索で開いた項目 → 開いた回数（閉じたあと、もう一度開けるように） */
  const [revealed, setRevealed] = useState<Record<string, number>>({});
  const reveal = useCallback((id: string) => setRevealed((m) => ({ ...m, [id]: (m[id] ?? 0) + 1 })), []);

  // いまの動き（DEC-20261202-live-activity-in-overview）。会話ログの版（rev）が進んだら、待たずに読み直す（端末と同じ時点で表示する）
  const nowEntry = useNow(live ? runId : null);
  const kick = useRef<(() => void) | null>(null);

  useEffect(() => {
    let stopped = false;
    let busy = false;
    let again = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    rev.current = null;
    const tick = async () => {
      if (busy) {
        again = true;
        return;
      }
      busy = true;
      if (timer) clearTimeout(timer);
      if (!document.hidden) {
        try {
          const d = await call<Conv>("conversation_read", { runId, knownRev: rev.current });
          if (stopped) return;
          setErr(null);
          if (!d.unchanged) {
            setConv(d);
            rev.current = d.available ? d.rev : null;
          }
        } catch (e) {
          if (!stopped) setErr(errorMessage(e));
        }
      }
      busy = false;
      if (stopped) return;
      if (again) {
        again = false;
        void tick();
        return;
      }
      timer = setTimeout(tick, live ? 2000 : 5000);
    };
    kick.current = () => void tick();
    void tick();
    return () => {
      stopped = true;
      kick.current = null;
      if (timer) clearTimeout(timer);
    };
  }, [runId, live]);
  useEffect(() => {
    const r = nowEntry?.rev;
    if (r != null && r !== rev.current) kick.current?.();
  }, [nowEntry?.rev]);

  // 最下部にいるときだけ、新しい項目で自動スクロールする（ペインの大きさが変わっても最下部に留める）
  useLayoutEffect(() => {
    const el = logRef.current;
    if (el && atBottom) el.scrollTop = el.scrollHeight;
  }, [conv, atBottom]);
  useEffect(() => {
    const el = logRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      if (atBottomRef.current) el.scrollTop = el.scrollHeight;
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [conv?.available]);

  // 答えを待っている承認・質問（届いた順）。待ちがある間だけ読む
  const waiting = live && (approvals.length > 0 || run.activityState === "awaiting_approval");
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
        // 読めないときは従来の帯（端末で答える）を出す
        if (!stopped) setCards([]);
      }
      if (!stopped) timer = setTimeout(tick, 700);
    };
    void tick();
    return () => {
      stopped = true;
      if (timer) clearTimeout(timer);
    };
  }, [runId, waiting]);

  // 返答へのコメント（DEC-20261204-markdown-comments）：稼働中で入力欄があるときだけ付けられる。送るのは入力欄から
  useCommentable(logRef, live && conv?.available ? runBox(runId) : null);
  useCommentPaint(logRef, runBox(runId), conv);

  const items = conv?.items ?? [];
  // サブエージェント・裏の作業（DEC-20261210-show-subagents-and-background）：呼出のある会話だけ一覧を読む
  const needAgents = useMemo(() => items.some((it) => it.tool?.agent || it.tool?.background), [items]);
  const agentList = useAgentList(runId, needAgents, conv?.rev ?? null, live);
  const focusItem = useCallback(
    (itemId: string) => {
      reveal(itemId);
      requestAnimationFrame(() => logRef.current?.querySelector(`[data-find-id="${CSS.escape(itemId)}"]`)?.scrollIntoView({ block: "center", behavior: "smooth" }));
    },
    [reveal],
  );
  // ブックマーク（DEC-20261218-chat-bookmarks）：会話ログが読めるときだけ付けられる。読み込んだ範囲の外の発言へは飛べないので知らせる
  const toast = useUi((s) => s.toast);
  const bookmarks = useBookmarks(conv?.available ? { runId } : null);
  const marks = useMemo(() => byItem(bookmarks.list), [bookmarks.list]);
  const goToBookmark = useCallback(
    (itemId: string) => {
      if (items.some((x) => x.id === itemId)) focusItem(itemId);
      else toast("info", tr("この発言は、読み込んだ範囲（直近の会話）の外にあります", "This message is outside the loaded part of the conversation (the most recent messages)"));
    },
    [items, focusItem, toast],
  );
  const jump = useBookmarkJump((s) => s.jump);
  useEffect(() => {
    if (!jump || jump.runId !== runId || !conv) return;
    useBookmarkJump.getState().done(jump.seq);
    if (conv.available) goToBookmark(jump.itemId);
  }, [jump, runId, conv, goToBookmark]);
  const renderNested = useCallback(
    (list: any[]) =>
      renderEntries(groupItems(list as Item[]), revealed, false, (it) => <ChatItem key={it.id} runId={runId} it={it} pendingTool={false} codeLink={fileLink.link} reveal={revealed[it.id] ?? 0} onResize={syncBottom} />),
    [runId, fileLink.link, revealed, syncBottom],
  );
  const shared = useMemo<AgentsShared>(
    () => ({ runId, live, byCall: new Map((agentList?.agents ?? []).map((a) => [a.toolUseId, a])), renderItems: renderNested, focusItem }),
    [runId, live, agentList, renderNested, focusItem],
  );
  // 依頼ごとのコンテキストの増え方（DEC-20261210-context-size-breakdown）
  const growth = useMemo(() => turnGrowth(items), [items]);
  const entries = useMemo(() => groupItems(items), [items]);
  const openTool = useMemo(() => lastOpenTool(items), [items]);
  // 入力欄の右下のコンテキスト：status line の値、なければ会話ログの量（Codex）。
  // ペイン（RunPane）が値を渡すときはそれを使い、状態行の ctx と同じ値にする（DEC-20261212-same-context-value）
  const points = conv?.ctxPoints ?? [];
  const lastPoint = lastCtxTokens(points);
  const ctxWindow = conv?.ctxWindow ?? null;
  // 読み込む前の空の値で、最後に知った値を消さない
  const convLoaded = !!conv?.available;
  useEffect(() => {
    if (convLoaded) onConvCtx?.({ tokens: lastPoint, window: ctxWindow });
  }, [onConvCtx, convLoaded, lastPoint, ctxWindow]);
  const gauge = gaugeProp !== undefined ? gaugeProp : effectiveGauge(run.context, lastPoint, ctxWindow);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const warnTokens = Number(settings.data?.contextWarnTokens ?? 200_000);
  // 会話ログがまだない（最初の入力の前・フォルダの信頼の確認中など）は端末を出す
  if (conv && !conv.available) {
    return (
      <div className="chat chat-fallback">
        <div className="chat-note">{conv.reason || tr("会話なし", "No conversation")}</div>
        {fallback}
        {bar?.status}
      </div>
    );
  }
  const pending = approvals[0];
  const working = live && run.activityState === "working" && !waiting;
  const runningAgents: AgentRow[] = live ? (nowEntry?.agents ?? []) : [];
  const runningBg = live ? (nowEntry?.background ?? []) : [];
  const meter = (gauge || run.adapter === "claude_code" || bar) && <CtxMeter run={run} gauge={gauge} warnTokens={warnTokens} points={points} agents={agentList?.agents ?? []} usage={bar?.usage} onContinue={onContinue} onDetails={onDetails} />;
  return (
    <AgentsContext.Provider value={shared}>
    <div
      ref={rootRef}
      className={`chat${dragOver ? " chat-dragover" : ""}`}
      onDragOver={(e) => {
        if (!live || !e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
        setDragOver(true);
      }}
      onDragLeave={(e) => {
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return;
        setDragOver(false);
      }}
      onDrop={(e) => {
        if (!e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        setDragOver(false);
        dropRef.current?.(Array.from(e.dataTransfer.files));
      }}
    >
      {finding && (
        <ChatFind
          log={logRef}
          version={conv}
          hiddenText={(id, el) => {
            const it = items.find((x) => x.id === id);
            if (!it) return null;
            // まとめて閉じたツール・思考（DEC-20261215-group-tool-calls）は、札の見出しも含めて画面に出ていない
            if (el.closest("[hidden]")) return collapsedText(it);
            // 返答のたたんだ見出しの中（DEC-20261205-collapsible-replies）
            if (it.kind === "assistant") return foldedText(el);
            return hiddenTextOf(it, { toolOpen: !!el.querySelector(".tool-body"), detailsOpen: (el as Partial<HTMLDetailsElement>).open === true, textOpen: !!el.querySelector('.msg-fold-btn[aria-expanded="true"]') });
          }}
          reveal={reveal}
          focusBack={() => rootRef.current?.querySelector<HTMLElement>("textarea")?.focus()}
        />
      )}
      {bookmarks.list.length > 0 && <BookmarkMenu list={bookmarks.list} onGo={goToBookmark} />}
      {dragOver && (
        <div className="chat-dropzone" aria-hidden="true">
          {tr("添付", "Attachment")}
        </div>
      )}
      <div
        className={`chat-log${bookmarks.list.length > 0 ? " with-bookmarks" : ""}`}
        ref={logRef}
        onScroll={syncBottom}
      >
        {!conv && !err && (
          <div className="chat-note">
            <Spinner /> {tr("読み込み中", "Loading")}
          </div>
        )}
        {err && <div className="chat-note chat-err">{err}</div>}
        {(conv?.olderSkipped || (conv?.omitted ?? 0) > 0) && <div className="chat-sys">{tr("-- 省略 --", "-- omitted --")}</div>}
        {conv?.located === "estimated" && <div className="chat-note" title={conv.file ?? ""}>{tr("推定した会話ログ", "Inferred conversation log")}</div>}
        {conv && items.length === 0 && <div className="chat-empty">{tr("会話なし", "No conversation")}</div>}
        {/* 続けて呼んだツールは1行にまとめる（DEC-20261215-group-tool-calls）。いま動いている最後のまとまりは開いておく */}
        {renderEntries(entries, revealed, working || waiting, (it, i) => (
          <ChatItem key={it.id} runId={runId} it={it} pendingTool={waiting && i === openTool} codeLink={fileLink.link} reveal={revealed[it.id] ?? 0} growth={growth[it.id]} onFork={onFork} bookmarks={conv?.available ? marks : undefined} onResize={syncBottom} />
        ))}
        {/* いま動いているもの（DEC-20261210-show-subagents-and-background）：メインと、動いているサブエージェント・裏の作業 */}
        <AgentTray working={working} main={nowEntry?.step ? <NowLine step={nowEntry.step} /> : tr("作業中", "Working")} agents={runningAgents} background={runningBg} onFocus={focusItem} />
        {!atBottom && (
          <button
            className="chat-jump"
            onClick={() => {
              const el = logRef.current;
              if (el) el.scrollTop = el.scrollHeight;
              setAtBottom(true);
            }}
          >
            {tr("↓ 最新へ", "↓ Latest")}
          </button>
        )}
      </div>
      {/* keyで作り直す：次の確認に、前の確認の入力や押せる状態を引き継がない */}
      {cards.length > 0 && <ApprovalCard key={cards[0].id} runId={runId} p={cards[0]} more={cards.length - 1} onTerminal={onTerminal} />}
      {cards.length === 0 && pending && (
        <div className="chat-approval" role="alert">
          <span className="chat-approval-label">{pending.kind === "approval" ? tr("承認待ち", "Needs approval") : tr("入力待ち", "Needs input")}</span>
          <span className="ellipsis grow" title={pending.summary}>
            {pending.summary}
          </span>
          <Button size="sm" variant="amber" icon="term" onClick={onTerminal} title={tr("端末で答える", "Answer in the terminal")} />
        </div>
      )}
      {/* 終了したセッションでは入力欄を出さない（再開・新しく起動はペイン下部の帯に出す） */}
      {live && <Composer runId={runId} items={items} features={run.features ?? null} model={run.modelLabel ?? null} onTerminal={onTerminal} blocked={waiting} working={working} dropRef={dropRef} prefix={prefix ?? null} top={composerTop} insert={conv?.available ? (insert ?? null) : null /* 読み込み中は入れない：この後に端末表示へ替わると、入れた文が見えなくなる */} onInserted={onInserted} wantFocus={wantFocus} onFocused={onFocused} meter={meter} bar={bar} />}
      {/* 終わったセッションでも、量の振り返りは右下に出す */}
      {!live && meter && <div className="chat-meter-row">{meter}</div>}
      {fileLink.chooser}
    </div>
    </AgentsContext.Provider>
  );
}

/** まとめた表示を描く。activeTail：最後のまとまりがいま動いている（開いておく） */
function renderEntries(entries: ChatEntry<Item>[], revealed: Record<string, number>, activeTail: boolean, render: (it: Item, index: number) => ReactNode): ReactNode {
  return entries.map((e, k) => {
    if (e.kind === "item") return render(e.item, e.index);
    // 中の項目を検索・トレイから開いたら、まとまりも開く
    const reveal = e.items.reduce((n, x) => n + (revealed[x.item.id] ?? 0), 0);
    return (
      <ToolGroup key={e.id} items={e.items.map((x) => x.item)} active={activeTail && k === entries.length - 1} reveal={reveal}>
        {e.items.map((x) => render(x.item, x.index))}
      </ToolGroup>
    );
  });
}

/** 続けて呼んだツールのまとまり（DEC-20261215-group-tool-calls）。閉じていれば「✓ Bash 4・Read 1」の1行 */
function ToolGroup({ items, active, reveal, children }: { items: Item[]; active: boolean; reveal: number; children: ReactNode }) {
  const s = useMemo(() => summarize(items), [items]);
  const head = useMemo(() => groupHeadline(items), [items]);
  // 押して開閉したら、その後は自動で開閉しない
  const [userOpen, setUserOpen] = useState<boolean | null>(null);
  useLayoutEffect(() => {
    if (reveal) setUserOpen(true);
  }, [reveal]);
  const open = userOpen ?? (active || s.unfinished);
  const total = s.names.reduce((n, x) => n + x.count, 0);
  const state = s.unfinished ? "running" : "ok";
  return (
    <div className={`tool-group${open ? " open" : ""}`}>
      <button
        className="tool-head tool-group-head"
        aria-expanded={open}
        onClick={() => setUserOpen(!open)}
        title={open ? tr("ツールの呼出をたたむ", "Collapse the tool calls") : tr(`ツールの呼出 ${total} 件を開く`, `Expand ${plural(total, "tool call")}`)}
      >
        <span className={`tool-mark tool-group-mark-${state}`} aria-label={state === "running" ? tr("実行中", "Running") : tr("完了", "Done")}>
          {state === "running" ? "…" : "✓"}
        </span>
        {/* 見出しは中の呼出の目的（なければ最初の呼出の動作）。ツールの名前と回数は右に小さく（DEC-20261218-tool-card-headings） */}
        {head && (
          <span className="tool-title tool-group-title ellipsis" title={head}>
            {head}
          </span>
        )}
        <span className={`tool-group-names ellipsis${head ? " dim" : ""}`}>
          {s.names.map((x, i) => (
            <span key={x.name}>
              {i > 0 && <span className="tool-group-sep">{tr("・", " · ")}</span>}
              <span className="tool-name">{x.name}</span>
              {x.count > 1 && <span className="tool-group-count"> {x.count}</span>}
            </span>
          ))}
        </span>
        {s.errors > 0 && (
          <span className="tool-group-err" title={tr(`エラー ${s.errors} 件`, `${plural(s.errors, "error")}`)}>
            ✗{s.errors}
          </span>
        )}
        {s.additions + s.deletions > 0 && (
          <span className="tool-stat">
            <span className="tool-add">+{s.additions}</span> <span className="tool-del">−{s.deletions}</span>
          </span>
        )}
        <span className="tool-caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
      </button>
      <div className="tool-group-body" hidden={!open}>
        {children}
      </div>
    </div>
  );
}

function lastOpenTool(items: Item[]): number {
  for (let i = items.length - 1; i >= 0; i--) if (items[i].tool && !items[i].tool!.done) return i;
  return -1;
}

/** reveal：検索で開く合図（0 は開かない）。onResize：長い依頼を開閉して高さが変わった */
function ChatItem({ runId, it, pendingTool, codeLink, reveal, growth, onFork, bookmarks, onResize }: { runId: string; it: Item; pendingTool: boolean; codeLink: CodeLink; reveal: number; growth?: Growth; onFork?: (itemId: string) => void; bookmarks?: Map<string, Bookmark>; onResize?: () => void }) {
  const mark = bookmarks?.get(it.id);
  const markButton = bookmarks && <BookmarkToggle runId={runId} itemId={it.id} mark={mark} />;
  // 発言の操作（DEC-20261223-message-action-bar）：コピー・分岐・ブックマークを、同じ形のボタンで右上に横に並べる（常に見せる印が右端に来る順）。画像だけの依頼にはコピーする文がない
  const actions = (copyLabel: string) =>
    (it.text || markButton || onFork) && (
      <div className="msg-actions">
        {it.text && <CopyButton action text={() => it.text ?? ""} label={copyLabel} />}
        {onFork && (
          <button type="button" className="iconbtn msg-act" title={tr("ここから分岐", "Branch from here")} aria-label={tr("ここから分岐", "Branch from here")} onClick={() => onFork(it.id)}>
            <Icon name="fork-line" size={14} />
          </button>
        )}
        {markButton}
      </div>
    );
  const details = useRef<HTMLDetailsElement>(null);
  useLayoutEffect(() => {
    if (reveal && details.current) details.current.open = true;
  }, [reveal]);
  switch (it.kind) {
    case "user":
      return (
        <div className={`msg msg-user${mark ? " msg-marked" : ""}`} data-find-id={it.id}>
          <span className="msg-mark" aria-hidden="true">
            ❯
          </span>
          <div className="msg-body">
            <UserText text={it.text ?? ""} reveal={reveal} onResize={onResize} />
            {it.images && it.images.length > 0 && <MsgImages runId={runId} itemId={it.id} images={it.images} />}
          </div>
          {/* この依頼で増えたコンテキストの量（DEC-20261210-context-size-breakdown） */}
          {growth && (
            <span className={`msg-grow msg-grow-${heavyLevel(growth.delta)}`} title={tr(`この依頼から次の依頼までに、会話の量（コンテキスト）が ${fmtTokens(growth.delta)} 増えました（応答ごとの実測の差）${growth.compacted ? "。途中で圧縮したので、圧縮の後から数えています" : ""}`, `The conversation (context) grew by ${fmtTokens(growth.delta)} from this request to the next (difference between per-response measurements)${growth.compacted ? ". It was compacted midway, so this counts from after the compaction" : ""}`)}>
              +{fmtTokens(growth.delta)}
            </span>
          )}
          {actions(tr("依頼をコピー", "Copy request"))}
        </div>
      );
    case "assistant":
      return (
        <div className={`msg msg-assistant${mark ? " msg-marked" : ""}`} data-find-id={it.id} {...cmtAttrs({ kind: "reply", key: it.id, label: it.ts ? fmtTime(it.ts) : "" })}>
          <Markdown text={it.text ?? ""} codeLink={codeLink} sourceLines={0} foldHeadings revealKey={reveal} />
          {/* コピーするのは返答の全文（Markdown の原文。DEC-20261215-copy-reply） */}
          {actions(tr("返答をコピー", "Copy reply"))}
        </div>
      );
    case "thinking":
      return (
        <details className="msg-thinking" data-find-id={it.id} ref={details}>
          <summary>{tr("思考", "Thinking")}</summary>
          <div className="msg-text">{it.text}</div>
        </details>
      );
    case "system":
      // スラッシュコマンド・スキルを呼んだ行（DEC-20261210-show-subagents-and-background）
      if (it.cmd) return <CmdLine id={it.id} cmd={it.cmd} text={it.text ?? ""} kind={it.skill ? "skill" : null} />;
      return (
        <div className="chat-sys" data-find-id={it.id}>
          -- {it.text} --
        </div>
      );
    case "tool":
      if (!it.tool) return null;
      if (it.tool.agent) return <AgentCard id={it.id} t={it.tool} ts={it.ts} pending={pendingTool} reveal={reveal} />;
      if (it.tool.name === "Skill") return <SkillCard id={it.id} t={it.tool} pending={pendingTool} />;
      return <ToolCard id={it.id} t={it.tool} pending={pendingTool} reveal={reveal} />;
  }
}

/** 会話の画像の本体（data URL）。セッション・項目ごとに覚える（アプリの実行中だけ） */
const imageCache = new Map<string, string | null>();

/** ユーザーの発言。先頭の添付ファイルの指名（DEC-20261205-chat-file-attachments）は、長いパスの代わりにファイル名の札で出す。長い文は先頭だけ出して閉じておく（DEC-20261223-collapse-long-requests） */
function UserText({ text, reveal, onResize }: { text: string; reveal: number; onResize?: () => void }) {
  const { files, rest } = useMemo(() => splitAttachmentMentions(text), [text]);
  const fold = useMemo(() => foldLongText(rest), [rest]);
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const shown = useRef(open);
  useLayoutEffect(() => {
    if (reveal) setOpen(true);
  }, [reveal]);
  useLayoutEffect(() => {
    if (shown.current === open) return;
    shown.current = open;
    // 下の方まで読んでから閉じても、その依頼が見えるところに留める
    if (!open) btn.current?.closest(".msg")?.scrollIntoView({ block: "nearest" });
    onResize?.();
  }, [open, onResize]);
  if (!text) return null;
  return (
    <>
      {files.length > 0 && (
        <div className="msg-files">
          {files.map((n, i) => (
            <span key={i} className="msg-file" title={tr("添付したファイル", "Attached file")}>
              {n}
            </span>
          ))}
        </div>
      )}
      {rest && <div className={`msg-text${fold && !open ? " msg-text-folded" : ""}`}>{fold && !open ? fold.head : rest}</div>}
      {fold && (
        <button ref={btn} type="button" className="msg-fold-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? tr("▾ たたむ", "▾ Collapse") : tr(`▸ 全文を開く（${rest.length.toLocaleString()}文字）`, `▸ Show all (${rest.length.toLocaleString()} characters)`)}
        </button>
      )}
    </>
  );
}

/** ユーザーが添付した画像の縮小表示（DEC-20261128-chat-image-input）。本体は表示するときに読み、クリックで拡大する。 */
function MsgImages({ runId, itemId, images }: { runId: string; itemId: string; images: ImageRef[] }) {
  const [big, setBig] = useState<string | null>(null);
  return (
    <div className="msg-images">
      {images.map((im) => (
        <MsgImage key={im.index} runId={runId} itemId={itemId} im={im} onOpen={setBig} />
      ))}
      {big && (
        <Modal title={tr("添付した画像", "Attached image")} onClose={() => setBig(null)} wide>
          <img className="msg-image-big" src={big} alt={tr("添付した画像", "Attached image")} />
        </Modal>
      )}
    </div>
  );
}

function MsgImage({ runId, itemId, im, onOpen }: { runId: string; itemId: string; im: ImageRef; onOpen: (src: string) => void }) {
  const key = `${runId}:${itemId}#${im.index}`;
  const [src, setSrc] = useState<string | null | undefined>(() => imageCache.get(key));
  useEffect(() => {
    if (!im.stored || src !== undefined) return;
    let stopped = false;
    call<{ mediaType: string; data: string }>("conversation_image", { runId, itemId, index: im.index })
      .then((d) => {
        // 表示はyokeが確かめた形式（PNG・JPEG・GIF・WebP）だけ
        const url = /^image\/(png|jpeg|gif|webp)$/.test(d.mediaType) ? `data:${d.mediaType};base64,${d.data}` : null;
        imageCache.set(key, url);
        if (!stopped) setSrc(url);
      })
      .catch(() => {
        imageCache.set(key, null);
        if (!stopped) setSrc(null);
      });
    return () => {
      stopped = true;
    };
  }, [key, im.stored, im.index, itemId, runId, src]);
  if (!im.stored || src === null) {
    return (
      <span className="msg-image msg-image-none" title={tr("大きすぎる・古い・表示できない形式の画像は表示しません", "Images that are too large, too old, or in an unsupported format aren't shown")}>
        {tr("画像", "Image")}
      </span>
    );
  }
  if (src === undefined) {
    return (
      <span className="msg-image msg-image-none">
        <Spinner />
      </span>
    );
  }
  return (
    <button className="msg-image" onClick={() => onOpen(src)} title={tr("クリックで拡大", "Click to enlarge")}>
      <img src={src} alt={tr(`添付した画像 ${im.index + 1}`, `Attached image ${im.index + 1}`)} />
    </button>
  );
}

const EDIT_TOOLS = new Set(["Edit", "MultiEdit", "Write", "NotebookEdit", "apply_patch"]);

/** 発言の印の切り替え（DEC-20261218-chat-bookmarks）。付いている発言は印を常に出す（.msg-act.on） */
function BookmarkToggle({ runId, itemId, mark }: { runId: string; itemId: string; mark: Bookmark | undefined }) {
  const [busy, setBusy] = useState(false);
  const label = mark ? tr("ブックマークを外す", "Remove bookmark") : tr("ブックマーク", "Bookmark");
  return (
    <button
      className={`iconbtn msg-act msg-bookmark${mark ? " on" : ""}`}
      title={label}
      aria-label={label}
      aria-pressed={!!mark}
      disabled={busy}
      onClick={() => {
        setBusy(true);
        void toggleBookmark(runId, itemId, mark).finally(() => setBusy(false));
      }}
    >
      <Icon name="bookmark" size={14} />
    </button>
  );
}

/** チャットの右上：この会話のブックマークの一覧。押すとその発言へ飛ぶ（DEC-20261218-chat-bookmarks） */
function BookmarkMenu({ list, onGo }: { list: Bookmark[]; onGo: (itemId: string) => void }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div className="chat-bookmarks" ref={ref}>
      <button className="iconbtn chat-bookmarks-btn" aria-expanded={open} title={tr(`この会話のブックマーク（${list.length}件）`, `Bookmarks in this conversation (${list.length})`)} onClick={() => setOpen(!open)}>
        <Icon name="bookmark" size={13} />
        {list.length}
      </button>
      {open && (
        <ul className="chat-bookmarks-list" role="menu">
          {list.map((b) => (
            <li key={b.id}>
              <button
                role="menuitem"
                className="chat-bookmarks-item"
                onClick={() => {
                  setOpen(false);
                  onGo(b.itemId);
                }}
              >
                <span className="dim">{b.role === "user" ? tr("自分", "You") : "AI"}</span>
                <span className="ellipsis">{bookmarkLabel(b)}</span>
                {b.itemTs && <span className="dim">{fmtTime(b.itemTs)}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function ToolCard({ id, t, pending, reveal }: { id: string; t: ToolCall; pending: boolean; reveal: number }) {
  const diffLines = t.diff?.length ?? 0;
  // 小さな編集と TODO は開いておく（Cursor と同じく、変更内容がすぐ見えるように）
  const [open, setOpen] = useState(() => (EDIT_TOOLS.has(t.name) && diffLines > 0 && diffLines <= 40) || t.name === "TodoWrite");
  useLayoutEffect(() => {
    if (reveal) setOpen(true);
  }, [reveal]);
  const state = !t.done ? (pending ? "pending" : "running") : t.isError ? "error" : "ok";
  const mark = { ok: "✓", error: "✗", running: "…", pending: "!" }[state];
  const body = t.input || t.output || diffLines > 0;
  return (
    <div className={`tool tool-${state}`} data-find-id={id}>
      <button className="tool-head" onClick={() => body && setOpen(!open)} aria-expanded={body ? open : undefined} disabled={!body}>
        <span className="tool-mark" aria-label={{ ok: tr("完了", "Done"), error: tr("エラー", "Error"), running: tr("実行中", "Running"), pending: tr("承認待ち", "Needs approval") }[state]}>
          {mark}
        </span>
        <span className="tool-name">{t.name}</span>
        {/* 見出しは目的の1行（なければ先頭の cd を省いた要約）。元のコマンドはホバーと開いた中に出す（DEC-20261215-group-tool-calls） */}
        <span className="tool-title ellipsis" title={t.title}>
          {toolHeadline(t)}
        </span>
        {diffLines > 0 && (
          <span className="tool-stat">
            <span className="tool-add">+{t.additions}</span> <span className="tool-del">−{t.deletions}</span>
          </span>
        )}
        {t.background && <BgBadge bg={t.background} />}
        {heavyLevel(t.outTokens) !== "none" && (
          <span className={`tool-heavy tool-heavy-${heavyLevel(t.outTokens)}`} title={tr(`結果が約${fmtTokens(t.outTokens)}トークンあり、そのまま会話（コンテキスト）に入りました（文字数からの概算）`, `The result is about ${fmtTokens(t.outTokens)} tokens and went into the conversation (context) as is (estimated from characters)`)}>
            ≈{fmtTokens(t.outTokens)}
          </span>
        )}
        {body && (
          <span className="tool-caret" aria-hidden="true">
            {open ? "▾" : "▸"}
          </span>
        )}
      </button>
      {pending && (
        <div className="tool-wait">{tr("承認待ち", "Needs approval")}</div>
      )}
      {open && body && (
        <div className="tool-body">
          {/* 入力・出力はコピーできる（DEC-20261205-copy-chat-code）。コマンドは先頭の「$ 」を除く */}
          {t.input && t.name !== "TodoWrite" && (
            <div className="code-wrap">
              <pre className="tool-io">{t.name === "Bash" || t.name === "shell" ? `$ ${t.input}` : t.input}</pre>
              <CopyButton text={() => t.input ?? ""} label={t.name === "Bash" || t.name === "shell" ? tr("コマンドをコピー", "Copy command") : tr("入力をコピー", "Copy input")} />
            </div>
          )}
          {t.name === "TodoWrite" && t.input && <TodoList text={t.input} />}
          {diffLines > 0 && <DiffLines lines={t.diff!} />}
          {t.output && (
            <div className="code-wrap">
              <pre className={`tool-io tool-out ${t.isError ? "tool-out-err" : ""}`}>{t.output}</pre>
              <CopyButton text={() => t.output ?? ""} label={tr("出力をコピー", "Copy output")} />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** バックグラウンドで動かしたコマンドの状態（終わりの知らせが届くまで実行中。DEC-20261210-show-subagents-and-background・DEC-20261212-background-work-wording） */
function BgBadge({ bg }: { bg: Background }) {
  const state = bgStateOf(bg.status);
  const label = bgBadgeLabel(state);
  return (
    <span className={`agent-bg${state === "running" ? " agent-bg-live" : ""}`} title={bg.summary ?? label}>
      {label}
    </span>
  );
}

function TodoList({ text }: { text: string }) {
  return (
    <ul className="todo">
      {text.split("\n").map((l, i) => {
        const state = l.startsWith("[x]") ? "done" : l.startsWith("[-]") ? "doing" : "todo";
        return (
          <li key={i} className={`todo-${state}`}>
            <span className="todo-mark" aria-hidden="true">
              {l.slice(0, 3)}
            </span>
            {l.slice(4)}
          </li>
        );
      })}
    </ul>
  );
}

function DiffLines({ lines }: { lines: DiffLine[] }) {
  return (
    <div className="diff tool-diff">
      {lines.map((l, i) => (
        <div key={i} className={`dl dl-${l.tag === "+" ? "add" : l.tag === "-" ? "del" : l.tag === "@" ? "hunk" : "ctx"}`}>
          <span className="ln">{l.oldNo ?? ""}</span>
          <span className="ln">{l.newNo ?? ""}</span>
          <span className="dt">
            {l.tag === "@" ? l.text : `${l.tag}${l.text || " "}`}
          </span>
        </div>
      ))}
    </div>
  );
}

/** 送る前の添付（表示の切替やペインの移動で消さない。アプリの実行中だけ保持） */
const attachDrafts = new Map<string, Attachment[]>();
/** 縮小表示に使うdata URLの上限（それより大きい画像は名前だけ出す） */
const PREVIEW_MAX_BYTES = 4 * 1024 * 1024;

/** 候補の一覧はセッションごとに少しの間だけ覚える（打つたびに読み直さない） */
const slashCache = new Map<string, { at: number; list: SlashList }>();
const SLASH_TTL_MS = 60_000;
/** `@` のサブエージェントの候補（DEC-20261205-mention-subagents）。/ と同じく少しの間だけ覚える */
const agentCache = new Map<string, { at: number; list: SubagentList }>();

/**
 * 入力欄：Enterで送信、⇧Enterで改行（IMEの変換中は送らない）。送信は端末への貼り付け＋Enter。
 * 先頭に / を打つとスラッシュコマンドの候補を出す（DEC-20261128-chat-slash-commands）。↑↓で選び、Tabで補完、Enterで補完（引数のないものはそのまま送信）、Escで閉じる。
 * 端末に画面を開くコマンド（/help・/model 等）を送ったら端末表示へ切り替える（チャットからは見えないため）。
 * Claude Code では、行頭か空白の直後に @ を打つとサブエージェントの候補を出し、選ぶと `@agent-<名前>` を入れる（DEC-20261205-mention-subagents）。
 * 空の欄か文の先頭で ↑ を押すと、前に送った指示を呼び戻す。↓ で新しいほうへ、最後は書きかけに戻る（DEC-20261224-input-history）。
 */
function Composer({ runId, items, features, model, blocked, working, onTerminal, dropRef, prefix, top, insert, onInserted, wantFocus, onFocused, meter, bar }: { runId: string; items: Item[]; features: RunFeatures | null; model: string | null; blocked: boolean; working: boolean; onTerminal: () => void; dropRef: { current: ((files: File[]) => void) | null }; prefix: string | null; top?: ReactNode; insert: string | null; onInserted?: () => void; wantFocus?: boolean; onFocused?: () => void; meter?: ReactNode; bar?: ChatBar }) {
  const toast = useUi((s) => s.toast);
  // 画像の添付（DEC-20261128-chat-image-input）：保存はyoke、送信時にIDだけを渡す
  const [atts, setAttsState] = useState<Attachment[]>(() => attachDrafts.get(runId) ?? []);
  const attsRef = useRef(atts);
  const setAtts = (f: (prev: Attachment[]) => Attachment[]) => {
    const next = f(attsRef.current);
    attsRef.current = next;
    if (next.length) attachDrafts.set(runId, next);
    else attachDrafts.delete(runId);
    setAttsState(next);
  };
  // 画像のほかに CSV・テキスト・PDF などのファイルも添付できるか（DEC-20261205-chat-file-attachments）。CLI の名前ではなく Rust が決めた値（DEC-20261212-feature-based-ui）
  const withFiles = !!features?.fileAttachments;
  const mentions = !!features?.subagentMentions;
  const addFiles = async (files: File[]) => {
    const { accept, reject } = splitFiles(files, attsRef.current.length, withFiles);
    for (const r of reject) toast("error", `${r.name}: ${r.reason}`);
    for (const file of accept) {
      const tmpId = `tmp-${Math.random().toString(36).slice(2)}`;
      const image = file.type.startsWith("image/");
      const name = file.name || tr("ファイル", "File");
      setAtts((p) => [...p, { id: tmpId, name, bytes: file.size, mediaType: file.type, preview: null, pending: true, kind: image ? "image" : "file" }]);
      try {
        const data = bytesToBase64(new Uint8Array(await file.arrayBuffer()));
        const preview = image && file.size <= PREVIEW_MAX_BYTES ? `data:${file.type};base64,${data}` : null;
        const r = await call<{
          id: string;
          name: string;
          mediaType: string;
          bytes: number;
          kind: "image" | "file";
        }>("session_attach_data", { runId, data, name: file.name || null });
        if (!attsRef.current.some((a) => a.id === tmpId)) {
          // 保存中に外された
          void call("session_attachment_remove", { runId, id: r.id }).catch(() => undefined);
          continue;
        }
        setAtts((p) => p.map((a) => (a.id === tmpId ? { ...a, id: r.id, name: r.name, mediaType: r.mediaType, bytes: r.bytes, preview: r.kind === "image" ? preview : null, pending: false, kind: r.kind } : a)));
      } catch (e) {
        setAtts((p) => p.filter((a) => a.id !== tmpId));
        toast("error", `${name}: ${errorMessage(e)}`);
      }
    }
  };
  useEffect(() => {
    dropRef.current = (files) => void addFiles(files);
    return () => {
      dropRef.current = null;
    };
  });
  const pickImages = async () => {
    try {
      const r = await call<{
        cancelled: boolean;
        attachments: {
          id: string;
          name: string;
          mediaType: string;
          bytes: number;
          preview?: string;
          kind: "image" | "file";
        }[];
        errors?: { name: string; message: string }[];
      }>("session_pick_attachments", { runId });
      for (const e of r.errors ?? []) toast("error", `${e.name}: ${e.message}`);
      const room = Math.max(0, IMAGES_PER_MESSAGE - attsRef.current.length);
      const take = r.attachments.slice(0, room);
      for (const extra of r.attachments.slice(room)) void call("session_attachment_remove", { runId, id: extra.id }).catch(() => undefined);
      if (r.attachments.length > room) toast("error", tr(`添付は1回に${IMAGES_PER_MESSAGE}個までです`, `Up to ${plural(IMAGES_PER_MESSAGE, "attachment")} per message`));
      setAtts((p) => [...p, ...take.map((a) => ({ id: a.id, name: a.name, bytes: a.bytes, mediaType: a.mediaType, preview: a.preview ?? null, pending: false, kind: a.kind }))]);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      ref.current?.focus();
    }
  };
  const removeAtt = (a: Attachment) => {
    setAtts((p) => p.filter((x) => x.id !== a.id));
    if (!a.pending) void call("session_attachment_remove", { runId, id: a.id }).catch(() => undefined);
    ref.current?.focus();
  };
  const [text, setText] = useState(() => drafts.get(runId) ?? "");
  const [busy, setBusy] = useState(false);
  // 返答・計画・ファイルに付けたコメント（DEC-20261204-markdown-comments）。送信で本文と1通にまとめる
  const box = runBox(runId);
  const comments = useBoxComments(box);
  const [caret, setCaret] = useState(0);
  const [slash, setSlash] = useState<SlashList | null>(() => slashCache.get(runId)?.list ?? null);
  const [slashErr, setSlashErr] = useState<string | null>(null);
  const [sel, setSel] = useState(0);
  const [dismissed, setDismissed] = useState<string | null>(null);
  const ref = useRef<HTMLTextAreaElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(200, el.scrollHeight)}px`;
  }, [text]);

  // 開く操作（ショートカットなど）のときだけ入力欄へ移る。表示しただけでは移らない
  useEffect(() => {
    if (!wantFocus) return;
    ref.current?.focus();
    onFocused?.();
  }, [wantFocus]); // eslint-disable-line react-hooks/exhaustive-deps

  const query = slashQuery(text, caret);
  const open = query !== null && dismissed !== text;
  // 候補は / を打ったときに読む（セッションごとに60秒覚える）
  useEffect(() => {
    if (!open) return;
    const hit = slashCache.get(runId);
    if (hit && Date.now() - hit.at < SLASH_TTL_MS) {
      setSlash(hit.list);
      return;
    }
    let stopped = false;
    call<SlashList>("session_slash_commands", { runId })
      .then((list) => {
        slashCache.set(runId, { at: Date.now(), list });
        if (!stopped) {
          setSlash(list);
          setSlashErr(null);
        }
      })
      .catch((e) => {
        if (!stopped) setSlashErr(errorMessage(e));
      });
    return () => {
      stopped = true;
    };
  }, [open, runId]);
  const matches = useMemo(() => (open && slash ? rankCommands(slash.commands, query ?? "") : []), [open, slash, query]);
  // @ のサブエージェント（DEC-20261205-mention-subagents）：対応する CLI だけ（DEC-20261212-feature-based-ui）。/ の候補が出ているときは出さない
  const mention = mentions && query === null ? mentionQuery(text, caret) : null;
  const mOpen = mention !== null && dismissed !== text;
  const [agents, setAgents] = useState<SubagentList | null>(() => agentCache.get(runId)?.list ?? null);
  const [agentsErr, setAgentsErr] = useState<string | null>(null);
  useEffect(() => {
    if (!mOpen) return;
    const hit = agentCache.get(runId);
    if (hit && Date.now() - hit.at < SLASH_TTL_MS) {
      setAgents(hit.list);
      return;
    }
    let stopped = false;
    call<SubagentList>("session_subagents", { runId })
      .then((list) => {
        agentCache.set(runId, { at: Date.now(), list });
        if (!stopped) {
          setAgents(list);
          setAgentsErr(null);
        }
      })
      .catch((e) => {
        if (!stopped) setAgentsErr(errorMessage(e));
      });
    return () => {
      stopped = true;
    };
  }, [mOpen, runId]);
  const agentMatches = useMemo(() => (mOpen && agents ? rankSubagents(agents.agents, mention?.query ?? "") : []), [mOpen, agents, mention?.query]);
  const listLen = open ? matches.length : agentMatches.length;
  const selIndex = Math.min(sel, Math.max(0, listLen - 1));
  const current = open ? matches[selIndex] : undefined;
  const currentAgent = mOpen ? agentMatches[selIndex] : undefined;
  useEffect(() => setSel(0), [query, mention?.query]);
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-i="${selIndex}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selIndex, open, mOpen]);

  // 次の指示の候補（DEC-20261202-next-prompt-suggestion）：応答が終わるとyokeが作る。見せるだけで、送るかは人が決める
  const [suggestion, setSuggestion] = useState<Suggestion | null>(null);
  useEffect(() => {
    let stopped = false;
    const load = () =>
      call<Suggestion>("prompt_suggestion_get", { runId })
        .then((r) => !stopped && setSuggestion(r))
        .catch(() => !stopped && setSuggestion(null));
    setSuggestion(null);
    void load();
    const off = onDomainChanged((entity, id) => {
      if (entity === "suggestions" && id === runId) void load();
    });
    return () => {
      stopped = true;
      off();
    };
  }, [runId]);
  const update = (v: string, caretAt?: number) => {
    setText(v);
    if (caretAt !== undefined) {
      setCaret(caretAt);
      requestAnimationFrame(() => {
        const el = ref.current;
        if (el) {
          el.focus();
          el.setSelectionRange(caretAt, caretAt);
        }
      });
    }
    if (v) drafts.set(runId, v);
    else drafts.delete(runId);
  };
  // 同じ依頼を二度入れない（Reactの開発モードは effect を2回呼ぶ）
  const inserted = useRef<string | null>(null);
  useEffect(() => {
    if (!insert) {
      inserted.current = null;
      return;
    }
    if (inserted.current === insert) return;
    inserted.current = insert;
    const v = insertAsk(text, insert);
    update(v, v.length);
    onInserted?.();
  }, [insert]); // eslint-disable-line react-hooks/exhaustive-deps
  const send = async (value = text) => {
    const cmts = useComments.getState().boxes[box] ?? [];
    if (!canSend(value, attsRef.current, cmts.length) || busy) return;
    // 承認待ちの間に送ると、Enterが承認になる恐れがある（DEC-20261130-chat-approvals-questions。送る側でも断る）
    if (blocked) {
      toast("info", tr("承認待ち・入力待ちに答えてから送ってください（書いた文は残ります）", "Answer the pending approval or input first (your text is kept)"));
      return;
    }
    // コメントの一覧を前に付けるとコマンドにならない
    if (cmts.length > 0 && value.trimStart().startsWith("/")) {
      toast("info", tr("コメントとコマンドは一緒に送れません（コメントは残ります）", "Comments can't be sent with a command (your comments are kept)"));
      return;
    }
    setBusy(true);
    try {
      const attachments = attsRef.current.map((a) => a.id);
      const full = withPrefix(prefix, buildCommentMessage(cmts, value));
      const r = await call<{
        sent: boolean;
        openTerminal?: boolean;
        command?: string | null;
      }>("session_send_prompt", { runId, text: full, attachments });
      sentPrompts.set(runId, addSent(sentPrompts.get(runId) ?? [], { text: value, full, at: Date.now() }));
      recalls.delete(runId);
      update("");
      // 送った画像のファイルは残す（CLIが読み直すことがある。7日後に片付ける）
      setAtts(() => []);
      if (cmts.length) useComments.getState().remove(box, cmts.map((c) => c.id));
      if (r.openTerminal) {
        toast("info", tr(`/${r.command} は端末に画面を開くため、端末表示に切り替えました（⌃\` でチャットへ戻る）`, `/${r.command} opens a screen in the terminal, so the terminal is now shown (⌃\` to go back to chat)`));
        onTerminal();
      }
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
      ref.current?.focus();
    }
  };
  const complete = (cmd: SlashCommand, thenSend: boolean) => {
    const v = applyCompletion(text, cmd);
    if (thenSend) {
      void send(v);
      return;
    }
    update(v, v.length);
  };
  const completeMention = (a: Subagent) => {
    if (!mention) return;
    const r = applyMention(text, mention, a.name);
    update(r.text, r.caret);
  };
  const ghost = open || mOpen ? null : visibleSuggestion(suggestion, text, atts.length, blocked);
  const listId = `slash-${runId}`;
  return (
    <div className="composer-box">
      <div className="composer">
        {open && (
          <div className="slash-pop" ref={listRef} id={listId} role="listbox" aria-label={tr("スラッシュコマンドの候補", "Slash command suggestions")}>
            {!slash && !slashErr && (
              <div className="slash-note">
                <Spinner /> {tr("候補を読み込み中", "Loading suggestions")}
              </div>
            )}
            {slashErr && <div className="slash-note chat-err">{slashErr}</div>}
            {slash && matches.length === 0 && <div className="slash-note">{tr("一致なし", "No matches")}</div>}
            {matches.map((c, i) => (
              <div
                key={c.name}
                id={`${listId}-${i}`}
                data-i={i}
                role="option"
                aria-selected={i === selIndex}
                className={`slash-item${i === selIndex ? " on" : ""}`}
                title={c.description}
                onMouseDown={(e) => {
                  // 入力欄のフォーカスを保つ
                  e.preventDefault();
                  complete(c, false);
                }}
                onMouseEnter={() => setSel(i)}
              >
                <span className="slash-name">/{c.name}</span>
                {c.argumentHint && <span className="slash-hint">{c.argumentHint}</span>}
                <span className="slash-desc ellipsis">{c.description}</span>
                {c.kind === "ui" && (
                  <span className="slash-tag" title={tr("端末に画面を開きます。送信後に端末表示へ切り替えます", "Opens a screen in the terminal. Switches to the terminal after sending")}>
                    {tr("端末", "Terminal")}
                  </span>
                )}
                {c.source !== "builtin" && <span className="slash-src">{c.sourceLabel}</span>}
              </div>
            ))}
            {slash && slash.notes.length > 0 && (
              <div className="slash-foot">
                {slash.notes.map((n) => (
                  <div key={n}>{n}</div>
                ))}
              </div>
            )}
          </div>
        )}
        {mOpen && (
          <div className="slash-pop" ref={listRef} id={listId} role="listbox" aria-label={tr("サブエージェントの候補", "Subagent suggestions")}>
            {!agents && !agentsErr && (
              <div className="slash-note">
                <Spinner /> {tr("候補を読み込み中", "Loading suggestions")}
              </div>
            )}
            {agentsErr && <div className="slash-note chat-err">{agentsErr}</div>}
            {agents && agentMatches.length === 0 && <div className="slash-note">{tr("一致なし（.claude/agents/ に置いたサブエージェントが出ます）", "No matches (subagents in .claude/agents/ show up here)")}</div>}
            {agentMatches.map((a, i) => (
              <div
                key={a.name}
                id={`${listId}-${i}`}
                data-i={i}
                role="option"
                aria-selected={i === selIndex}
                className={`slash-item${i === selIndex ? " on" : ""}`}
                title={a.description}
                onMouseDown={(e) => {
                  // 入力欄のフォーカスを保つ
                  e.preventDefault();
                  completeMention(a);
                }}
                onMouseEnter={() => setSel(i)}
              >
                <span className="slash-name">@{a.name}</span>
                <span className="slash-desc ellipsis">{a.description}</span>
                <span className="slash-src">{a.sourceLabel}</span>
              </div>
            ))}
            {agents && agents.notes.length > 0 && (
              <div className="slash-foot">
                {agents.notes.map((n) => (
                  <div key={n}>{n}</div>
                ))}
              </div>
            )}
          </div>
        )}
        {(atts.length > 0 || top || comments.length > 0) && (
          <div className="composer-atts" aria-label={tr("送信時に添えるもの", "Attached to your message")}>
            {top}
            <CommentChips box={box} comments={comments} />
            {atts.map((a) => (
              <div key={a.id} className="att-chip" title={tr(`${a.name}（${formatSize(a.bytes)}）`, `${a.name} (${formatSize(a.bytes)})`)}>
                {a.preview ? <img src={a.preview} alt="" /> : <span className="att-noimg">{kindLabel(a)}</span>}
                <span className="att-name ellipsis">{a.name}</span>
                <span className="att-size">{a.pending ? <Spinner /> : formatSize(a.bytes)}</span>
                <button className="iconbtn" aria-label={tr(`${a.name} を外す`, `Remove ${a.name}`)} title={tr("外す", "Remove")} onClick={() => removeAtt(a)}>
                  ×
                </button>
              </div>
            ))}
          </div>
        )}
        <textarea
          ref={ref}
          rows={1}
          value={text}
          aria-label={tr("CLIへ送るメッセージ", "Message to the CLI")}
          aria-autocomplete="list"
          aria-expanded={open || mOpen}
          aria-controls={open || mOpen ? listId : undefined}
          aria-activedescendant={current || currentAgent ? `${listId}-${selIndex}` : undefined}
          placeholder={ghost ?? tr("メッセージ", "Message")}
          title={
            mentions && withFiles
              ? tr("Enterで送信・⇧Enterで改行・↑で前の指示。先頭に / でコマンドの候補、@ でサブエージェントの候補（↑↓で選択・Tabで補完）。画像・ファイルは貼り付け・ドロップ・左下の「＋」で添付", "Enter to send, ⇧Enter for a new line, ↑ for earlier instructions. Start with / for commands, type @ for subagents (↑↓ to select, Tab to complete). Attach images and files by pasting, dropping, or with + at the bottom left")
              : tr("Enterで送信・⇧Enterで改行・↑で前の指示。先頭に / でコマンドの候補（↑↓で選択・Tabで補完）。画像は貼り付け・ドロップ・左下の「＋」で添付", "Enter to send, ⇧Enter for a new line, ↑ for earlier instructions. Start with / for commands (↑↓ to select, Tab to complete). Attach images by pasting, dropping, or with + at the bottom left")
          }
          onChange={(e) => {
            update(e.target.value);
            setCaret(e.target.selectionStart ?? e.target.value.length);
          }}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart ?? 0)}
          onPaste={(e) => {
            // 画像の貼り付け（スクリーンショットのコピー等）は添付にする
            const files = Array.from(e.clipboardData.files);
            if (files.length === 0) return;
            e.preventDefault();
            void addFiles(files);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (open) {
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setDismissed(text);
                return;
              }
              if (current && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
                e.preventDefault();
                const n = matches.length;
                setSel((selIndex + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
                return;
              }
              if (current && e.key === "Tab" && !e.shiftKey) {
                e.preventDefault();
                complete(current, false);
                return;
              }
              if (current && e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                const act = enterAction(query ?? "", current);
                if (act === "send") void send();
                else complete(current, act === "complete-send");
                return;
              }
            }
            if (mOpen) {
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setDismissed(text);
                return;
              }
              if (currentAgent && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
                e.preventDefault();
                const n = agentMatches.length;
                setSel((selIndex + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
                return;
              }
              // Tab・Enter は名前を入れるだけ（送らない。続けて頼むことを書けるように）
              if (currentAgent && (e.key === "Tab" || e.key === "Enter") && !e.shiftKey) {
                e.preventDefault();
                completeMention(currentAgent);
                return;
              }
            }
            if (acceptsSuggestion(e, ghost)) {
              e.preventDefault();
              update(ghost ?? "", (ghost ?? "").length);
              return;
            }
            const el = e.currentTarget;
            const recall = activeRecall(recalls.get(runId), text);
            const dir = recallDirection(e, text, el.selectionStart, el.selectionEnd, recall !== null);
            const step = dir && stepRecall(recall, dir, text, () => promptHistory(items, sentPrompts.get(runId) ?? []));
            // いちばん古い指示で ↑ を押しても、カーソルを動かさない（続けて ↓ で戻れるように）
            if (step || (dir && recall)) e.preventDefault();
            if (step) {
              if (step.recall) recalls.set(runId, step.recall);
              else recalls.delete(runId);
              // / や @ を含む文でも候補を開かない（開くと ↑↓ が候補の選択に取られる）
              setDismissed(step.text);
              update(step.text, step.text.length);
              return;
            }
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <div className="composer-bar">
          <ComposerAddButton
            onClick={() => void pickImages()}
            title={withFiles ? tr("画像・ファイル（CSV・テキスト・PDF など）を添付（⌘V の貼り付け・ドロップでも添付できます）", "Attach images or files such as CSV, text and PDF (you can also paste with ⌘V or drop them)") : tr("画像を添付（⌘V の貼り付け・ドロップでも添付できます）", "Attach images (you can also paste with ⌘V or drop them)")}
          />
          {bar && (
            <div className="composer-lead">
              {bar.lead}
            </div>
          )}
          <span className="spacer" />
          {ghost && (
            <span className="composer-model" title={tr("次の指示の候補です。Tabで入力欄に入れます（送信はしません）", "A suggested next instruction. Press Tab to put it in the box (it isn't sent)")}>
              {tr("Tabで候補を入力", "Tab to use suggestion")}
            </span>
          )}
          <SessionControls runId={runId} modelLabel={model} disabled={blocked || working} />
          {meter}
          {/* 応答中・承認待ちで入力が空なら、送信の位置に中断（Ctrl-C）を出す。文字を入れると送信に戻る（応答中の送信はCLIが順に受ける） */}
          {bar && (working || blocked) && !canSend(text, atts, comments.length) ? (
            <StopButton onClick={bar.onStop} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")} />
          ) : (
            <SendButton onClick={() => send()} disabled={blocked || !canSend(text, atts, comments.length)} title={blocked ? tr("承認待ち・入力待ちの間は送れません", "Can't send while an approval or input is pending") : tr("送信（Enter）", "Send (Enter)")} />
          )}
          {bar?.stopExtra}
        </div>
      </div>
    </div>
  );
}
