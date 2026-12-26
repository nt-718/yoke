import { useNotifications } from "../shared/notifications/store";
import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { listen } from "@tauri-apps/api/event";
import { openNewWorkForSelected, useDragRegion, useUi, type PaletteMode, type Route } from "../shared/store";
import { focusModeOf, fuzzyMatch, GO_KEYS, keyHelp, normalKey, splitByIndices } from "../shared/keymap";
import { currentItem, focusEdge, focusExplorer, focusScreenSearch, moveFocus, openFocused } from "../shared/listnav";
import { call, errorMessage, onDomainChanged } from "../shared/ipc";
import { useQuery } from "../shared/useQuery";
import { LANG_PREFS, labels, langPrefLabel, parseLangPref, setLang, tr, plural } from "../shared/i18n";
import { Branch, Button, Icon, Modal, NavIcon, Pill, StatusDot } from "../shared/ui";
import { SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN, SIDEBAR_STEP, draggedWidth } from "../shared/sidebar";
import { ADAPTER, effectiveActivity, projectColor, sessionLabel } from "../shared/format";
import { markDetached, setTerminalFont, setTerminalOptionAsMeta, setTerminalTheme } from "../features/terminal/registry";
import { THEME_LABEL, appearanceFromSettings, applyAppearanceToDocument, systemPrefersLight, type ThemePref } from "../shared/theme";
import { PALETTES, PALETTE_IDS, terminalTheme } from "../shared/palette";
import { blockerText, quitText, type QuitBlocker } from "./quit";
import { Penguin } from "./Penguin";
import { navSections } from "./navSessions";
import { useEditorLabel } from "../features/workspace/editorName";
import { onHotkey } from "../features/workspace/hotkey";
import { InterruptedBar } from "../features/workspace/InterruptedBar";
import { scrollToAttention } from "../features/dashboard/Dashboard";
import { Workspace } from "../features/workspace/Workspace";
import { placeName, placeTip, recordedTip, usePlace } from "../features/workspace/place";
import { orderByRecent, readRecent, recentTieBreak } from "../shared/recent";
import { clearPaneNav, useWorkspace, wsApply, openRunInWorkspace } from "../features/workspace/store";
import * as WL from "../features/workspace/layout";
import { jumpToNextAttention, openFileView, openViewInWorkspace, paneTarget, runWsCommand, type WsCommand } from "../features/workspace/actions";
import { endWsDrag, startWsDrag } from "../features/workspace/dnd";
import { readLastRoute } from "../shared/lastScreen";
import { RenameSessionHost } from "../features/sessions/RenameSession";
import { useNowAll, type NowEntry } from "../features/sessions/now";
import { runningCounts } from "../features/sessions/agentsView";
import { ctxLevel, ctxRatio, ctxText } from "../features/context/gauge";
import { NowLine } from "../features/sessions/NowLine";
import { FilePickerHost } from "../features/viewer/FilePicker";
import { fileParts, matchFile, quickFileTarget, type ListedFile } from "../features/viewer/quickFiles";
import { ControlConfirmHost } from "../features/control/ControlConfirm";
import { ConfirmHost } from "../shared/confirm";
import { handleScreenRequest, watchInput } from "../features/control/screen";
import type { ScreenRequest } from "../features/control/screenModel";
import { useDrafts } from "../shared/drafts";
import { NewWork } from "../features/projects/NewWork";
import { hasNewWorkContent, useNewWorkDraft } from "../features/projects/newWorkStore";
import { hasLaunchDraftContent, hasProjectCreateContent, useDialogDrafts } from "../features/projects/dialogDrafts";
import { defaultProjectId, titleFromObjective } from "../features/projects/newWorkDraft";
import { ContextMenuHost } from "./ContextMenu";
import { HintHost, toggleHints } from "../features/hints/Hints";
import { CommentHost } from "../features/comments/Comments";
import { FavoriteToggle } from "../features/projects/FavoriteToggle";
import { AssistantPanel } from "../features/assistant/AssistantPanel";
import { useAssistant } from "../features/assistant/store";
import { toggleAssistant, useSuspendedPanel } from "../features/workspace/panels";
import { reopenWindows, startMainWindow } from "../features/workspace/windows";

/** ナビの項目に、その画面（またはその中のタブ・詳細）を開いているか */
const NAV_OF: Record<string, string> = { skills: "knowledge", tools: "knowledge", project: "projects", task: "projects", session: "workspace" };
function inNav(nav: string, screen: string): boolean {
  return nav === (NAV_OF[screen] ?? screen);
}

// ページの名前は PAGE_LABEL（サイドメニュー・タブ・アシスタントと同じ。DEC-20261213-consistent-terms）。ここに足すのはページでない画面だけ
const SCREEN_LABEL: Record<string, string> = labels(() => ({ ...WL.PAGE_LABEL, newwork: tr("新しい作業", "New work"), launch: tr("開始", "Start"), newproject: tr("新しいプロジェクト", "New project") }));

/** 未保存の下書き（メモリ・スキル・エージェント・タスク・ダイアログの書きかけ）。終了確認とナビの表示に使う。 */
function useUnsaved(): { label: string; screen: string }[] {
  const drafts = useDrafts((s) => s.drafts);
  const taskDrafts = useWorkspace((s) => s.taskDrafts);
  const newWork = useNewWorkDraft((s) => s.draft);
  const launchDrafts = useDialogDrafts((s) => s.launch);
  const projectDraft = useDialogDrafts((s) => s.project);
  return useMemo(
    () => [
      ...Object.values(drafts).map((d) => ({ label: d.label, screen: d.screen })),
      ...Object.values(taskDrafts).filter((d) => d.dirty).map((d) => ({ label: d.title || tr("（無題のタスク）", "(Untitled task)"), screen: "task" })),
      // 「新しい作業」の書きかけ（閉じても残る。DEC-20261128-stress-free-usability）
      ...(hasNewWorkContent(newWork) ? [{ label: newWork!.title.trim() || titleFromObjective(newWork!.objective) || tr("（書きかけ）", "(Draft)"), screen: "newwork" }] : []),
      // 起動ダイアログ・プロジェクトの作成の書きかけ（DEC-20261206-keep-dialog-drafts）
      ...Object.values(launchDrafts).filter(hasLaunchDraftContent).map((d) => ({ label: d.taskTitle || tr("（無題のタスク）", "(Untitled task)"), screen: "launch" })),
      ...(hasProjectCreateContent(projectDraft) ? [{ label: projectDraft!.name.trim() || tr("（書きかけ）", "(Draft)"), screen: "newproject" }] : []),
    ],
    [drafts, taskDrafts, newWork, launchDrafts, projectDraft],
  );
}

// en：パレットでIMEを切り替えずに探せるよう、英語のキーワードも持つ
const nav = (): { screen: Route["screen"]; label: string; icon: string; en: string }[] => [
  // 名前はワークスペースのページの名前（PAGE_LABEL）と同じ（DEC-20261213-consistent-terms）
  { screen: "dashboard", label: WL.PAGE_LABEL.dashboard, icon: "dashboard", en: "dashboard home" },
  { screen: "workspace", label: tr("ワークスペース", "Workspace"), icon: "workspace", en: "workspace tabs panes terminal" },
  { screen: "projects", label: WL.PAGE_LABEL.projects, icon: "folder", en: "projects repositories" },
  { screen: "usage", label: WL.PAGE_LABEL.usage, icon: "chart", en: "usage tokens cost" },
  // ルール・スキル・ツール・メモリ・プレイブックは1つの画面のタブ（DEC-20261129-ai-entry-and-library・DEC-20261202-tools-and-library・DEC-20261216-playbooks）。"skills"・"tools"・"playbooks" はその中のタブのルート
  { screen: "knowledge", label: WL.PAGE_LABEL.knowledge, icon: "book", en: "library rules skills tools memory playbooks knowledge" },
  { screen: "profiles", label: WL.PAGE_LABEL.profiles, icon: "brain", en: "agents profiles roles" },
  { screen: "automations", label: WL.PAGE_LABEL.automations, icon: "automation", en: "automations schedule cron triggers" },
  { screen: "settings", label: WL.PAGE_LABEL.settings, icon: "settings", en: "settings preferences config" },
];

