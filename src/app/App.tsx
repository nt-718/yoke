import { useNotifications } from "../shared/notifications/store";
import { useEffect, useState, type CSSProperties } from "react";
import { listen } from "@tauri-apps/api/event";
import { useUi } from "./navigation/store";
import { call, onDomainChanged } from "../shared/api/ipc";
import { useQuery } from "../shared/api/useQuery";
import { parseLangPref, setLang, tr } from "../shared/i18n";
import { markDetached, setTerminalFont, setTerminalOptionAsMeta, setTerminalTheme } from "../features/terminal/registry";
import { appearanceFromSettings, applyAppearanceToDocument, systemPrefersLight } from "../shared/theme/theme";
import { terminalTheme } from "../shared/theme/palette";
import { type QuitBlocker } from "./quit";
import { onHotkey } from "../features/workspace/hotkey";
import { InterruptedBar } from "../features/workspace/InterruptedBar";
import { Workspace } from "../features/workspace/Workspace";
import { clearPaneNav, useWorkspace, wsApply } from "../features/workspace/store";
import * as WL from "../features/workspace/layout";
import { runWsCommand, type WsCommand } from "../features/workspace/actions";
import { readLastRoute } from "./navigation/lastScreen";
import { RenameSessionHost } from "../features/sessions/RenameSession";
import { FilePickerHost } from "../features/viewer/FilePicker";
import { ControlConfirmHost } from "../features/control/ControlConfirm";
import { ConfirmHost } from "../shared/confirm";
import { handleScreenRequest, watchInput } from "../features/control/screen";
import type { ScreenRequest } from "../features/control/screenModel";
import { NewWork } from "../features/projects/NewWork";
import { ContextMenuHost } from "./ContextMenu";
import { HintHost } from "../features/hints/Hints";
import { CommentHost } from "../features/comments/Comments";
import { AssistantPanel } from "../features/assistant/AssistantPanel";
import { useAssistant } from "../features/assistant/store";
import { useSuspendedPanel } from "../features/workspace/panels";
import { reopenWindows, startMainWindow } from "../features/workspace/windows";
import { NavRail, Nav } from "./navigation/Sidebar";
import { StatusLine } from "./window/StatusLine";
import { Palette } from "./palette/CommandPalette";
import { KeyHelp } from "./shortcuts/KeyHelp";
import { useUnsaved, QuitDialog } from "./window/QuitDialog";
import { waitingWork } from "../features/executions/active";
import { openWorkOfTask } from "../features/executions/sheet";
import { useActiveWork } from "../features/executions/useActive";
import { useShortcuts } from "./shortcuts/useShortcuts";

