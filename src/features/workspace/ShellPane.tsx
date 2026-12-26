// シェルペイン：セッションの作業フォルダ（worktree）でユーザーのログインシェルを開く。
// エディタやターミナルアプリを開かずに、テスト・git・開発サーバーをその場で扱うためのもの。
// ペインを閉じるとシェルも終了する（実行中のプロセスがあれば確認する）。
// エディタペイン（DEC-20261127-editor-pane）も同じ部品で表示する：ユーザーのnvim/vimを開き、閉じる前に未保存のファイルを確認する。
import { call, errorMessage } from "../../shared/api/ipc";
import { notifyOnFail } from "../../shared/notify";
import { useUi } from "../../app/navigation/store";
import { askTerminate } from "../../shared/confirm";
import { Button, Pill, StatusDot } from "../../shared/ui";
import { projectColor } from "../../shared/format";
import { TerminalView } from "../terminal/TerminalView";
import { ChangesPanel } from "../sessions/changes/ChangesPanel";
import { SideBody } from "./SideBody";
import * as L from "./layout";
import { PaneTools, type PaneCtx } from "./PaneTools";
import { copyItems } from "./copyItems";
import { openEditorFor, openShellFor, requestClosePanes } from "./actions";
import { plural, tr } from "../../shared/i18n";

export function ShellPane({ shell, info, loaded, ctx }: { shell: L.ShellRef; info: any | undefined; loaded: boolean; ctx: PaneCtx }) {
  const toast = useUi((s) => s.toast);
  const compact = ctx.compact;
  const live = !!info?.live;
  // アプリ再起動前のシェル（バックエンドが知らないID）は開き直せる
  const unknown = loaded && !info;
  const isEditor = shell.tool === "editor";
  const what = isEditor ? tr("エディタ", "Editor") : tr("シェル", "Shell");
  const reopen = () => (isEditor ? openEditorFor(shell.target, "auto", { tabId: ctx.tabId, paneId: ctx.paneId }) : openShellFor(shell.target, "auto", { tabId: ctx.tabId, paneId: ctx.paneId }));
  return (
    <div className={`run-pane shell-pane ${isEditor ? "editor-pane" : ""}`}>
      <div className="pane-head" title={`${shell.label}\n${info?.cwd ?? ""}`}>
        <div className="pane-head-row">
          <span className="proj-chip" style={{ background: projectColor(info?.projectId) }} aria-hidden="true" />
          {/* ペインの種類は詰めても消さない（何のペインか分からなくなるため） */}
          <span className="pane-kind">
            <Pill tone={isEditor ? "info" : "teal"}>
              {what}
              {!compact && info?.shell ? tr(`（${info.shell}）`, ` (${info.shell})`) : ""}
            </Pill>
          </span>
          <span className="pane-task ellipsis">
            <b>{shell.label || what}</b>
          </span>
          {info?.cwd && <span className="pane-proj ellipsis mono small">{info.cwd}</span>}
          <div className="spacer" />
          {live && info?.busy && (
            <span className="pane-state" title={isEditor ? tr("閉じる前に確認します", "You'll be asked before closing") : tr("前面で実行中のプロセス", "Foreground process")}>
              <StatusDot tone={isEditor ? "amber" : "teal"} /> {info.foreground ?? tr("実行中", "Busy")}
            </span>
          )}
          <PaneTools ctx={ctx} target={shell.target} copy={copyItems({ cwd: info?.cwd })} />
        </div>
      </div>
      {(unknown || (info && !live)) && (
        <div className="ended-bar">
          <span className="grow">
            {unknown
              ? tr("終了（アプリの再起動前）", "Exited (before the app restarted)")
              : tr(`終了${info?.exit?.exitCode !== null && info?.exit?.exitCode !== undefined ? `（コード ${info.exit.exitCode}）` : info?.exit?.signal ? `（${info.exit.signal}）` : ""}`, `Exited${info?.exit?.exitCode !== null && info?.exit?.exitCode !== undefined ? ` (code ${info.exit.exitCode})` : info?.exit?.signal ? ` (${info.exit.signal})` : ""}`)}
          </span>
          {info?.exit?.leftover > 0 && (
            <Button
              size="sm"
              variant="danger"
              onClick={async () => {
                if (!(await askTerminate())) return;
                try {
                  const r = await call<any>("shell_terminate_leftovers", { id: shell.id });
                  toast("info", tr(`${r.terminated}件に終了を送りました（識別できないものは対象外）`, `Sent terminate to ${plural(r.terminated, "process", "processes")} (unidentified ones were skipped)`));
                } catch (e) {
                  toast("error", errorMessage(e));
                }
              }}
            >
              {tr(<>残り {info.exit.leftover} を終了</>, <>Terminate {info.exit.leftover} remaining</>)}
            </Button>
          )}
          <Button size="sm" variant="primary" icon="refresh" onClick={reopen} title={tr("開き直す", "Reopen")} />
          <Button size="sm" icon="close" onClick={() => requestClosePanes(ctx.tabId, [ctx.paneId])} title={tr("閉じる", "Close")} />
        </div>
      )}
      {!unknown && <TerminalView runId={shell.id} live={live} autoFocus={ctx.focused} findable={!isEditor} />}
      {unknown && <div className="term-wrap" />}
      <div className={`statusbar ${compact ? "statusbar-compact" : ""}`}>
        <div className="sb-info">
          <span className="sb">
            <StatusDot tone={live ? "teal" : "muted"} />{" "}
            {!live ? tr("終了", "Exited") : isEditor ? (info?.unsaved > 0 ? tr(`未保存 ${info.unsaved}`, `Unsaved ${info.unsaved}`) : info?.unsaved === 0 ? tr("保存済み", "Saved") : info?.editor ?? tr("起動中", "Starting")) : info?.busy ? tr(`実行中: ${info.foreground ?? "不明"}`, `Running: ${info.foreground ?? "unknown"}`) : tr("待機中", "Idle")}
          </span>
        </div>
        <div className="sb-actions">
          {live && (
            <>
              {!isEditor && (
                <Button size="sm" icon="stop" onClick={() => notifyOnFail(call("session_stop", { runId: shell.id, mode: "interrupt" }))} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")} />
              )}
              <Button size="sm" variant="danger" onClick={() => requestClosePanes(ctx.tabId, [ctx.paneId])} title={tr(`${what}を終了してペインを閉じる (⌘W)`, `Quit ${what.toLowerCase()} and close the pane (⌘W)`)}>
                {tr("終了", "Quit")}
              </Button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

/** 右パネル（シェルにフォーカスがあるとき）：その作業フォルダの変更内容とファイル（DEC-20261221-workspace-files-tab）。 */
export function ShellSide({ shell, info }: { shell: L.ShellRef; info: any | undefined }) {
  return (
    <>
      <div className="side-target" title={info?.cwd}>
          <span className="proj-chip" style={{ background: projectColor(info?.projectId) }} aria-hidden="true" />
          <span className="ellipsis">
            <b>{shell.tool === "editor" ? tr("エディタ", "Editor") : tr("シェル", "Shell")}</b>
            <span className="dim small"> {shell.label}</span>
          </span>
      </div>
      <SideBody target={shell.target}>
        <ChangesPanel key={shell.target} workspaceId={shell.target} />
      </SideBody>
    </>
  );
}
