// S03 セッション（ワークスペースの1ペイン）：上部にタスク目的・CLI/モデル・branch、中央にxterm、
// 下部にcontext・usage・プロセス状態（チャット表示では入力欄の下の行へまとめる。DEC-20261212-merge-status-into-input）。右パネル（RunSide）はフォーカス中のペインのrunを表示する。
// 狭いペインでは表示モードに関係なく情報を省略する（DEC-20261202-consistent-workspace-background）。
import { memoryAsk } from "../assistant/context";
import { useAssistant } from "../assistant/store";
import { useCallback, useEffect, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { notifyOnFail } from "../../shared/notify";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { askStop, askTerminate } from "../../shared/confirm";
import { Branch, Button, Hint, Icon, KV, Modal, Pill, StatusDot } from "../../shared/ui";
import { ADAPTER, PROCESS_STATE, effectiveActivity, sessionLabel, fmtDuration, fmtPct, fmtRelative, fmtTime, fmtTokens, fmtUsd, projectColor, signalLabel, sourceLabel, tokenTotal } from "../../shared/format";
import { TerminalView } from "../terminal/TerminalView";
import * as reg from "../terminal/registry";
import { ChangesPanel } from "./changes/ChangesPanel";
import { SideBody } from "../workspace/SideBody";
import { LaunchDialog } from "../projects/LaunchDialog";
import { PaneTools, type PaneCtx, type PaneMenuItem } from "../workspace/PaneTools";
import { openViewInWorkspace, showChangeBeside } from "../workspace/actions";
import { copyText, pasteObjective } from "./objective";
import { copyItems } from "../workspace/copyItems";
import * as L from "../workspace/layout";
import { wsApply } from "../workspace/store";
import { ChatView } from "./chat/ChatView";
import type { ChatBar } from "./chat/model";
import { useRunViews, viewOf } from "./runView";
import { useWorkSheets } from "../executions/sheet";
import { WorkSheet } from "../executions/WorkSheet";
import { ActivityPanel } from "./activity/ActivityPanel";
import { RunGuidance } from "./activity/RunGuidance";
import { openRenameSession } from "./RenameSession";
import { plural, tr } from "../../shared/i18n";
import { recordedTip } from "../workspace/place";
import { FavoriteToggle } from "../tasks/FavoriteToggle";
import { ctxLevel, ctxText, effectiveGauge, type ConvCtx, type CtxGauge } from "../context/gauge";
import { ContinueDialog } from "../context/ContinueDialog";
import { ForkDialog } from "../context/ForkDialog";
import type { ContinuationAdapter } from "../context/continuation";
import { RunContext } from "../context/RunContext";
import { MainTestNotice, TerminalButton, useMainTestActions, useMainTests } from "./changes/mainTest";
import { openShellBeside } from "../workspace/actions";

export const LIVE_STATES = ["starting", "running", "stopping"];

export function RunPane({ run: r, attention, ctx }: { run: any; attention: any[]; ctx: PaneCtx }) {
  const navigate = useUi((s) => s.navigate);
  const toast = useUi((s) => s.toast);
  const [confirmForce, setConfirmForce] = useState(false);
  const [launch, setLaunch] = useState<null | { resumeSessionId?: string }>(null);
  // 起動の詳細（DEC-20261205-right-panel-and-changes-pane：右パネルのタブから「⋯」→「詳細」へ移した）
  const [infoOpen, setInfoOpen] = useState(false);
  const [ctxOpen, setCtxOpen] = useState(false);
  const [activityOpen, setActivityOpen] = useState(false);
  // 新しいセッションで続ける（DEC-20261205-continue-in-new-session）
  const [continueOpen, setContinueOpen] = useState<ContinuationAdapter | null>(null);
  const [forkItem, setForkItem] = useState<string | null>(null);
  const live = LIVE_STATES.includes(r.processState);
  const act = effectiveActivity(r.processState, r.activityState);
  const approvals = attention.filter((a) => a.kind === "approval" || a.kind === "input");
  const errors = attention.filter((a) => a.kind === "error");
  // ctx の値は、状態行と入力欄の円で同じものを使う：status line の値、なければ会話ログの量（Codex。DEC-20261212-same-context-value）。
  // 会話ログの量はチャット表示（ChatView）が読んで知らせる。端末表示に替えても、最後に知った値を使う
  const [convCtx, setConvCtx] = useState<(ConvCtx & { runId: string }) | null>(null);
  const reportConvCtx = useCallback((c: ConvCtx) => setConvCtx({ ...c, runId: r.runId }), [r.runId]);
  const known = convCtx?.runId === r.runId ? convCtx : null;
  const ctxGauge = effectiveGauge(r.context, known?.tokens, known?.window);
  // 会話の量の目安（DEC-20261205-context-gauge-warning）。超えたら ctx の色を変える
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const warnTokens = Number(settings.data?.contextWarnTokens ?? 200_000);
  const ctxTone = ctxLevel(ctxGauge, warnTokens);
  const total = tokenTotal(r.usage?.tokens);
  const compact = ctx.compact;
  const stateTone = approvals.length ? "amber" : act.tone;
  const stateLabel = approvals.length ? tr("承認待ち", "Needs approval") : act.label;
  const procLabel: string = PROCESS_STATE[r.processState]?.label ?? r.processState;
  // 本線で試す（DEC-20261203-try-on-main-clone・DEC-20261212-shell-beside-chat）：ターミナルのボタンの▾と、持ち込み中の帯
  const mainTests = useMainTests(`run:${r.runId}`);
  const mtActions = useMainTestActions(`run:${r.runId}`, mainTests.reload);
  const activeTests = (mainTests.data ?? []).filter((m) => m.active);
  // 再開できるかは Rust が能力から決めた値（DEC-20261212-feature-based-ui）
  const canResume = !live && !!r.features?.resume;
  const stop = async (mode: "interrupt" | "graceful" | "force") => {
    try {
      await call("session_stop", { runId: r.runId, mode });
      if (mode !== "interrupt") toast("info", mode === "force" ? tr("強制終了を送りました", "Sent force quit") : tr("停止を要求しました（中断→猶予→終了）", "Stop requested (interrupt → grace period → terminate)"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  // チャット表示（会話ログ）と端末表示の切替（DEC-20261126-chat-view）。⌃` でフォーカス中のペインを切り替える
  const views = useRunViews((s) => s.views);
  const setView = useRunViews((s) => s.setView);
  const view = viewOf(views, r.runId, r.adapter);
  const showTerminal = () => {
    setView(r.runId, "term");
    requestAnimationFrame(() => reg.focus(r.runId));
  };
  const showChat = () => setView(r.runId, "chat");
  const sheet = useWorkSheets((s) => !!s.open[r.runId]);
  useEffect(() => {
    if (!ctx.focused || sheet) return;
    const h = () => (view === "chat" ? showTerminal() : showChat());
    window.addEventListener("yoke:toggle-run-view", h);
    return () => window.removeEventListener("yoke:toggle-run-view", h);
  });
  const taskView: L.ViewRef = { type: "task", taskId: r.taskId, label: r.taskTitle, projectId: r.projectId, projectName: r.projectName };
  const objective: string = r.taskObjective?.trim() ?? "";
  // タスク詳細・依頼文の操作は「⋯」メニューにまとめる（ヘッダーにボタン・依頼文の行は出さない。DEC-20261127-less-screen-duplication）
  const menuExtra: PaneMenuItem[] = [
    { label: tr("名前", "Rename"), icon: "profile", hint: r.sessionTitle ?? undefined, onClick: () => openRenameSession(r) },
    { label: tr("メモリに残す", "Save to memory"), icon: "memory", title: tr("アシスタントの入力欄に依頼を入れます（送信はあなたが行います）", "Puts a request in the assistant's input (you send it)"), onClick: () => useAssistant.getState().ask(memoryAsk({ projectId: r.projectId, taskId: r.taskId, runId: r.runId })) },
    { label: tr("タスク", "Task"), icon: "file", onClick: () => navigate({ screen: "task", id: r.taskId }) },
    { label: tr("タスクを右に分割", "Split task right"), icon: "split-row", onClick: () => openViewInWorkspace(taskView, "row", ctx) },
    { label: tr("新しいセッションで続ける", "Continue in a new session"), icon: "plus", title: tr("会話が長くなったら、引き継ぎメモで区切って続けます", "When the conversation grows long, break it with a handoff note and continue"), onClick: () => setContinueOpen(r.adapter) },
    { label: r.adapter === "claude_code" ? tr("Codexで続ける", "Continue with Codex") : tr("Claude Codeで続ける", "Continue with Claude Code"), icon: "refresh", onClick: () => setContinueOpen(r.adapter === "claude_code" ? "codex" : "claude_code") },
    // 活動履歴は右パネルのタブから移した（DEC-20261206-activity-history-in-menu。チャットと重なるため、要るときだけ開く）
    { label: tr("活動履歴", "Activity"), icon: "history", title: tr("依頼ごとのツールの呼び出し・承認を待った時間・所要時間", "Tool calls, time spent waiting for approval, and duration for each request"), onClick: () => setActivityOpen(true) },
    { label: tr("詳細", "Details"), icon: "eye", title: tr("作業フォルダ・起動の引数・PID・連携", "Working folder, launch arguments, PID, integrations"), onClick: () => setInfoOpen(true) },
    ...(live && objective ? [{ label: tr("頼むことを端末へ入力", "Type the request into the terminal"), icon: "terminal", title: tr("Enterは送りません", "Doesn't press Enter"), onClick: () => void pasteObjective(r.runId) }] : []),
    ...(objective ? [{ label: tr("頼むことをコピー", "Copy the request"), icon: "copy", onClick: () => copyText(objective) }] : []),
    ...(live ? [{ label: tr("停止", "Stop"), icon: "stop", danger: true, title: tr("CLIを終了します", "Quits the CLI"), onClick: async () => { if (await askStop(r)) await stop("graceful"); } }] : []),
  ];
  const go = (e: React.MouseEvent, screen: "project" | "task", id: string) => {
    e.preventDefault();
    navigate({ screen, id });
  };
  // 下の帯の部品。チャット表示で入力欄があるときは、入力欄の下の行へまとめる（DEC-20261212-merge-status-into-input）
  const viewToggle = (
    <div className="view-toggle" role="group" aria-label={tr("表示", "View")}>
      <button className={view === "chat" ? "on" : ""} aria-pressed={view === "chat"} onClick={showChat} title={tr("チャット表示（⌃`で切替）", "Chat view (⌃` to toggle)")} aria-label={tr("チャット", "Chat")}>
        <Icon name="chat" size={14} />
      </button>
      <button className={view === "term" ? "on" : ""} aria-pressed={view === "term"} onClick={showTerminal} title={tr("端末表示（⌃`で切替）", "Terminal view (⌃` to toggle)")} aria-label={tr("端末", "Terminal")}>
        <Icon name="term" size={14} />
      </button>
    </div>
  );
  const stateTitle = `${stateLabel}\n` + tr(`取得元: ${sourceLabel(r.activitySource) || "—"}\n理由: ${r.activityReason ?? "—"}\n更新: ${fmtTime(r.activityUpdatedAt)}`, `Source: ${sourceLabel(r.activitySource) || "—"}\nReason: ${r.activityReason ?? "—"}\nUpdated: ${fmtTime(r.activityUpdatedAt)}`);
  const stateItem = (
    <span className="sb" title={stateTitle}>
      <StatusDot tone={stateTone} /> <span className="sb-label">{stateLabel}</span>
    </span>
  );
  // チャットでは、承認・入力待ちの間は入力欄のすぐ上に承認カード（か帯）が出る。同じ言葉を並べず点だけにする（DEC-20261223-group-sidebar-sessions）
  const chatStateItem = approvals.length ? (
    <span className="sb" title={stateTitle}>
      <StatusDot tone={stateTone} /> <span className="sr-only">{stateLabel}</span>
    </span>
  ) : (
    stateItem
  );
  // プロセスの状態は、稼働中以外で活動状態と表示が違うときだけ出す（終了コードは終了の帯に出す）
  const procItem = procLabel !== stateLabel && r.processState !== "running" && (
    <span className="sb" title={tr("プロセスの状態", "Process state")}>
      {procLabel}
      {r.exitSignal && <span className="dim">{tr(<>（{signalLabel(r.exitSignal)}）</>, <> ({signalLabel(r.exitSignal)})</>)}</span>}
    </span>
  );
  const tokText = total !== null ? fmtTokens(total) : r.usage?.status === "partial" ? tr("一部", "partial") : "—";
  const tokTitle = r.usage?.reason ?? tr("OpenTelemetryの実測（入力・キャッシュ・出力）", "Measured with OpenTelemetry (input, cache, output)");
  const costText = r.usage?.costUsd !== null && r.usage?.costUsd !== undefined ? fmtUsd(r.usage.costUsd) : r.cliCost ? fmtUsd(r.cliCost.usd) : "—";
  const costTitle = tr("CLI報告の推定費用。確定請求ではありません", "Estimated cost reported by the CLI. Not a final bill");
  const elapsed = fmtDuration(r.startedAt, r.endedAt);
  const forceButton = r.processState === "stopping" && (
    <Button size="sm" variant="danger" onClick={() => setConfirmForce(true)}>
      {tr("強制終了", "Force Quit")}
    </Button>
  );
  const statusbar = (
    <div className={`statusbar ${compact ? "statusbar-compact" : ""}`}>
      <div className="sb-info">
        {viewToggle}
        {stateItem}
        {procItem}
        {!compact && (
          <span className="sb dim" title={tr("CLI・モデル", "CLI and model")}>
            {ADAPTER[r.adapter]}
            {r.modelLabel ? ` · ${r.modelLabel}` : ""}
          </span>
        )}
        {ctxTone === "ok" ? (
          <span className="sb ctx-ok" title={ctxTitle(r, ctxGauge, warnTokens)}>
            ctx {ctxText(ctxGauge, compact)}
          </span>
        ) : (
          // 目安を超えたら、押して新しいセッションで続けられる（DEC-20261205-continue-in-new-session）
          <button className={`sb sb-btn ctx-${ctxTone}`} title={`${ctxTitle(r, ctxGauge, warnTokens)}\n${tr("押すと新しいセッションで続けます", "Click to continue in a new session")}`} onClick={() => setContinueOpen(r.adapter)}>
            ctx {ctxText(ctxGauge, compact)}
          </button>
        )}
        <span className="sb sb-opt" title={tokTitle}>
          tok {tokText}
        </span>
        <span className="sb" title={costTitle}>
          {compact ? "" : tr("推定 ", "est. ")}
          {costText}
        </span>
        {!compact && <span className="sb dim" title={tr("経過", "Elapsed")}>{elapsed}</span>}
      </div>
      <div className="sb-actions">
        {live ? (
          <>
            <Button size="sm" icon="stop" onClick={() => stop("interrupt")} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")} />
            {forceButton}
          </>
        ) : null}
      </div>
    </div>
  );
  // チャット表示で稼働中：帯を出さず、入力欄の下の行へ切替・状態・経過・中断を入れる。
  // tok と推定費用は ctx の円の内訳へ。入力欄が出ない間（会話ログがまだない）は ChatView が帯をそのまま出す
  const chatBar: ChatBar | undefined =
    view === "chat" && live
      ? {
          lead: (
            <>
              {viewToggle}
              {chatStateItem}
              {procItem}
              <span className="sb dim cb-opt" title={tr("経過", "Elapsed")}>
                {elapsed}
              </span>
            </>
          ),
          usage: [
            { label: tr("トークン", "Tokens"), value: tokText, title: tokTitle },
            { label: tr("推定費用", "Estimated cost"), value: costText, title: costTitle },
          ],
          onStop: () => stop("interrupt"),
          stopExtra: forceButton || null,
          status: statusbar,
        }
      : undefined;
  return (
    <div className="run-pane">
      <div className="pane-head" title={`${r.sessionTitle ? tr(`${r.sessionTitle}（${r.taskTitle}）`, `${r.sessionTitle} (${r.taskTitle})`) : r.taskTitle}${r.agentName ? tr(`\nエージェント: ${r.agentIcon ? `${r.agentIcon} ` : ""}${r.agentName}`, `\nAgent: ${r.agentIcon ? `${r.agentIcon} ` : ""}${r.agentName}`) : ""}\n${r.projectName} / ${r.branch ?? tr("branch不明", "unknown branch")}\n${ADAPTER[r.adapter]}${r.modelLabel ? tr(`・${r.modelLabel}`, ` · ${r.modelLabel}`) : ""}\n${r.cwd}`}>
        <div className="pane-head-row">
          <span className="proj-chip" style={{ background: projectColor(r.projectId) }} aria-hidden="true" />
          {/* お気に入りのタスク（DEC-20261205-favorite-tasks）は見出しにも★。押すと外す */}
          {r.taskFavoriteAt && <FavoriteToggle taskId={r.taskId} on />}
          <a href="#" className="pane-task ellipsis" onClick={(e) => go(e, "task", r.taskId)}>
            <b>{sessionLabel(r)}</b>
          </a>
          {r.forkedFromRunId && <Button size="sm" icon="fork" title={tr("分岐元のチャットを開く", "Open the source chat")} onClick={() => wsApply(ws => L.openRun(ws, r.forkedFromRunId))} />}
          {/* 作業フォルダ（テーマ）の名前と今のブランチ。作成時から変わったブランチはホバーで作成時の値も出す（DEC-20261205-show-branch-and-folder） */}
          {r.unitSlug && (
            <span className="pane-unit ellipsis" title={tr(`作業フォルダ: ${r.unitSlug}`, `Working folder: ${r.unitSlug}`)}>
              {r.unitSlug}
            </span>
          )}
          {r.branch && (
            <span className="pane-branch ellipsis" title={r.branchRecorded ? `${r.branch}\n${recordedTip(r.branchRecorded)}` : r.branch}>
              <Branch>{r.branch}</Branch>
            </span>
          )}
          <div className="spacer" />
          <TerminalButton ctx={ctx} runId={r.runId} tests={mainTests.data ?? []} actions={mtActions} onOpen={mainTests.reload} />
          <PaneTools ctx={ctx} target={`run:${r.runId}`} extra={menuExtra} copy={copyItems(r)} />
        </div>
        {/* このセッションが従っているもの：今やること・知識・スキル・指示ファイル（DEC-20261212-show-effective-instructions） */}
        <RunGuidance runId={r.runId} title={sessionLabel(r)} />
      </div>
      {/* 任せた作業の会話では、この上に進み具合を重ねる（DEC-20261226-work-sheet）。重ねている間、後ろの会話は動いたまま、操作だけを受けない */}
      <div className="run-stage">
        <div className="run-body" inert={sheet}>
          {activeTests.map((m) => (
            <MainTestNotice
              key={m.repo ?? ""}
              m={m}
              busy={mtActions.busy}
              onStart={() => mtActions.start(m)}
              onEnd={(forget) => mtActions.end(m, forget)}
              onShell={m.isMain ? undefined : () => {
                wsApply((ws) => L.focusPane(ws, ctx.tabId, ctx.paneId));
                void openShellBeside(m.shellTarget);
              }}
            />
          ))}
          {view === "term" &&
            approvals.map((a) => (
              <div key={a.id} className="approval approval-compact" role="alert">
                <Icon name="alert" size={14} />
                <span className="approval-compact-text ellipsis" title={`${a.summary}\n${fmtRelative(a.createdAt)}${a.weak ? tr("・通知由来（推定）", " · from a notification (estimated)") : ""}`}>
                  <b>{a.kind === "approval" ? tr("承認待ち", "Needs approval") : tr("入力待ち", "Needs input")}</b> {a.summary}
                </span>
                <Button size="sm" variant="amber" icon="term" onClick={() => reg.focus(r.runId)} title={tr("端末で答える", "Answer in the terminal")} />
                <button className="iconbtn" title={tr("消す（承認はされません）", "Dismiss (doesn't approve)")} aria-label={tr("消す", "Dismiss")} onClick={() => notifyOnFail(call("attention_dismiss", { id: a.id }))}>
                  <Icon name="close" size={12} />
                </button>
              </div>
            ))}
          {errors.map((a) => (
            <div key={a.id} className="notice notice-amber row pane-notice">
              <Icon name="alert" /> <span className="grow ellipsis" title={a.summary}>{a.summary}</span>
              {(a.nativeRequestId === "process:leftover" || a.nativeRequestId === "process:orphan") && (
                <Button
                  size="sm"
                  variant="danger"
                  onClick={async () => {
                    if (!(await askTerminate())) return;
                    try {
                      const res = await call<any>("run_terminate_leftovers", { runId: r.runId });
                      toast("info", tr(`${res.terminated}件に終了を送りました（識別できないものは対象外）`, `Sent terminate to ${plural(res.terminated, "process", "processes")} (unidentified ones were skipped)`));
                    } catch (e) {
                      toast("error", errorMessage(e));
                    }
                  }}
                >
                  {tr("残りを終了", "Terminate remaining")}
                </Button>
              )}
              <button className="iconbtn" title={tr("消す", "Dismiss")} aria-label={tr("消す", "Dismiss")} onClick={() => notifyOnFail(call("attention_dismiss", { id: a.id }))}>
                <Icon name="close" size={12} />
              </button>
            </div>
          ))}
          {view === "chat" ? (
            <ChatView run={r} live={live} approvals={approvals} bar={chatBar} onTerminal={showTerminal} fallback={<TerminalView runId={r.runId} live={live} autoFocus={ctx.focused} />} onContinue={() => setContinueOpen(r.adapter)} onDetails={() => setCtxOpen(true)} onFork={setForkItem} gauge={ctxGauge ?? null} onConvCtx={reportConvCtx} />
          ) : (
            <TerminalView runId={r.runId} live={live} autoFocus={ctx.focused} />
          )}
          {!live && (
            <div className="ended-bar" role="status">
              <span className="grow">
                {r.processState === "lost"
                  ? tr("切断（アプリの再起動前）", "Lost (before the app restarted)")
                  : `${PROCESS_STATE[r.processState]?.label ?? tr("終了", "Exited")}${r.exitCode !== null && r.exitCode !== undefined ? tr(`（コード ${r.exitCode}）`, ` (code ${r.exitCode})`) : ""}`}
              </span>
              {canResume && (
                <Button size="sm" variant="primary" icon="play" onClick={() => setLaunch({ resumeSessionId: r.sessionId })} title={tr("再開（同じ会話・同じ作業フォルダ）", "Resume (same conversation and working folder)")} />
              )}
              <Button size="sm" icon="plus" onClick={() => setLaunch({})} title={tr("新規（新しい会話）", "New (a new conversation)")} />
            </div>
          )}
          {!chatBar && statusbar}
        </div>
        <WorkSheet runId={r.runId} title={r.taskTitle} focused={ctx.focused} asking={approvals.length > 0} />
      </div>
      {mtActions.modal}
      {confirmForce && (
        <Modal
          title={tr("強制終了しますか？", "Force quit?")}
          onClose={() => setConfirmForce(false)}
          footer={
            <>
              <Button onClick={() => setConfirmForce(false)}>{tr("キャンセル", "Cancel")}</Button>
              <Button
                variant="danger"
                onClick={async () => {
                  setConfirmForce(false);
                  await stop("force");
                }}
              >
                {tr("強制終了", "Force Quit")}
              </Button>
            </>
          }
        >
          <p>{tr("CLIは保存処理を行えません。", "The CLI won't be able to save its state.")}</p>
        </Modal>
      )}
      {continueOpen && <ContinueDialog run={r} initialAdapter={continueOpen} onClose={() => setContinueOpen(null)} onLaunched={(runId) => wsApply((ws) => L.setPaneRun(ws, ctx.tabId, ctx.paneId, runId))} />}
      {forkItem && <ForkDialog key={`${r.runId}:${forkItem}`} run={r} itemId={forkItem} onClose={() => setForkItem(null)} onLaunched={(runId) => wsApply(ws => {
        const at = L.locateRun(ws, r.runId);
        return at ? L.splitPane(ws, at.tabId, at.paneId, "row", runId) : L.openRun(ws, runId, "tab");
      })} />}
      {activityOpen && (
        <Modal title={tr(`活動履歴：${sessionLabel(r)}`, `Activity: ${sessionLabel(r)}`)} onClose={() => setActivityOpen(false)} wide>
          <ActivityPanel runId={r.runId} live={live} />
        </Modal>
      )}
      {ctxOpen && (
        <Modal title={tr(`コンテキスト：${sessionLabel(r)}`, `Context: ${sessionLabel(r)}`)} onClose={() => setCtxOpen(false)} wide>
          <RunContext runId={r.runId} analysis />
        </Modal>
      )}
      {infoOpen && (
        <Modal title={tr(`詳細：${sessionLabel(r)}`, `Details: ${sessionLabel(r)}`)} onClose={() => setInfoOpen(false)} wide>
          <InfoPanel r={r} />
        </Modal>
      )}
      {launch && (
        <LaunchDialog
          task={{ id: r.taskId, projectId: r.projectId, title: r.taskTitle, objective: r.taskObjective }}
          resumeSessionId={launch.resumeSessionId}
          // 再開は同じ作業フォルダで（Claude Codeの会話は作業フォルダごとに保存される。DEC-20261201-resume-interrupted-sessions）
          defaultUnitId={r.unitId ?? undefined}
          onClose={() => setLaunch(null)}
          onLaunched={(runId) => wsApply((ws) => L.setPaneRun(ws, ctx.tabId, ctx.paneId, runId))}
        />
      )}
    </div>
  );
}

/**
 * 右パネル：フォーカス中のペインのrunの変更（一覧と Git の操作）と、作業フォルダのファイル（「変更｜ファイル」で切り替え。DEC-20261221-workspace-files-tab）。
 * 差分は狭いパネルでは読みにくいので、ファイルを押すとセッションの右の「変更」ペインで見せる。
 * 起動の詳細（cwd・引数・PID など）はペインの「⋯」→「詳細」へ（DEC-20261205-right-panel-and-changes-pane）、活動履歴は「⋯」→「活動履歴」へ（DEC-20261206-activity-history-in-menu）移した。
 */
export function RunSide({ r }: { r: any }) {
  return (
    <>
      <div className="side-target" title={r.cwd}>
          <span className="proj-chip" style={{ background: projectColor(r.projectId) }} aria-hidden="true" />
          <span className="ellipsis">
            <b>{sessionLabel(r)}</b>
            <span className="dim small">
              {" "}
              {r.projectName}
              {r.branch ? ` · ${r.branch}` : ""}
            </span>
          </span>
      </div>
      <SideBody target={`run:${r.runId}`}>
        <ChangesPanel
          key={r.runId}
          workspaceId={`run:${r.runId}`}
          onPick={(selection) => showChangeBeside(r.runId, { target: `run:${r.runId}`, label: sessionLabel(r), projectId: r.projectId, projectName: r.projectName }, selection)}
        />
      </SideBody>
    </>
  );
}

/** ctx のホバー：今の量・割合・窓、起動時と最大、圧縮の回数、目安（DEC-20261205-context-estimate-and-measure/DEC-20261205-context-gauge-warning） */
function ctxTitle(r: any, g: CtxGauge, warnTokens: number): string {
  const lines = [tr("今の会話の量（文脈に入っているトークン）。累積のトークンではありません", "The current conversation's size (tokens in the context). Not cumulative tokens")];
  if (g) lines.push(tr(`${fmtTokens(g.usedTokens ?? null)}・${fmtPct(g.usedPercentage)}／${fmtTokens(g.windowSize ?? null)}`, `${fmtTokens(g.usedTokens ?? null)} · ${fmtPct(g.usedPercentage)} of ${fmtTokens(g.windowSize ?? null)}`));
  if (r.ctxFirstTokens != null) lines.push(tr(`起動時 ${fmtTokens(r.ctxFirstTokens)}・最大 ${fmtTokens(r.ctxPeakTokens)}・圧縮 ${r.ctxCompactions ?? 0}回`, `At start ${fmtTokens(r.ctxFirstTokens)} · peak ${fmtTokens(r.ctxPeakTokens)} · ${plural(r.ctxCompactions ?? 0, "compaction")}`));
  if (warnTokens > 0) lines.push(tr(`目安 ${fmtTokens(warnTokens)}（設定）`, `Guide ${fmtTokens(warnTokens)} (Settings)`));
  return lines.join("\n");
}

function InfoPanel({ r }: { r: any }) {
  const d = useQuery(["runs"], () => call<any>("integration_diagnose", { runId: r.runId }), [r.runId]);
  const integ = r.integration ?? {};
  return (
    <div className="col">
      <KV
        items={[
          ["cwd", <span className="mono small">{r.cwd}</span>],
          [tr("引数", "Arguments"), <span className="mono small">{(r.argvPublic ?? []).join(" ")}</span>],
          ["PID", r.pid ?? "—"],
          ["native session", r.nativeSessionId ? <span className="mono small">{r.nativeSessionId}</span> : <span className="dim">{tr("未取得", "Not available")}</span>],
          [tr("比較基準", "Compared with"), <span className="mono small">{r.baseRef} {(r.baseCommit ?? "").slice(0, 10)}</span>],
          [tr("開始", "Started"), fmtTime(r.startedAt)],
          [tr("終了", "Ended"), fmtTime(r.endedAt)],
        ]}
      />
      <h3>{tr("連携", "Integration")}</h3>
      <div className="row row-wrap">
        <Pill tone={(integ.hooksRegistered ?? []).length ? "teal" : "muted"}>hooks</Pill>
        <Pill tone={["wrap", "new"].includes(integ.statuslineMode) ? "teal" : "muted"}>status line: {integ.statuslineMode ?? "off"}</Pill>
        <Pill tone={integ.telemetry === "on" ? "teal" : "muted"}>OTel: {integ.telemetry ?? "off"}</Pill>
      </div>
      {d.data && (
        <>
          <KV
            items={[
              ["hooks", d.data.hookEvents],
              ["status line", d.data.statuslineEvents],
              [tr("usage系列", "usage series"), `${d.data.usageSeries}`],
            ]}
          />
          {(d.data.hints ?? []).map((h: string, i: number) => (
            <div key={i} className="notice small">
              {h}
            </div>
          ))}
        </>
      )}
      {r.usage?.tokens && (
        <>
          <h3>{tr("トークン", "Tokens")}</h3>
          <KV
            items={[
              [tr("入力", "Input"), fmtTokens(r.usage.tokens.categories.inputUncached)],
              [tr("キャッシュ読取", "Cache read"), fmtTokens(r.usage.tokens.categories.cacheRead)],
              [tr("キャッシュ書込", "Cache write"), fmtTokens(r.usage.tokens.categories.cacheWrite)],
              [tr("出力", "Output"), fmtTokens(r.usage.tokens.categories.outputTotal)],
              [tr("入力全体", "Total input"), `${fmtTokens(r.usage.tokens.derived.inputTotal)}${r.usage.tokens.derived.inputTotalDerived ? tr("（導出）", " (derived)") : ""}`],
              [tr("合計", "Total"), fmtTokens(r.usage.tokens.derived.total)],
            ]}
          />
        </>
      )}
      {r.cliCost && <KV items={[[<Hint text={tr("status line の値。OpenTelemetry の値とは合算しません", "From the status line. Not added to the OpenTelemetry values")}>{tr("推定費用", "Estimated cost")}</Hint>, fmtUsd(r.cliCost.usd)]]} />}
      <RunContext runId={r.runId} />
    </div>
  );
}