export function App() {
  const { navigate, setMode, paletteOpen, paletteMode, setPalette, helpOpen, setHelp, sidebarOpen, sidebarWidth, toast, newWork, closeNewWork } = useUi();
  const { toasts, dismissToast } = useNotifications();
  const [quitBlockers, setQuitBlockers] = useState<QuitBlocker[] | null>(null);
  const showcmd = useShortcuts();
  const unsaved = useUnsaved();
  const assistantOpen = useAssistant((s) => s.open);
  // 幅が足りないときは右パネルとどちらか一方だけを出す（DEC-20261206-narrow-window-panels）。隠す間も中身は残す
  const assistantSuspended = useSuspendedPanel() === "assistant";
  const assistantWidth = useAssistant((s) => s.width);
  useEffect(() => {
    // 件数だけをホストへ渡す（未保存があれば⌘Qで確認を出す。本文は渡さない）
    call("ui_set_unsaved_drafts", { count: unsaved.length }).catch(() => {});
  }, [unsaved.length]);
  const info = useQuery(["settings", "runs"], () => call("app_info"), []);
  const settings = useQuery(["settings"], () => call("settings_get"), []);
  const attention = useQuery(["attention", "runs"], () => call<any[]>("attention_list", { includeClosed: false }), []);
  const work = useActiveWork();

  useEffect(() => {
    // 初回起動（CLIをまだ一度も検出していない）なら、作業開始の前に検出しておく
    if (!info.data?.mode) return;
    call<any[]>("agent_list")
      .then((list) => (list.length === 0 ? call("agent_detect") : null))
      .catch(() => {});
  }, [info.data?.mode]);

  // 表示言語（DEC-20261130-english-support）：設定とmacOSの言語から本体が決める。変わると画面全体を描き直す
  useEffect(() => {
    if (info.data?.lang) setLang(parseLangPref(info.data.lang) === "en" ? "en" : "ja");
  }, [info.data?.lang]);

  useEffect(() => {
    if (!info.data?.mode) return;
    setMode(info.data.mode);
    // 空の配置を読むと「最後の画面」がワークスペースに書き換わるので、先に読む
    const { screen } = readLastRoute();
    // タブ・分割の配置はモード別に保存している（デモの配置を実データへ持ち込まない）
    useWorkspace.getState().load(info.data.mode, info.data.dataDir);
    // タブが1つもなければ、最後に開いていたページ（初回はダッシュボード）を開く（DEC-20261203-everything-in-tabs）。
    // タブを全部閉じて終わったときは開かず、ペンギンの遊び場から始める（DEC-20261224-penguin-playground）
    if (useWorkspace.getState().ws.tabs.length === 0 && WL.isPageScreen(screen)) wsApply((w) => WL.placePage(w, WL.pageView(screen)));
    // 前回の別ウィンドウ（DEC-20261218-tab-windows）を同じ位置に開き直す
    reopenWindows();
  }, [info.data?.mode, info.data?.dataDir, setMode]);

  // 別ウィンドウ（DEC-20261218-tab-windows）からの知らせ（中身の変化・閉じた・位置）を受ける
  useEffect(() => startMainWindow(), []);

  // 配色（DEC-20261127-light-and-system-theme）・デザインと背景透過（DEC-20261128-color-themes-and-transparency）：設定がシステムに合わせるなら、macOSの外観の変更にも追従する
  const sd = settings.data;
  const look = sd ? JSON.stringify([sd.theme, sd.palette, sd.windowTransparent, sd.windowOpacity, sd.windowBlur, sd.windowTitleBarHidden]) : null;
  useEffect(() => {
    if (!sd) return;
    useUi.getState().setTitleBarHidden(sd.windowTitleBarHidden !== false);
    const apply = () => {
      const a = appearanceFromSettings(sd, systemPrefersLight());
      applyAppearanceToDocument(a);
      setTerminalTheme(terminalTheme(a.palette, a.mode, a.transparency.enabled));
    };
    // ウィンドウ（タイトルバー・背景色・透過とぼかし）も合わせる。システムに合わせるときは外観をmacOSに任せる
    call("ui_apply_appearance").catch(() => {}).finally(apply);
    const mq = window.matchMedia?.("(prefers-color-scheme: light)");
    const onSystem = () => {
      apply();
      call("ui_apply_appearance").catch(() => {});
    };
    mq?.addEventListener("change", onSystem);
    return () => mq?.removeEventListener("change", onSystem);
  }, [look]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const s = settings.data;
    if (!s) return;
    setTerminalFont(Number(s.terminalFontSize ?? 13), String(s.terminalFontFamily ?? "SF Mono, Menlo, Monaco, monospace"), Boolean(s.terminalScreenReader));
    setTerminalOptionAsMeta(s.terminalOptionAsMeta === true);
    document.documentElement.style.fontSize = `${13 * Number(s.uiScale ?? 1)}px`;
    document.body.style.zoom = String(Number(s.uiScale ?? 1));
  }, [settings.data]);

  // ページのペイン（DEC-20261203-pages-in-tabs）の外を押したら、ペインの中でのページ移動の対象を外す（ペインの中では、この後でペインが付け直す）
  useEffect(() => {
    const h = () => clearPaneNav();
    window.addEventListener("pointerdown", h, true);
    window.addEventListener("keydown", h, true);
    return () => {
      window.removeEventListener("pointerdown", h, true);
      window.removeEventListener("keydown", h, true);
    };
  }, []);

  // マウスの戻る・進むボタン（ボタン4・5）で前のページへ。モーダルが開いているときは動かない
  useEffect(() => {
    const h = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      if (document.querySelector(".modal")) return;
      const ui = useUi.getState();
      if (e.button === 3) ui.back();
      else ui.forward();
    };
    window.addEventListener("mouseup", h);
    return () => window.removeEventListener("mouseup", h);
  }, []);

  useEffect(() => {
    const offs = [
      listen<{ runId: string | null }>("navigate:run", (e) => e.payload.runId && navigate({ screen: "session", id: e.payload.runId })),
      // 通知から：返事を待っているタスクの、決める画面へ（DEC-20261226-hand-off）
      listen<{ taskId: string | null }>("navigate:task", (e) => e.payload.taskId && void openWorkOfTask(e.payload.taskId)),
      listen<{ blockers: QuitBlocker[] }>("app:quit-requested", (e) => setQuitBlockers(e.payload.blockers)),
      listen("app:mode-changed", () => window.location.reload()),
      listen<{ runId: string; reason: string }>("terminal:detached", (e) => markDetached(e.payload.runId, e.payload.reason)),
      listen<{ title: string; body: string }>("app:toast", (e) => toast("info", `${e.payload.title}: ${e.payload.body}`)),
      // ネイティブメニュー（⌘T・⌘D・⌘W・⌘J等）からのワークスペース操作
      // 別ウィンドウが前のときは、そのウィンドウ宛て（to）なので受けない（DEC-20261218-tab-windows）
      listen<{ action: WsCommand; to?: string }>("menu:workspace", (e) => (e.payload.to ?? "main") === "main" && runWsCommand(e.payload.action)),
      // どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）
      listen<{ front: boolean }>("hotkey:pressed", (e) => void onHotkey(e.payload.front)),
      // yoke-cli の screen・workspace（画面の操作。DEC-20261129-assistant-screen-control）
      listen<ScreenRequest>("control:screen", (e) => handleScreenRequest(e.payload)),
    ];
    const unwatch = watchInput();
    return () => {
      unwatch();
      offs.forEach((p) => p.then((f) => f()));
    };
  }, [navigate, toast]);

  // 自動化の実行（DEC-20261127-automations）を知らせる。起動したセッションはエクスプローラーの作業一覧に出る
  useEffect(
    () =>
      onDomainChanged((entity, id) => {
        if (entity !== "automation_fired" || !id) return;
        call<any[]>("automation_firings", { filter: { firingId: id } })
          .then(([f]) => {
            if (!f || f.outcome === "running") return;
            const kind = f.outcome === "done" ? "success" : f.outcome === "failed" ? "error" : "info";
            toast(kind, tr(`自動化「${f.automationName}」: ${f.message ?? f.outcome}`, `Automation “${f.automationName}”: ${f.message ?? f.outcome}`));
          })
          .catch(() => {});
      }),
    [toast],
  );


  // あなたの返事を待っているもの：CLI の確認・入力と、任せたことの問い（DEC-20261226-hand-off）
  const openCount = (attention.data ?? []).filter((a) => a.kind === "approval" || a.kind === "input").length + waitingWork(work.data).length;
  const liveCount: number = (info.data?.liveRuns ?? []).length;

  return (
    <div className={`app ${sidebarOpen ? "" : "no-sidebar"} ${assistantOpen ? (assistantSuspended ? "ast-suspended" : "with-assistant") : ""}`} style={{ "--nav-w": `${sidebarWidth}px`, "--ast-w": `${assistantWidth}px` } as CSSProperties}>
      {sidebarOpen ? (
        <Nav />
      ) : (
        <NavRail />
      )}
      <main className="main">
        <InterruptedBar />
        {/* 全画面をタブで扱う（DEC-20261203-everything-in-tabs）：ページもエージェントもワークスペースのタブ・ペインに出す */}
        <Workspace />
      </main>
      {assistantOpen && <AssistantPanel />}
      <StatusLine showcmd={showcmd} openCount={openCount} liveCount={liveCount} />
      {paletteOpen && <Palette key={paletteMode} initialMode={paletteMode} onClose={() => setPalette(false)} />}
      {helpOpen && <KeyHelp onClose={() => setHelp(false)} />}
      {newWork && <NewWork projectId={newWork.projectId} initial={newWork.initial} onClose={closeNewWork} />}
      <RenameSessionHost />
      <ConfirmHost />
      <ControlConfirmHost />
      <FilePickerHost />
      <ContextMenuHost />
      <CommentHost />
      <HintHost />
      {quitBlockers && <QuitDialog blockers={quitBlockers} unsaved={unsaved} onClose={() => setQuitBlockers(null)} />}
      <div className="toasts" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.kind}`} onClick={() => dismissToast(t.id)}>
            {t.text}
          </div>
        ))}
      </div>
    </div>
  );
}
