import { useNotifications } from "../shared/notifications/store";
// タブの別ウィンドウ（DEC-20261218-tab-windows）の画面。サイドメニュー・ステータス行は出さず、タブとペインだけを出す。
// 中身はメインから受け取り、変わるたびにメインへ送る（保存はメイン。windows.ts）。
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useUi } from "./navigation/store";
import { call } from "../shared/api/ipc";
import { useQuery } from "../shared/api/useQuery";
import { parseLangPref, setLang } from "../shared/i18n";
import { appearanceFromSettings, applyAppearanceToDocument, systemPrefersLight } from "../shared/theme/theme";
import { terminalTheme } from "../shared/theme/palette";
import { markDetached, setTerminalFont, setTerminalOptionAsMeta, setTerminalTheme } from "../features/terminal/registry";
import { Workspace } from "../features/workspace/Workspace";
import { useWorkspace, wsApply } from "../features/workspace/store";
import * as WL from "../features/workspace/layout";
import { runWsCommand, type WsCommand } from "../features/workspace/actions";
import { startTabWindow, tabTitleInDom } from "../features/workspace/windows";
import { RenameSessionHost } from "../features/sessions/RenameSession";
import { FilePickerHost } from "../features/viewer/FilePicker";
import { ConfirmHost } from "../shared/confirm";
import { ContextMenuHost } from "./ContextMenu";
import { CommentHost } from "../features/comments/Comments";

export function DetachedApp({ windowId }: { windowId: string }) {
  const { setMode } = useUi();
  const { toasts, dismissToast } = useNotifications();
  const [ready, setReady] = useState(false);
  const info = useQuery(["settings"], () => call("app_info"), []);
  const settings = useQuery(["settings"], () => call("settings_get"), []);

  // メインから中身を受け取り、変わったら送り返す
  useEffect(() => {
    let off: (() => void) | null = null;
    let gone = false;
    startTabWindow(windowId)
      .then((f) => {
        if (gone) f();
        else off = f;
        setReady(true);
      })
      .catch(() => setReady(true));
    return () => {
      gone = true;
      off?.();
    };
  }, [windowId]);

  useEffect(() => {
    if (info.data?.mode) setMode(info.data.mode);
    if (info.data?.lang) setLang(parseLangPref(info.data.lang) === "en" ? "en" : "ja");
  }, [info.data?.mode, info.data?.lang, setMode]);

  // 見た目はメインと同じ設定から（ウィンドウの背景・透過は本体がすべてのウィンドウへ当てる）
  const sd = settings.data;
  useEffect(() => {
    if (!sd) return;
    useUi.getState().setTitleBarHidden(sd.windowTitleBarHidden !== false);
    const apply = () => {
      const a = appearanceFromSettings(sd, systemPrefersLight());
      applyAppearanceToDocument(a);
      setTerminalTheme(terminalTheme(a.palette, a.mode, a.transparency.enabled));
    };
    apply();
    setTerminalFont(Number(sd.terminalFontSize ?? 13), String(sd.terminalFontFamily ?? "SF Mono, Menlo, Monaco, monospace"), Boolean(sd.terminalScreenReader));
    setTerminalOptionAsMeta(sd.terminalOptionAsMeta === true);
    document.documentElement.style.fontSize = `${13 * Number(sd.uiScale ?? 1)}px`;
    document.body.style.zoom = String(Number(sd.uiScale ?? 1));
    const mq = window.matchMedia?.("(prefers-color-scheme: light)");
    mq?.addEventListener("change", apply);
    return () => mq?.removeEventListener("change", apply);
  }, [sd]);

  useEffect(() => {
    const offs = [
      listen("app:mode-changed", () => window.location.reload()),
      listen<{ runId: string; reason: string }>("terminal:detached", (e) => markDetached(e.payload.runId, e.payload.reason)),
      // ネイティブメニュー（⌘T・⌘W 等）は前にあるウィンドウ宛て（to）だけを受ける
      listen<{ action: WsCommand; to?: string }>("menu:workspace", (e) => e.payload.to === windowId && runWsCommand(e.payload.action)),
    ];
    return () => offs.forEach((p) => p.then((f) => f()));
  }, [windowId]);

  // タブの切替キー（メインと同じ：⌃Tab・⌘1〜9・⌥⌘矢印）
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.isComposing || document.querySelector(".modal")) return;
      if (e.ctrlKey && !e.metaKey && !e.altKey && e.key === "Tab") {
        e.preventDefault();
        runWsCommand(e.shiftKey ? "prev-tab" : "next-tab");
        return;
      }
      if (!e.metaKey || e.ctrlKey || e.shiftKey) return;
      const digit = /^Digit([1-9])$/.exec(e.code)?.[1];
      if (digit && !e.altKey) {
        e.preventDefault();
        wsApply((w) => WL.activateIndex(w, Number(digit) - 1));
        return;
      }
      if (e.altKey && e.key.startsWith("Arrow")) {
        const dir = ({ ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" } as const)[e.key as "ArrowLeft"];
        if (dir) {
          e.preventDefault();
          wsApply((w) => WL.focusDirection(w, dir));
        }
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  // ウィンドウの題名は、前に出ているタブの名前（ウィンドウのメニュー・Mission Control に出る）
  const active = useWorkspace((s) => s.ws.active);
  useEffect(() => {
    if (!ready || !active) return;
    const t = setTimeout(() => void getCurrentWindow().setTitle(tabTitleInDom(active)).catch(() => {}), 50);
    return () => clearTimeout(t);
  }, [active, ready]);

  return (
    <div className="app app-detached">
      <main className="main">{ready && <Workspace />}</main>
      <RenameSessionHost />
      <ConfirmHost />
      <FilePickerHost />
      <ContextMenuHost />
      <CommentHost />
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
