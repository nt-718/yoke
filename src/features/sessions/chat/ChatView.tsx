import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useUi } from "../../../app/navigation/store";
import { Button, Spinner } from "../../../shared/ui";
import { useFileLink } from "./fileLink";
import { foldedText } from "../../../shared/mdFold";
import { tr } from "../../../shared/i18n";
import { ApprovalCard } from "../approvals/ApprovalCard";
import type { PendingApproval } from "../approvals/approval";
import { ChatFind } from "../../find/ChatFind";
import { useNow } from "../activity/now";
import { NowLine } from "../activity/NowLine";
import { useFind, useFindSurface } from "../../find/store";
import { hiddenTextOf } from "./chatFindText";
import { collapsedText, groupItems } from "./toolGroups";
import { useCommentable, useCommentPaint } from "../../comments/Comments";
import { runBox } from "../../comments/store";
import { AgentsContext, AgentTray, useAgentList, type AgentsShared } from "../activity/AgentCard";
import { turnGrowth, type AgentRow } from "../activity/agentsView";
import { CtxMeter } from "../../context/CtxMeter";
import { effectiveGauge, lastCtxTokens, type ConvCtx, type CtxGauge } from "../../context/gauge";
import { useQuery } from "../../../shared/api/useQuery";
import { byItem, useBookmarkJump, useBookmarks } from "./bookmarks";
import { type Item, type Conv, type ChatBar } from "./model";
import { Composer } from "./composer/Composer";
import { renderEntries } from "./ToolGroup";
import { ChatItem } from "./ChatItem";
import { WorkAskBar } from "../../executions/ExecutionPanel";
import { BookmarkMenu } from "./BookmarkMenu";

// 会話表示（DEC-20261126-chat-view）：CLIの会話ログを、Cursor・Codexデスクトップのようなチャット形式で表示する。
// CLIは裏のPTYで動き続ける。入力は端末へ貼り付けてEnterを送る。承認・質問にはここで答えられる（DEC-20261130-chat-approvals-questions）。初回の確認などCLI固有の画面は端末表示で行う。
// 本文・出力は信頼しない表示データ：MarkdownはHTMLを解釈せず、リンクはhttp(s)だけを外部ブラウザで開く。
/**
 * prefix：送信時に本文の先頭へ添える1行（アシスタントの画面の文脈。DEC-20261128-assistant-and-proposals）。スラッシュコマンドには添えない。
 * insert：入力欄へ入れる文（送信はしない。入れたら onInserted。DEC-20261129-ai-entry-and-library）
 * wantFocus：入力欄へ移る（アシスタントを開いたとき。移ったら onFocused。DEC-20261129-prepare-diff-review）
 * composerTop：入力欄の上の「添えるもの」の並び（画像の添付と同じ行）に出すチップ（画面の文脈など）
 * input：入力欄を出すか（既定は出す）。同じ会話が隣のペインにも出ているときに、重ねた側では出さない（DEC-20261226-work-sheet）
 * onContinue・onDetails：入力欄の右下のコンテキストの内訳から「新しいセッションで続ける」「詳細」を開く（DEC-20261210-context-size-breakdown）
 */
export function ChatView({ run, live, input = true, approvals, bar, onTerminal, fallback, prefix, composerTop, insert, onInserted, wantFocus, onFocused, onContinue, onDetails, onFork, gauge: gaugeProp, onConvCtx }: { run: any; live: boolean; input?: boolean; approvals: any[]; bar?: ChatBar; onTerminal: () => void; fallback: ReactNode; prefix?: string | null; composerTop?: ReactNode; insert?: string | null; onInserted?: () => void; wantFocus?: boolean; onFocused?: () => void; onContinue?: () => void; onDetails?: () => void; onFork?: (itemId: string) => void; gauge?: CtxGauge | null; onConvCtx?: (c: ConvCtx) => void }) {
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
  const pending = approvals[0];
  if (conv && !conv.available) {
    return (
      <div className="chat chat-fallback">
        <div className="chat-note">{conv.reason || tr("会話なし", "No conversation")}</div>
        {fallback}
        {!pending && <WorkAskBar runId={runId} />}
        {bar?.status}
      </div>
    );
  }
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
      {cards.length === 0 && !pending && <WorkAskBar runId={runId} />}
      {/* 終了したセッションでは入力欄を出さない（再開・新しく起動はペイン下部の帯に出す） */}
      {live && input && <Composer runId={runId} items={items} features={run.features ?? null} model={run.modelLabel ?? null} onTerminal={onTerminal} blocked={waiting} working={working} dropRef={dropRef} prefix={prefix ?? null} top={composerTop} insert={conv?.available ? (insert ?? null) : null /* 読み込み中は入れない：この後に端末表示へ替わると、入れた文が見えなくなる */} onInserted={onInserted} wantFocus={wantFocus} onFocused={onFocused} meter={meter} bar={bar} />}
      {/* 終わったセッションでも、量の振り返りは右下に出す */}
      {!live && meter && <div className="chat-meter-row">{meter}</div>}
      {fileLink.chooser}
    </div>
    </AgentsContext.Provider>
  );
}

function lastOpenTool(items: Item[]): number {
  for (let i = items.length - 1; i >= 0; i--) if (items[i].tool && !items[i].tool!.done) return i;
  return -1;
}