const ALL = "__all__";


/** モーダル・パレット・キー一覧が開いている（1文字のショートカットを解釈しない） */
function overlayOpen(): boolean {
  return !!document.querySelector('.modal, .palette, [role="dialog"]');
}

export function App() {
  const { navigate, setMode, paletteOpen, paletteMode, setPalette, helpOpen, setHelp, sidebarOpen, sidebarWidth, toast, newWork, closeNewWork } = useUi();
  const { toasts, dismissToast } = useNotifications();
  const [quitBlockers, setQuitBlockers] = useState<QuitBlocker[] | null>(null);
  const [showcmd, setShowcmd] = useState("");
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

  useEffect(() => {
    // ⌘T・⇧⌘T・⌘D・⌘W・⌘J・⌘L・⇧⌘↩・⇧⌘[ ]・⌥⌘[ ] はネイティブメニューのショートカット（ここでは扱わない）
    let pending: string | null = null;
    let pendingTimer: ReturnType<typeof setTimeout> | null = null;
    const setPending = (p: string | null) => {
      pending = p;
      setShowcmd(p ?? "");
      if (pendingTimer) clearTimeout(pendingTimer);
      if (p)
        pendingTimer = setTimeout(() => {
          pending = null;
          setShowcmd("");
        }, 1500);
    };
    const togglePalette = (mode: PaletteMode) => {
      const ui = useUi.getState();
      ui.setPalette(!(ui.paletteOpen && ui.paletteMode === mode), mode);
    };
    const h = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return;
      const ui = useUi.getState();
      if (e.ctrlKey && !e.metaKey && !e.altKey && e.key === "Tab") {
        e.preventDefault();
        runWsCommand(e.shiftKey ? "prev-tab" : "next-tab");
        return;
      }
      if (e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "`" || e.code === "Backquote")) {
        // ⌃`：フォーカス中のセッションのチャット表示／端末表示を切り替える（VS Code の端末の切替と同じキー）
        e.preventDefault();
        window.dispatchEvent(new CustomEvent("yoke:toggle-run-view"));
        return;
      }
      if (e.key === "F1" && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        togglePalette("command");
        return;
      }
      if (e.metaKey) {
        const k = e.key.toLowerCase();
        const digit = /^Digit([0-9])$/.exec(e.code)?.[1];
        if (digit && digit !== "0" && e.ctrlKey && !e.altKey && !e.shiftKey) {
          // ⌃⌘1〜8：画面
          const n = Number(digit);
          const items = nav();
          if (n <= items.length) {
            e.preventDefault();
            navigate({ screen: items[n - 1].screen });
          }
          return;
        }
        if (digit === "0" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
          // ⌘0：エクスプローラーへフォーカス（隠れていれば表示する）
          e.preventDefault();
          if (!ui.sidebarOpen) ui.toggleSidebar();
          requestAnimationFrame(() => focusExplorer());
          return;
        }
        if (digit && !e.ctrlKey && !e.altKey && !e.shiftKey) {
          // ⌘1〜9：ワークスペースのタブ（⌘9は最後のタブ）
          e.preventDefault();
          wsApply((w) => WL.activateIndex(w, Number(digit) - 1));
          return;
        }
        if (e.altKey && !e.ctrlKey && !e.shiftKey && e.key.startsWith("Arrow")) {
          e.preventDefault();
          const dir = ({ ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" } as const)[e.key as "ArrowLeft"];
          if (dir) wsApply((w) => WL.focusDirection(w, dir));
          return;
        }
        if (e.altKey || e.ctrlKey) return;
        if (k === "p") {
          // ⌘P：クイックオープン、⇧⌘P：コマンドパレット（VS Code と同じ）
          e.preventDefault();
          togglePalette(e.shiftKey ? "command" : "goto");
          return;
        }
        if (e.shiftKey && k === "i") {
          // ⇧⌘I：アシスタント（DEC-20261128-assistant-and-proposals）の表示切替
          e.preventDefault();
          toggleAssistant();
          return;
        }
        if (e.shiftKey) return;
        if (k === "n") {
          // ⌘N：新しい作業（エクスプローラーで選んでいるプロジェクトで）
          e.preventDefault();
          openNewWorkForSelected();
          return;
        }
        if (k === "k") {
          e.preventDefault();
          togglePalette("goto");
        } else if (k === "b") {
          e.preventDefault();
          ui.toggleSidebar();
        } else if (k === ",") {
          e.preventDefault();
          navigate({ screen: "settings" });
        } else if (k === "[") {
          e.preventDefault();
          ui.back();
        } else if (k === "]") {
          e.preventDefault();
          ui.forward();
        }
        return;
      }
      if (e.ctrlKey || e.altKey) return;
      const mode = focusModeOf(document.activeElement as HTMLElement | null);
      // 端末のキー（Esc・j・k等）は横取りしない
      if (mode === "TERMINAL") return;
      if (mode === "INSERT") {
        const active = document.activeElement as HTMLElement | null;
        if (overlayOpen()) return;
        // vim と同じく Esc で入力欄から抜ける（モーダルの中ではモーダルを閉じる動作に任せる）
        if (e.key === "Escape") active?.blur();
        // 画面の検索欄から ↓・Enter で結果の一覧へ（VS Code の検索と同じ）
        else if ((e.key === "ArrowDown" || e.key === "Enter") && active?.matches('.main input[type="search"]')) {
          active.blur();
          if (moveFocus(1)) e.preventDefault();
        }
        return;
      }
      if (overlayOpen()) return;
      // 修飾キーだけの押下は無視する（g のあとの Shift などで入力途中のキーを消さない）
      if (["Shift", "Meta", "Control", "Alt", "CapsLock"].includes(e.key)) return;
      if (e.key === "Escape") {
        // NORMAL の Esc：入力途中のキーを取り消し、一覧から抜ける
        setPending(null);
        (document.activeElement as HTMLElement | null)?.blur();
        return;
      }
      const inList = !!currentItem();
      // 矢印・Enterは一覧の中だけ（一覧の外ではスクロール・ボタン操作に使う）
      if ((e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter") && !inList) return;
      // 1文字のショートカットは設定で切れる（矢印・Enterは常に使える）
      if (!ui.vimKeys && !["ArrowDown", "ArrowUp", "Enter"].includes(e.key)) return;
      const r = normalKey(e.key, pending);
      setPending(r.pending);
      const a = r.action;
      let handled = true;
      switch (a.type) {
        case "move":
          handled = moveFocus(a.delta);
          break;
        case "edge":
          handled = focusEdge(a.to);
          break;
        case "open":
          handled = openFocused(e.key === "Enter");
          break;
        case "go":
          // g m はメモリのタブ（ライブラリは1つの画面。DEC-20261129-ai-entry-and-library）
          navigate(a.screen === "memory" ? { screen: "knowledge", id: "memory" } : { screen: a.screen as Route["screen"] });
          break;
        case "search":
          if (!focusScreenSearch()) ui.setPalette(true, "goto");
          break;
        case "command":
          ui.setPalette(true, "command");
          break;
        case "help":
          ui.setHelp(true);
          break;
        case "hints":
          // f：画面上の押せる物に記号を出す（DEC-20261206-keyboard-only-operation。⌘L はネイティブメニューから）
          toggleHints();
          break;
        case "pending":
          break;
        default:
          handled = false;
      }
      if (handled) e.preventDefault();
    };
    window.addEventListener("keydown", h);
    return () => {
      window.removeEventListener("keydown", h);
      if (pendingTimer) clearTimeout(pendingTimer);
    };
  }, [navigate]);

  const openCount = (attention.data ?? []).filter((a) => a.kind === "approval" || a.kind === "input").length;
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


/** 対応待ち（承認・入力待ち・エラー）の一覧＝ダッシュボードの注意事項へ移動する（受信箱は廃止。DEC-20261127-less-screen-duplication） */
function openAttention() {
  useUi.getState().navigate({ screen: "dashboard" });
  scrollToAttention();
}

/**
 * サイドメニューを隠しているときの細い列（DEC-20261129-side-menu-collapsed-icons）。画面のアイコンと「新しい作業」だけを、開いているときと同じ位置に残す。
 * タイトルバーを隠しているときは、空いた所でウィンドウを動かせる。
 */
function NavRail() {
  return (
    <nav className="nav-rail" aria-label={tr("サイドメニュー", "Side menu")} data-nav-scope="explorer" {...useDragRegion()}>
      <SidebarToggle rail />
      <BackForward rail />
      <NavScreens rail />
      <div className="spacer" />
      <button className="rail-new" onClick={openNewWorkForSelected} aria-label={tr("新しい作業", "New work")} data-tip={tr("新しい作業 (⌘N)", "New work (⌘N)")}>
        <Icon name="plus" />
      </button>
    </nav>
  );
}

/** 画面の名前（戻る・進むのツールチップ用） */
function screenName(r: Route): string {
  const n = nav().find((x) => x.screen === r.screen);
  if (n) return n.label;
  switch (r.screen) {
    case "project":
      return tr("プロジェクトの詳細", "Project details");
    case "task":
      return tr("タスク", "Task");
    case "skills":
      return tr("スキル", "Skills");
    case "tools":
      return tr("ツール", "Tools");
    case "playbooks":
      return tr("プレイブック", "Playbooks");
    default:
      return tr("ワークスペース", "Workspace");
  }
}

/** 前のページへ戻る・進む（⌘[・⌘]、マウスの戻る・進むボタンも同じ）。サイドメニューの上端に出す */
function BackForward({ rail }: { rail?: boolean }) {
  const history = useUi((s) => s.history);
  const future = useUi((s) => s.future);
  const back = useUi((s) => s.back);
  const forward = useUi((s) => s.forward);
  const prev = history[history.length - 1];
  const next = future[0];
  const backTip = prev ? tr(`戻る：${screenName(prev)} (⌘[)`, `Back: ${screenName(prev)} (⌘[)`) : tr("戻る (⌘[)", "Back (⌘[)");
  const fwdTip = next ? tr(`進む：${screenName(next)} (⌘])`, `Forward: ${screenName(next)} (⌘])`) : tr("進む (⌘])", "Forward (⌘])");
  const tip = (t: string) => (rail ? { "data-tip": t } : { title: t });
  return (
    <span className={`backfwd ${rail ? "backfwd-rail" : ""}`}>
      <button className="iconbtn" onClick={back} disabled={!prev} aria-label={tr("戻る", "Back")} {...tip(backTip)}>
        <Icon name="back" size={14} />
      </button>
      <button className="iconbtn" onClick={forward} disabled={!next} aria-label={tr("進む", "Forward")} {...tip(fwdTip)}>
        <Icon name="forward" size={14} />
      </button>
    </span>
  );
}

/** サイドメニューの表示切替。開いていても隠していても左上の同じ位置に出す */
function SidebarToggle({ rail }: { rail?: boolean }) {
  const { sidebarOpen, toggleSidebar } = useUi();
  const label = sidebarOpen ? tr("サイドメニューを隠す", "Hide side menu") : tr("サイドメニューを表示", "Show side menu");
  const tip = `${label} (⌘B)`;
  return (
    <button className="iconbtn sidebar-toggle" onClick={toggleSidebar} aria-pressed={sidebarOpen} aria-label={label} {...(rail ? { "data-tip": tip } : { title: tip })}>
      <NavIcon name="sidebar" filledSide={sidebarOpen} />
    </button>
  );
}

/**
 * 画面の一覧。rail は名前を出さないアイコンだけの表示（名前・キーはツールチップ、未保存はアイコンの角に出す）。
 * 対応待ちの件数はここに出さない（ステータスラインとサイドメニューの「対応待ち」の節にある。DEC-20261223-group-sidebar-sessions）
 */
function NavScreens({ rail }: { rail?: boolean }) {
  const { route, navigate } = useUi();
  // ⌘クリック・中クリック：ワークスペースの新しいタブでページを開く（DEC-20261203-pages-in-tabs）
  const go = (screen: Route["screen"]) => (e: React.MouseEvent) => {
    if ((e.metaKey || e.button === 1) && WL.isPageScreen(screen)) {
      e.preventDefault();
      openViewInWorkspace(WL.pageView(screen), "tab");
      return;
    }
    navigate({ screen });
  };
  // ワークスペースのタブバーへドラッグして、新しいタブ・そのタブに開く（DEC-20261204-drag-pages-to-tabs）
  const drag = (screen: Route["screen"]) =>
    WL.isPageScreen(screen)
      ? {
          draggable: true,
          onDragStart: (e: React.DragEvent) => startWsDrag(e.dataTransfer, { kind: "view", view: WL.pageView(screen) }),
          onDragEnd: endWsDrag,
        }
      : {};
  // 未保存の下書きがある画面（文字列にして、同じ内容なら再描画しない）
  const draftScreens = useDrafts((s) => Object.values(s.drafts).map((d) => d.screen).sort().join(","));
  return (
    <div className="nav-items nav-main">
      {nav().map((n, i) => {
        const on = inNav(n.screen, route.screen);
        const unsaved = draftScreens.split(",").some((d) => inNav(n.screen, d));
        const tip = tr(`${n.label} (⌃⌘${i + 1} ／ g ${GO_KEY_OF[n.screen]})${WL.isPageScreen(n.screen) ? "\n⌘クリック・タブバーへドラッグで新しいタブに開く" : ""}`, `${n.label} (⌃⌘${i + 1} / g ${GO_KEY_OF[n.screen]})${WL.isPageScreen(n.screen) ? "\n⌘-click or drag to the tab bar to open in a new tab" : ""}`);
        if (rail) {
          const notes = unsaved ? tr("未保存の編集", "Unsaved changes") : "";
          const name = notes ? tr(`${n.label}（${notes}）`, `${n.label} (${notes})`) : n.label;
          return (
            <button key={n.screen} className={`nav-item ${on ? "on" : ""}`} onClick={go(n.screen)} onAuxClick={(e) => e.button === 1 && go(n.screen)(e)} {...drag(n.screen)} aria-label={name} aria-current={on ? "page" : undefined} data-tip={notes ? `${tip}  ${notes}` : tip}>
              <NavIcon name={n.icon} />
              {unsaved && <span className="rail-dot" />}
            </button>
          );
        }
        return (
          <button key={n.screen} className={`nav-item ${on ? "on" : ""}`} onClick={go(n.screen)} onAuxClick={(e) => e.button === 1 && go(n.screen)(e)} {...drag(n.screen)} aria-current={on ? "page" : undefined} title={tip}>
            <NavIcon name={n.icon} />
            {n.label}
            {unsaved && (
              <span className="badge" title={tr("未保存の編集があります（画面を移動しても残っています）", "You have unsaved changes (kept when you switch screens)")}>
                <Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

/**
 * ステータスライン（VS Code のステータスバー相当）。稼働数・対応待ち・入力途中のキーを出す。
 * キーの受け先（NORMAL／INSERT／TERMINAL）の表示は外した（DEC-20261205-remove-key-target-indicator。キーの説明は「?」の一覧にある）。
 */
function StatusLine({ showcmd, openCount, liveCount }: { showcmd: string; openCount: number; liveCount: number }) {
  const { mode, navigate } = useUi();
  const place = usePlace((s) => s.place);
  return (
    <footer className="statusline" aria-label={tr("ステータスライン", "Status line")}>
      {/* いまの場所（DEC-20261205-show-branch-and-folder）：最後にフォーカスしたセッションのプロジェクト・作業フォルダ・ブランチ。押すとそのセッションへ */}
      {place && (
        <button className="sl-item sl-place" onClick={() => navigate({ screen: "session", id: place.runId })} title={placeTip(place)} aria-label={tr(`いまの場所: ${placeName(place)}${place.branch ? `・${place.branch}` : ""}`, `Current place: ${placeName(place)}${place.branch ? ` · ${place.branch}` : ""}`)}>
          <span className="proj-chip" style={{ background: projectColor(place.projectId) }} aria-hidden="true" />
          <span className="sl-place-name ellipsis">{placeName(place)}</span>
          {place.branch && (
            <span className="sl-place-branch ellipsis">
              <Branch>{place.branch}</Branch>
            </span>
          )}
        </button>
      )}
      {mode === "demo" && (
        <span className="sl-demo" title={tr("デモ用の架空データです。実データとは別のDB・フォルダに保存されています", "Sample data for the demo, stored in a separate database and folder from your real data")}>
          DEMO
        </span>
      )}
      <button className="sl-item" onClick={() => navigate({ screen: "workspace" })} title={tr("稼働中のセッション", "Running sessions")}>
        {tr(<>稼働 {liveCount}</>, <>Running {liveCount}</>)}
      </button>
      {/* 1件だけならその場面（チャットで答えられる）へ、2件以上は一覧へ（DEC-20261206-open-single-waiting） */}
      <button className={`sl-item ${openCount > 0 ? "sl-attn" : ""}`} onClick={() => (openCount === 1 ? void jumpToNextAttention() : openAttention())} aria-label={tr(`対応待ち ${openCount}件`, `${openCount} needing attention`)} title={openCount === 1 ? tr("承認・入力待ち：その場面を開く", "Needs approval or input: open it") : tr("承認・入力待ち", "Needs approval or input")}>
        {tr(<>{openCount > 0 ? "! " : ""}対応待ち {openCount}</>, <>{openCount > 0 ? "! " : ""}Attention {openCount}</>)}
      </button>
      <div className="spacer" />
      {showcmd && (
        <span className="sl-showcmd" aria-live="polite">
          {showcmd}
        </span>
      )}
      <AssistantToggle />
    </footer>
  );
}

/** ステータスラインの右端：アシスタント（DEC-20261128-assistant-and-proposals）の表示切替。確認待ちの変更案があれば件数を出す */
function AssistantToggle() {
  // 幅が足りずに隠しているときは、押すと閉じずに前へ出す（DEC-20261206-narrow-window-panels）
  const isOpen = useAssistant((s) => s.open);
  const suspended = useSuspendedPanel() === "assistant";
  const open = isOpen && !suspended;
  const toggle = toggleAssistant;
  const pending = useQuery(["proposals"], () => call<any[]>("proposal_list", { filter: { status: "pending", limit: 50 } }), []);
  const n = pending.data?.length ?? 0;
  return (
    <button className={`sl-item ${n > 0 ? "sl-attn" : ""}`} onClick={toggle} aria-pressed={open} title={tr(`アシスタント (⇧⌘I)${suspended ? "\n幅が足りないので隠しています。押すと右パネルの代わりに出します" : ""}${n > 0 ? `\n確認待ちの変更案 ${n}件` : ""}`, `Assistant (⇧⌘I)${suspended ? "\nHidden as there isn't room. Click to show it instead of the right panel" : ""}${n > 0 ? `\n${plural(n, "proposal")} awaiting your decision` : ""}`)}>
      {tr(<>アシスタント{n > 0 ? ` ${n}` : ""}</>, <>Assistant{n > 0 ? ` ${n}` : ""}</>)}
    </button>
  );
}

const COLLAPSE_KEY = "yoke.ui.explorer.collapsed";

/** エクスプローラーの折りたたみ（この端末に保存） */
function useCollapsed(): [Set<string>, (id: string) => void] {
  const [set, setSet] = useState<Set<string>>(() => {
    try {
      return new Set(JSON.parse(localStorage.getItem(COLLAPSE_KEY) ?? "[]"));
    } catch {
      return new Set();
    }
  });
  const toggle = (id: string) => {
    const next = new Set(set);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSet(next);
    try {
      localStorage.setItem(COLLAPSE_KEY, JSON.stringify([...next]));
    } catch {
      /* 保存できなくても表示は切り替える */
    }
  };
  return [set, toggle];
}

/** サイドメニューのセッションの1行（タスクごとに最新のrun）。★でお気に入り（DEC-20261205-favorite-tasks） */
function WorkItem({ s, allMode, on, shown, step, br, entry, warnTokens }: { s: any; allMode: boolean; on: boolean; shown: boolean; step: any; br: { branch?: string | null; branchRecorded?: string | null }; entry?: NowEntry | null; warnTokens: number }) {
  const navigate = useUi((x) => x.navigate);
  const a = effectiveActivity(s.processState, s.activityState);
  const tone = s.openApprovals > 0 ? "amber" : a.tone;
  // 動いているサブエージェント・バックグラウンドの作業（DEC-20261210-show-subagents-and-background）と、今の会話の量（DEC-20261210-context-size-breakdown）。
  // 狭いので文字ではなくアイコンと数で出し、意味はホバーで出す（DEC-20261212-background-work-wording）
  const counts = runningCounts(entry);
  const busy = counts.agents + counts.background > 0 && (
    <span className="busy-counts">
      {counts.agents > 0 && (
        <span className="busy-count" title={tr(`サブエージェント ${counts.agents}件が実行中`, `${plural(counts.agents, "subagent")} running`)}>
          <Icon name="subagent" size={12} />
          {counts.agents}
        </span>
      )}
      {counts.background > 0 && (
        <span className="busy-count" title={tr(`バックグラウンドで ${counts.background}件が実行中`, `${plural(counts.background, "background task")} running`)}>
          <Icon name="background" size={12} />
          {counts.background}
        </span>
      )}
    </span>
  );
  const ratio = ["starting", "running", "stopping"].includes(s.processState) ? ctxRatio(s.context, warnTokens) : null;
  const ctxTone = ctxLevel(s.context, warnTokens);
  return (
    <div
      className={`work-item ${on ? "on" : ""} ${shown ? "shown" : ""}`}
      onClick={(e) => {
        // ⌘クリック：フォーカス中のペインの右に分割して開く
        if (e.metaKey) openRunInWorkspace(s.runId, "row");
        navigate({ screen: "session", id: s.runId });
      }}
      title={shown ? tr("ワークスペースに表示中（左の線）。クリック・Enterでそこへ移動（⌘クリックで右に分割）", "Shown in the workspace (line on the left). Click or press Enter to go there (⌘-click to split right)") : tr("クリック・Enterでワークスペースに開く（⌘クリックで右に分割）", "Click or press Enter to open in the workspace (⌘-click to split right)")}
    >
      <div className="work-item-head">
        <div className="work-item-title ellipsis">
          {/* ワークスペースに表示中は、行の左の線で示す（記号「*」はやめた。DEC-20261210-dashboard-visual-hierarchy）。読み上げには文で伝える */}
          {shown && <span className="sr-only">{tr("ワークスペースに表示中：", "Shown in the workspace: ")}</span>}
          {sessionLabel(s)}
        </div>
        <FavoriteToggle taskId={s.taskId} on={!!s.taskFavoriteAt} />
      </div>
      {s.sessionTitle && <div className="work-item-line ellipsis dim">{s.taskTitle}</div>}
      {/* 動いている間は、状態の代わりにいまの動きを出す（DEC-20261202-live-activity-in-overview） */}
      {step && s.openApprovals === 0 ? (
        <div className="work-item-line">
          <StatusDot tone={tone} live /> <NowLine step={step} />
          {busy}
        </div>
      ) : (
        <div className="work-item-line">
          <StatusDot tone={tone} /> <span style={{ color: tone === "amber" ? "var(--amber)" : undefined }}>{s.openApprovals > 0 ? tr("承認待ち", "Needs approval") : a.label}</span>
          {busy}
          <span className="spacer" />
          <span className="dim">{ADAPTER[s.adapter]}</span>
        </div>
      )}
      {ratio != null && (
        <div className={`work-ctx ctx-${ctxTone}`} title={tr(`今の会話の量 ${ctxText(s.context, false)}`, `Current conversation size ${ctxText(s.context, false)}`)} aria-hidden="true">
          <i style={{ width: `${Math.round(ratio * 100)}%` }} />
        </div>
      )}
      {(allMode || br.branch) && (
        <div className="work-item-line dim" title={[allMode ? s.projectName : null, s.unitSlug ? tr(`作業フォルダ ${s.unitSlug}`, `Working folder ${s.unitSlug}`) : null, br.branch, br.branchRecorded ? recordedTip(br.branchRecorded) : null].filter(Boolean).join(" · ")}>
          {allMode && (
            <>
              <span className="proj-chip" style={{ background: projectColor(s.projectId) }} aria-hidden="true" />
              <span className="ellipsis">{s.projectName}</span>
            </>
          )}
          {br.branch && (
            <span className="ellipsis">
              <Branch>{br.branch}</Branch>
            </span>
          )}
        </div>
      )}
    </div>
  );
}

function Section({ id, title, count, attention, collapsed, onToggle, children }: { id: string; title: string; count?: number; attention?: boolean; collapsed: Set<string>; onToggle: (id: string) => void; children: React.ReactNode }) {
  const open = !collapsed.has(id);
  return (
    <>
      <button className={`nav-section ${attention ? "nav-section-attn" : ""}`} aria-expanded={open} onClick={() => onToggle(id)} title={open ? tr("折りたたむ", "Collapse") : tr("展開する", "Expand")}>
        <span className="nav-caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="grow">{title}</span>
        {count !== undefined && <span className="nav-count">{count}</span>}
      </button>
      {open && children}
    </>
  );
}

/** サイドメニューの右端：ドラッグで幅を変える（ダブルクリックで元の幅、フォーカス中は ←→）。DEC-20261127-side-menu-icons */
function SidebarResizer() {
  const width = useUi((s) => s.sidebarWidth);
  const setWidth = useUi((s) => s.setSidebarWidth);
  const ref = useRef<HTMLDivElement>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    const el = ref.current;
    const nav = el?.parentElement;
    const app = nav?.parentElement;
    if (!el || !nav || !app || e.button !== 0) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const startCss = useUi.getState().sidebarWidth;
    const startRect = nav.getBoundingClientRect().width;
    const startX = e.clientX;
    let last = startCss;
    document.body.classList.add("resizing-col");
    // ドラッグ中は再描画せずCSS変数だけ変え、離したときに保存する
    const move = (ev: PointerEvent) => {
      last = draggedWidth(startCss, startRect, startX, ev.clientX);
      app.style.setProperty("--nav-w", `${last}px`);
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
      className="nav-resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label={tr("サイドメニューの幅", "Side menu width")}
      aria-valuemin={SIDEBAR_MIN}
      aria-valuemax={SIDEBAR_MAX}
      aria-valuenow={width}
      tabIndex={0}
      title={tr("ドラッグで幅を変更（ダブルクリックで元の幅）", "Drag to resize (double-click to reset)")}
      onPointerDown={onPointerDown}
      onDoubleClick={() => setWidth(SIDEBAR_DEFAULT)}
      onKeyDown={(e) => {
        const next = e.key === "ArrowLeft" ? width - SIDEBAR_STEP : e.key === "ArrowRight" ? width + SIDEBAR_STEP : e.key === "Home" ? SIDEBAR_DEFAULT : null;
        if (next === null) return;
        e.preventDefault();
        e.stopPropagation();
        setWidth(next);
      }}
    />
  );
}

/**
 * サイドメニュー（エクスプローラー）。画面の一覧（見出しなし）と、折りたためる節を並べ、j/k で移動できる。
 * セッションは状態で分ける（対応待ち・お気に入り・稼働中・終了。DEC-20261223-group-sidebar-sessions）。
 */
function Nav() {
  const { navigate, selectedProjectId, selectProject } = useUi();
  const [collapsed, toggleSection] = useCollapsed();
  const ws = useWorkspace((s) => s.ws);
  const shown = new Set(WL.allRunIds(ws));
  // ワークスペースで表示中のセッションは、ワークスペースが読んだ今のブランチを出す（DEC-20261205-show-branch-and-folder。見出しと食い違わないように）
  const shownBranch = usePlace((s) => s.branches);
  const now = useNowAll();
  const focusedRun = WL.focusedPane(ws)?.runId ?? null;
  const settingsQ = useQuery(["settings"], () => call<any>("settings_get"), []);
  const warnTokens = Number(settingsQ.data?.contextWarnTokens ?? 200_000);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  // 起動時は「すべてのプロジェクト」。選択が空になったときだけ、稼働中のrunが多いプロジェクト（なければ一覧の先頭）を出す（DEC-20261212-new-work-dialog）
  const defaultPid = useMemo(() => defaultProjectId(projects.data), [projects.data]);
  // "__all__"：すべてのプロジェクトのセッションを横断して表示する
  const allMode = selectedProjectId === ALL;
  const pid = allMode ? null : (selectedProjectId ?? defaultPid);
  const sessions = useQuery(
    ["runs", "sessions", "tasks"],
    // アーカイブしたタスクのセッションは出さない（DEC-20261127-archive-instead-of-status）
    () => (allMode ? call<any[]>("session_list", { filter: { limit: 60, hideArchived: true } }) : pid ? call<any[]>("session_list", { filter: { projectId: pid, hideArchived: true } }) : Promise.resolve([])),
    [pid, allMode],
  );
  const tasks = useQuery(["tasks"], () => (pid ? call<any[]>("task_list", { filter: { projectId: pid } }) : Promise.resolve([])), [pid]);
  // お気に入り（DEC-20261205-favorite-tasks）：すべてのプロジェクトから、タスクごとに最新のセッション。アーカイブしたものは出さない
  const favorites = useQuery(["runs", "sessions", "tasks"], () => call<any[]>("session_list", { filter: { favoriteOnly: true, hideArchived: true, limit: 120 } }), []);
  // 1タスクにつき1行を、状態の節に分ける（DEC-20261223-group-sidebar-sessions）
  const sections = useMemo(() => navSections<any>(sessions.data ?? [], favorites.data ?? []), [sessions.data, favorites.data]);
  const started = useMemo(() => new Set((sessions.data ?? []).map((s) => s.taskId)), [sessions.data]);
  const noSessions = sections.attention.length + sections.favorites.length + sections.live.length + sections.ended.length === 0;
  const idleTasks = allMode ? [] : (tasks.data ?? []).filter((t) => !started.has(t.id)).slice(0, 6);
  const drag = useDragRegion();
  // お気に入りはプロジェクトの選択に関わらず出すので、いつもプロジェクトの名前を添える
  const workItem = (s: any) => (
    <WorkItem key={s.runId} s={s} allMode={allMode || !!s.taskFavoriteAt} on={focusedRun === s.runId} shown={shown.has(s.runId)} step={now[s.runId]?.step ?? null} entry={now[s.runId]} warnTokens={warnTokens} br={shownBranch[s.runId] ?? s} />
  );
  return (
    <nav className="nav" aria-label={tr("エクスプローラー", "Explorer")} data-nav-scope="explorer">
      <SidebarResizer />
      <div className="brand" {...drag}>
        <SidebarToggle />
        <Penguin />
        <BackForward />
      </div>
      <div className="nav-sub">
        <NavScreens />
        {(projects.data ?? []).length > 0 ? (
          <>
            <div className="nav-project">
              <select value={allMode ? ALL : (pid ?? "")} onChange={(e) => selectProject(e.target.value)} aria-label={tr("プロジェクト", "Project")}>
                <option value={ALL}>{tr("すべてのプロジェクト", "All projects")}</option>
                {(projects.data ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.displayName}
                  </option>
                ))}
              </select>
            </div>
            {sections.attention.length > 0 && (
              <Section id="sessions-attention" title={tr("対応待ち", "Needs attention")} count={sections.attention.length} attention collapsed={collapsed} onToggle={toggleSection}>
                {sections.attention.map(workItem)}
              </Section>
            )}
            {sections.favorites.length > 0 && (
              <Section id="favorites" title={tr("お気に入り", "Favorites")} count={sections.favorites.length} collapsed={collapsed} onToggle={toggleSection}>
                {sections.favorites.map(workItem)}
              </Section>
            )}
            {sections.live.length > 0 && (
              <Section id="sessions-live" title={tr("稼働中", "Running")} count={sections.live.length} collapsed={collapsed} onToggle={toggleSection}>
                {sections.live.map(workItem)}
              </Section>
            )}
            {sections.ended.length > 0 && (
              <Section id="sessions-ended" title={tr("終了", "Ended")} count={sections.ended.length} collapsed={collapsed} onToggle={toggleSection}>
                {sections.ended.map(workItem)}
              </Section>
            )}
            {noSessions && <div className="nav-empty dim small">{tr("セッションなし", "No sessions")}</div>}
            {idleTasks.length > 0 && (
              <Section id="tasks" title={tr("未着手のタスク", "Tasks not started")} count={idleTasks.length} collapsed={collapsed} onToggle={toggleSection}>
                {idleTasks.map((t) => (
                  <div key={t.id} className="work-item" onClick={() => navigate({ screen: "task", id: t.id })}>
                    <div className="work-item-title ellipsis">{t.title}</div>
                  </div>
                ))}
              </Section>
            )}
          </>
        ) : (
          <div className="nav-empty dim small">{tr("セッションなし", "No sessions")}</div>
        )}
      </div>
      <div className="nav-foot">
        <Button onClick={openNewWorkForSelected} title={tr("エージェントに頼むことを書いて始める (⌘N)", "Describe what you want an agent to do (⌘N)")}>
          {tr(<>新しい作業 <kbd>⌘N</kbd></>, <>New work <kbd>⌘N</kbd></>)}
        </Button>
      </div>
    </nav>
  );
}

const GO_KEY_OF: Record<string, string> = Object.fromEntries(Object.entries(GO_KEYS).map(([k, v]) => [v, k]));


interface PaletteItem {
  label: string;
  hint: string;
  /** 検索だけに使う語（英語のコマンド名など。表示しない） */
  en?: string;
  keys?: string;
  go?: Route;
  run?: () => void;
  runId?: string;
  /** お気に入りのタスク（DEC-20261205-favorite-tasks）。上に並べる */
  fav?: boolean;
  /** 作業フォルダのファイル（DEC-20261221-quick-open-files） */
  file?: { target: string; path: string };
}

/**
 * クイックオープン（⌘P・⌘K）とコマンドパレット（⇧⌘P・:・F1）。VS Code と同じく先頭の > でコマンドに切り替わる（: でも可）。
 * fzf風のあいまい一致で並べ、一致した文字を強調する。クイックオープンは、文字を入れるとフォーカス中のペインの
 * 作業フォルダ（なければ選んでいるプロジェクト）のファイルも混ぜる（DEC-20261221-quick-open-files）。
 */
function Palette({ initialMode, onClose }: { initialMode: PaletteMode; onClose: () => void }) {
  const { route, navigate, back, forward, toggleSidebar, setHelp, vimKeys, setVimKeys } = useUi();
  const [mode, setMode] = useState<PaletteMode>(initialMode);
  const [q, setQ] = useState("");
  const [idx, setIdx] = useState(0);
  const sessions = useQuery([], () => call<any[]>("session_list", { filter: { limit: 80, hideArchived: true } }), []);
  const tasks = useQuery([], () => call<any[]>("task_list", { filter: {} }), []);
  const projects = useQuery([], () => call<any[]>("project_list", {}), []);
  const editorName = useEditorLabel();
  // ファイル（DEC-20261221-quick-open-files）：開いたときの作業フォルダで、文字を入れてから読む（空欄では出さない）
  const fileTarget = useMemo(() => quickFileTarget(paneTarget(WL.focusedPane(useWorkspace.getState().ws)), useUi.getState().selectedProjectId), []);
  const [filesWanted, setFilesWanted] = useState(false);
  useEffect(() => {
    if (mode === "goto" && q.trim() && fileTarget) setFilesWanted(true);
  }, [mode, q, fileTarget]);
  const files = useQuery([], () => (filesWanted && fileTarget ? call<{ files: ListedFile[]; truncated: boolean }>("file_view_list", { target: fileTarget }) : Promise.resolve(null)), [filesWanted, fileTarget]);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => inputRef.current?.focus(), [mode]);

  const commands = useMemo<PaletteItem[]>(() => {
    const ws = (label: string, keys: string, c: WsCommand, en: string): PaletteItem => ({ label: tr(`ワークスペース: ${label}`, `Workspace: ${label}`), hint: "", en: `workspace ${en}`, keys, run: () => runWsCommand(c) });
    return [
      ws(tr("新しいタブ", "New tab"), "⌘T", "new-tab", "new tab"),
      ws(tr("右に分割", "Split right"), "⌘D", "split-row", "split right vertical"),
      ws(tr("下に分割", "Split down"), "⇧⌘D", "split-col", "split down horizontal"),
      ws(tr("ペインの最大化／戻す", "Maximize / restore pane"), "⇧⌘↩", "zoom", "zoom maximize pane"),
      ws(tr("次のタブ", "Next tab"), "⌃Tab", "next-tab", "next tab"),
      ws(tr("前のタブ", "Previous tab"), "⌃⇧Tab", "prev-tab", "previous tab"),
      ws(tr("タブを左へ移動", "Move tab left"), "", "move-tab-left", "move tab left reorder"),
      ws(tr("タブを右へ移動", "Move tab right"), "", "move-tab-right", "move tab right reorder"),
      {
        label: tr("移動: ページの次のタブ", "Go: Next tab in page"),
        hint: "",
        en: "next page tab inner settings library",
        keys: "⌥⌘]",
        run: () => runWsCommand("next-page-tab"),
      },
      {
        label: tr("移動: ページの前のタブ", "Go: Previous tab in page"),
        hint: "",
        en: "previous page tab inner settings library",
        keys: "⌥⌘[",
        run: () => runWsCommand("prev-page-tab"),
      },
      {
        // パレットが閉じてから押せる物を集める
        label: tr("ヒント: 画面の項目をキーで押す", "Hints: Press an on-screen item by key"),
        hint: "",
        en: "hints link hints click keyboard vimium",
        keys: tr("f ／ ⌘L", "f / ⌘L"),
        run: () => requestAnimationFrame(() => toggleHints()),
      },
      ws(tr("検索", "Find"), "⌘F", "find", "find search in chat terminal"),
      ws(tr("次の対応待ちへ", "Next needing attention"), "⌘J", "next-attention", "next attention approval jump"),
      ws(tr("シェル", "Shell"), "⌥⌘T", "shell", "shell terminal open"),
      ws(
        tr(`エディタ（${editorName}）`, `Editor (${editorName})`),
        "⌥⌘E",
        "editor",
        "editor vim nvim open file エディタ", // i18n-ignore
      ),
      ws(tr("ファイルを表示", "View file"), "", "view-file", "view open file markdown csv pdf image preview"),
      ws(tr("終了済みのペインを閉じる", "Close exited panes"), "", "close-ended", "close ended exited panes"),
      ws(tr("閉じたタブを開き直す", "Reopen closed tab"), "⇧⌘T", "reopen-closed", "reopen closed tab pane undo close restore"),
      ...([
        ["tab", tr("タブ表示", "Tabs"), "tab single view"],
        ["auto", tr("一覧表示（自動）", "Overview (auto)"), "overview arrange auto grid aspect side by side"],
        ["row", tr("一覧表示（横）", "Overview (row)"), "overview arrange horizontal row columns side by side"],
        ["col", tr("一覧表示（縦）", "Overview (column)"), "overview arrange vertical column stack"],
      ] as [WL.Arrange, string, string][]).map(([a, label, en]) => ({ label: tr(`ワークスペース: ${label}`, `Workspace: ${label}`), hint: "", en: `workspace ${en}`, keys: "", run: () => useWorkspace.getState().setArrange(a) })),
      {
        label: tr("ワークスペース: チャット／端末", "Workspace: Chat / terminal"),
        hint: "",
        en: "toggle chat terminal view",
        keys: "⌃`",
        run: () => window.dispatchEvent(new CustomEvent("yoke:toggle-run-view")),
      },
      {
        label: tr("作業: 新しい作業", "Work: New work"),
        hint: tr("ブランチ・タスク・資料", "Branch, task, documents"),
        en: "new work task branch worktree",
        keys: "⌘N",
        run: openNewWorkForSelected,
      },
      { label: tr("表示: サイドメニュー", "View: Side menu"), hint: "", en: "toggle sidebar explorer side menu", keys: "⌘B", run: toggleSidebar },
      { label: tr("表示: アシスタント", "View: Assistant"), hint: "", en: "toggle assistant ai panel chat", keys: "⇧⌘I", run: () => toggleAssistant() },
      ...(WL.isPageScreen(route.screen)
        ? [
            { label: tr("ワークスペース: このページを新しいタブで開く", "Workspace: Open this page in a new tab"), hint: "", en: "workspace open page tab", keys: "", run: () => openViewInWorkspace(WL.pageView(route.screen as WL.PageScreen, route.id), "tab") },
            { label: tr("ワークスペース: このページを右に分割して開く", "Workspace: Open this page split right"), hint: "", en: "workspace open page split right", keys: "", run: () => openViewInWorkspace(WL.pageView(route.screen as WL.PageScreen, route.id), "row") },
          ]
        : []),
      ...(["system", "dark", "light"] as ThemePref[]).map((t) => ({
        label: tr(`配色: ${THEME_LABEL[t]}`, `Appearance: ${THEME_LABEL[t]}`),
        hint: "",
        en: `color scheme theme appearance ${t} dark light`,
        run: () => {
          call("settings_update", { patch: { theme: t } }).catch((e) => useUi.getState().toast("error", errorMessage(e)));
        },
      })),
      ...LANG_PREFS.map((l) => ({
        label: `${tr("言語", "Language")}: ${langPrefLabel(l)}`,
        hint: "",
        en: `language 言語 日本語 english japanese ${l}`, // i18n-ignore
        run: () => {
          call("settings_update", { patch: { language: l } }).catch((e) => useUi.getState().toast("error", errorMessage(e)));
        },
      })),
      ...PALETTE_IDS.map((id) => ({
        label: tr(`デザイン: ${PALETTES[id].label}`, `Theme: ${PALETTES[id].label}`),
        hint: "",
        en: `design palette color theme ${id}`,
        run: () => {
          call("settings_update", { patch: { palette: id } }).catch((e) => useUi.getState().toast("error", errorMessage(e)));
        },
      })),
      {
        label: tr("表示: タイトルバー", "View: Title bar"),
        hint: "",
        en: "toggle title bar window buttons traffic lights chrome hide show",
        run: () => {
          call<any>("settings_get")
            .then((s) => call("settings_update", { patch: { windowTitleBarHidden: s?.windowTitleBarHidden === false } }))
            .catch((e) => useUi.getState().toast("error", errorMessage(e)));
        },
      },
      {
        label: tr("表示: 背景の透過", "View: Background transparency"),
        hint: "",
        en: "toggle window background transparency transparent opacity blur vibrancy",
        run: () => {
          call<any>("settings_get")
            .then((s) => call("settings_update", { patch: { windowTransparent: s?.windowTransparent !== true } }))
            .catch((e) => useUi.getState().toast("error", errorMessage(e)));
        },
      },
      {
        label: tr("移動: サイドメニュー", "Go: Side menu"),
        hint: "",
        en: "focus sidebar explorer",
        keys: "⌘0",
        run: () => {
          if (!useUi.getState().sidebarOpen) toggleSidebar();
          requestAnimationFrame(() => focusExplorer());
        },
      },
      { label: tr("移動: 対応待ち", "Go: Needing attention"), hint: "", en: "inbox attention notifications approval", run: openAttention },
      { label: tr("移動: 戻る", "Go: Back"), hint: "", en: "go back", keys: "⌘[", run: back },
      { label: tr("移動: 進む", "Go: Forward"), hint: "", en: "go forward", keys: "⌘]", run: forward },
      ...nav().map((n, i) => ({ label: `${tr("画面", "Go to")}: ${n.label}`, hint: "", en: `go screen ${n.en}`, keys: `⌃⌘${i + 1}`, go: { screen: n.screen } as Route })),
      { label: tr("画面: スキル", "Go to: Skills"), hint: "", en: "go screen skills", keys: "g s", go: { screen: "skills" } as Route },
      { label: tr("画面: ツール", "Go to: Tools"), hint: "", en: "go screen tools scripts openapi", keys: "g t", go: { screen: "tools" } as Route },
      { label: tr("画面: メモリ", "Go to: Memory"), hint: "", en: "go screen memory", keys: "g m", go: { screen: "knowledge", id: "memory" } as Route },
      { label: tr("画面: プレイブック", "Go to: Playbooks"), hint: "", en: "go screen playbooks steps workflow", keys: "g b", go: { screen: "playbooks" } as Route },
      { label: tr("ヘルプ: キー一覧", "Help: Keyboard shortcuts"), hint: "", en: "help keyboard shortcuts keybindings", keys: "?", run: () => setHelp(true) },
      {
        label: tr(`設定: vim キー${vimKeys ? "オフ" : "オン"}`, `Settings: Turn vim keys ${vimKeys ? "off" : "on"}`),
        hint: "",
        en: "vim keys single key shortcuts toggle",
        run: () => setVimKeys(!vimKeys),
      },
    ];
  }, [back, forward, toggleSidebar, setHelp, vimKeys, setVimKeys, editorName, route]);

  // 開いたときの「最近開いたもの」（開いている間は変えない）
  const recent = useMemo(() => readRecent(), []);
  const gotos = useMemo<PaletteItem[]>(() => {
    const all: PaletteItem[] = [
      ...nav().map((n, i) => ({ label: n.label, hint: tr("画面", "Screen"), en: n.en, keys: `⌃⌘${i + 1}`, go: { screen: n.screen } as Route })),
      ...(sessions.data ?? []).map((s) => ({
        label: sessionLabel(s),
        hint: tr(`セッション・${s.sessionTitle ? `${s.taskTitle}・` : ""}${s.projectName}${s.branch ? `・${s.branch}` : ""}・${ADAPTER[s.adapter]}・${effectiveActivity(s.processState, s.activityState).label}`, `Session · ${s.sessionTitle ? `${s.taskTitle} · ` : ""}${s.projectName}${s.branch ? ` · ${s.branch}` : ""} · ${ADAPTER[s.adapter]} · ${effectiveActivity(s.processState, s.activityState).label}`),
        go: { screen: "session", id: s.runId } as Route,
        runId: s.runId as string,
        fav: !!s.taskFavoriteAt,
      })),
      ...(tasks.data ?? []).map((t) => ({ label: t.title, hint: tr(`タスク・${t.projectName}`, `Task · ${t.projectName}`), go: { screen: "task", id: t.id } as Route, fav: !!t.favoriteAt })),
      ...(projects.data ?? []).map((p) => ({ label: p.displayName, hint: tr("プロジェクト", "Project"), go: { screen: "project", id: p.id } as Route })),
    ];
    // お気に入り（DEC-20261205-favorite-tasks）→ 最近開いたもの（DEC-20261205-quick-open-recents）→ 元の順。お気に入りは補足に「★」を付ける
    return orderByRecent(
      all.map((it) => (it.fav ? { ...it, hint: `★ ${it.hint}` } : it)),
      recent,
    );
  }, [projects.data, tasks.data, sessions.data, recent]);

  const source = mode === "command" ? commands : gotos;
  const results = useMemo(() => {
    if (!q.trim()) return source.slice(0, 80).map((it) => ({ it, hits: [] as number[] }));
    const scored: { it: PaletteItem; hits: number[]; score: number }[] = [];
    for (const it of source) {
      const m = fuzzyMatch(q, it.label);
      if (m) {
        scored.push({ it, hits: m.indices, score: m.score });
        continue;
      }
      // 補足（プロジェクト名・ブランチ等）・英語のキーワードだけに一致したものは後ろに並べる
      const h = fuzzyMatch(q, `${it.label} ${it.hint} ${it.en ?? ""}`);
      if (h) scored.push({ it, hits: [], score: h.score - 1000 });
    }
    // ファイル（DEC-20261221-quick-open-files）。名前に一致したものは画面・セッションと同じ強さで並べる。新しい順は保つ（安定ソート）
    if (mode === "goto") {
      for (const f of files.data?.files ?? []) {
        const m = matchFile(q, f);
        if (!m) continue;
        const { name, dir } = fileParts(f);
        scored.push({ it: { label: name, hint: dir ? tr(`ファイル・${dir}`, `File · ${dir}`) : tr("ファイル", "File"), file: { target: f.target, path: f.path } }, hits: m.hits, score: m.score });
      }
    }
    // 同じ一致の強さなら、お気に入り（DEC-20261205-favorite-tasks）→ 最近開いたもの（DEC-20261205-quick-open-recents）を上に
    const tie = recentTieBreak<PaletteItem>(recent);
    scored.sort((a, b) => b.score - a.score || tie(a.it, b.it));
    return scored.slice(0, 80);
  }, [q, source, recent, mode, files.data]);

  useEffect(() => {
    listRef.current?.querySelector(".palette-item.on")?.scrollIntoView({ block: "nearest" });
  }, [idx]);

  const choose = (it: PaletteItem, split: boolean) => {
    onClose();
    if (it.run) return it.run();
    // ファイルは会話の右に表示する（openFile の置き場所）。⌘Enter は新しいタブ
    if (it.file) return openFileView(it.file.target, it.file.path, split ? { newTab: true } : undefined);
    // ⌘Enter：セッションをフォーカス中のペインの右に分割して開く
    if (split && it.runId) openRunInWorkspace(it.runId, "row");
    if (it.go) navigate(it.go);
  };
  const move = (d: number) => setIdx((i) => Math.max(0, Math.min(results.length - 1, i + d)));
  return (
    <>
      <div className="modal-back palette-back" onMouseDown={onClose} />
      <div className="palette" role="dialog" aria-label={mode === "command" ? tr("コマンドパレット", "Command palette") : tr("クイックオープン", "Quick open")}>
        <div className="palette-prompt">
          <span className="palette-prompt-mark" aria-hidden="true">
            {mode === "command" ? ":" : ">"}
          </span>
          <input
            ref={inputRef}
            value={q}
            aria-label={mode === "command" ? tr("コマンドを検索", "Search commands") : tr("移動先・ファイルを検索", "Search destinations and files")}
            placeholder={mode === "command" ? tr("コマンド", "Commands") : fileTarget ? tr("移動先・ファイル", "Go to, files") : tr("移動先", "Go to")}
            onChange={(e) => {
              const v = e.target.value;
              if (mode === "goto" && q === "" && (v === ">" || v === ":")) setMode("command");
              else setQ(v);
              setIdx(0);
            }}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              const k = e.key;
              if (k === "Escape") {
                e.preventDefault();
                onClose();
              } else if (k === "ArrowDown" || (e.ctrlKey && (k === "n" || k === "j"))) {
                e.preventDefault();
                move(1);
              } else if (k === "ArrowUp" || (e.ctrlKey && (k === "p" || k === "k"))) {
                e.preventDefault();
                move(-1);
              } else if (k === "Enter" && results[idx]) {
                e.preventDefault();
                choose(results[idx].it, e.metaKey);
              } else if (k === "Backspace" && q === "" && mode === "command") {
                e.preventDefault();
                setMode("goto");
              }
            }}
          />
          <span className="palette-count">
            {results.length}/{source.length + (mode === "goto" ? (files.data?.files.length ?? 0) : 0)}
          </span>
        </div>
        <div className="palette-list" ref={listRef} role="listbox">
          {results.length === 0 && <div className="palette-none">{tr("一致なし", "No matches")}</div>}
          {mode === "goto" && files.error && <div className="palette-none">{tr(`ファイルを探せません：${errorMessage(files.error)}`, `Can't search files: ${errorMessage(files.error)}`)}</div>}
          {results.map(({ it, hits }, i) => (
            <div key={i} role="option" aria-selected={i === idx} className={`palette-item ${i === idx ? "on" : ""}`} onMouseMove={() => i !== idx && setIdx(i)} onClick={(e) => choose(it, e.metaKey)}>
              <span className="palette-label ellipsis">
                {splitByIndices(it.label, hits).map((part, k) =>
                  part.hit ? (
                    <mark key={k} className="fz">
                      {part.text}
                    </mark>
                  ) : (
                    <span key={k}>{part.text}</span>
                  ),
                )}
              </span>
              <span className="palette-hint dim small ellipsis">{it.hint}</span>
              {it.keys && <kbd className="palette-keys">{it.keys}</kbd>}
            </div>
          ))}
        </div>
      </div>
    </>
  );
}

/** キー一覧（?）。 */
function KeyHelp({ onClose }: { onClose: () => void }) {
  const vimKeys = useUi((s) => s.vimKeys);
  return (
    <Modal title={tr("キー一覧", "Keyboard shortcuts")} onClose={onClose} wide>
      {!vimKeys && <Pill>{tr("vim キー：オフ", "vim keys: off")}</Pill>}
      <div className="keyhelp">
        {keyHelp().map((g) => (
          <section key={g.group} className="keyhelp-group">
            <h3>{g.group}</h3>
            <table className="keys">
              <tbody>
                {g.items.map((it) => (
                  <tr key={it.keys}>
                    <td className="keyhelp-keys">
                      <kbd>{it.keys}</kbd>
                    </td>
                    <td>{it.label}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        ))}
      </div>
    </Modal>
  );
}

function QuitDialog({ blockers, unsaved, onClose }: { blockers: QuitBlocker[]; unsaved: { label: string; screen: string }[]; onClose: () => void }) {
  const hasDrafts = unsaved.length > 0;
  const t = quitText(blockers, unsaved.length);
  const careful = t.careful;
  return (
    <Modal
      title={t.title}
      onClose={onClose}
      footer={
        <>
          <Button variant={careful ? "primary" : "secondary"} onClick={onClose}>
            {tr("キャンセル", "Cancel")}
          </Button>
          <Button onClick={() => call("window_hide").then(onClose)}>{t.keep}</Button>
          <Button variant="danger" onClick={() => call("app_quit", { confirm: true })}>
            {t.quit}
          </Button>
        </>
      }
    >
      {hasDrafts && (
        <>
          <p>{tr("未保存の編集は失われます。", "Unsaved changes will be lost.")}</p>
          <ul>
            {unsaved.map((u, i) => (
              <li key={i}>
                {u.label} <span className="dim small">{tr(<>（{SCREEN_LABEL[u.screen] ?? u.screen}）</>, <>({SCREEN_LABEL[u.screen] ?? u.screen})</>)}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      {blockers.length > 0 && (
        <>
          {t.leads.map((l) => (
            <p key={l}>{l}</p>
          ))}
          <ul>
            {blockers.map((b) => {
              const x = blockerText(b);
              return (
                <li key={b.id}>
                  {x.name} <span className="dim small">{tr(<>（{x.reason}）</>, <>({x.reason})</>)}</span>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </Modal>
  );
}
