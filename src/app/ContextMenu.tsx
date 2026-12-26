// 右クリックメニュー：WebView標準のメニュー（再読み込みだけ）の代わりに、ワークスペースの操作を出す。
// 入力欄の上では標準のメニュー（コピー・貼り付け）を残す。メニューの項目は限定的なドメイン操作だけ。
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { call, errorMessage } from "../shared/api/ipc";
import { openNewWorkForSelected, useUi } from "./navigation/store";
import { Icon } from "../shared/ui";
import { tr } from "../shared/i18n";
import { jumpToNextAttention, openShellFor, runWsCommand } from "../features/workspace/actions";
import { openFilePicker } from "../features/viewer/filePickerStore";
import { selectionIn } from "../features/terminal/registry";
import { paneMenuAt, type PaneMenuItem } from "../features/workspace/paneMenu";
import { commentMenuAction } from "../features/comments/Comments";
import { useWorkspace } from "../features/workspace/store";
import { currentWindowId, detachTab, returnTabToMain } from "../features/workspace/windows";

const ALL = "__all__";

type Item = { label: string; icon: string; hint?: string; title?: string; run: () => void } | "sep";

/** ターミナルを開くルート：エクスプローラーで選んでいるプロジェクト、なければ登録済みの先頭のプロジェクト */
async function rootTarget(): Promise<string | null> {
  const sel = useUi.getState().selectedProjectId;
  if (sel && sel !== ALL) return `project:${sel}`;
  const list = await call<any[]>("project_list");
  return list[0]?.id ? `project:${list[0].id}` : null;
}

async function openRootTerminal() {
  const ui = useUi.getState();
  try {
    const target = await rootTarget();
    if (!target) return ui.toast("info", tr("先にプロジェクトを登録してください", "Register a project first"));
    await openShellFor(target, "tab");
  } catch (e) {
    ui.toast("error", errorMessage(e));
  }
}

function editable(el: Element | null): boolean {
  return !!el?.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]');
}

const copyItem = (text: string): Item => ({ label: tr("コピー", "Copy"), icon: "copy", hint: "⌘C", run: () => void navigator.clipboard?.writeText(text).catch(() => {}) });

/** タブの上の右クリック：メインでは別ウィンドウへ出し、別ウィンドウではメインへ戻す（DEC-20261218-tab-windows） */
function tabItems(el: Element | null): Item[] {
  const tabId = el?.closest("[data-tab-id]")?.getAttribute("data-tab-id");
  if (!tabId) return [];
  const win = currentWindowId();
  // 閉じたものがあるときだけ出す（DEC-20261223-reopen-closed-tabs）
  const reopen: Item[] = useWorkspace.getState().closed.length > 0 ? [{ label: tr("閉じたタブを開き直す", "Reopen closed tab"), icon: "history", hint: "⇧⌘T", run: () => runWsCommand("reopen-closed") }] : [];
  return win
    ? [{ label: tr("メインのウィンドウに戻す", "Move back to the main window"), icon: "back", run: () => void returnTabToMain(win, tabId) }, ...reopen, "sep"]
    : [{ label: tr("別ウィンドウで開く", "Open in a separate window"), icon: "external", title: tr("このタブを新しいウィンドウへ移します。閉じるとメインのウィンドウに戻ります", "Moves this tab to a new window. Closing the window moves it back to the main window"), run: () => detachTab(tabId) }, ...reopen, "sep"];
}

/** pane：右クリックしたペインの項目（パスなどのコピー・Finder。DEC-20261201-copy-path-branch-session）。comment：選んだ文字にコメントを付ける（DEC-20261204-markdown-comments）。tab：タブの項目 */
function items(selection: string, pane: PaneMenuItem[], comment: (() => void) | null, tab: Item[] = []): Item[] {
  const ui = useUi.getState();
  const list: Item[] = [
    { label: tr("ターミナルを開く（プロジェクトのルート）", "Open terminal (project root)"), icon: "terminal", run: () => void openRootTerminal() },
    { label: tr("新しい作業", "New work"), icon: "plus", hint: "⌘N", run: openNewWorkForSelected },
    { label: tr("ファイルを開く", "Open file"), icon: "folder", run: () => void openFileInRoot() },
    "sep",
    { label: tr("新しいタブ", "New tab"), icon: "plus", hint: "⌘T", run: () => runWsCommand("new-tab") },
    { label: tr("右に分割", "Split right"), icon: "split-row", run: () => runWsCommand("split-row") },
    { label: tr("下に分割", "Split down"), icon: "split-col", run: () => runWsCommand("split-col") },
    "sep",
    { label: tr("次の対応待ちへ", "Next needing attention"), icon: "bell", run: () => void jumpToNextAttention() },
    { label: tr("コマンドパレット", "Command palette"), icon: "search", run: () => ui.setPalette(true, "command") },
    "sep",
  ];
  if (tab.length) list.unshift(...tab);
  if (selection) {
    list.unshift(copyItem(selection), ...(comment ? [{ label: tr("コメント", "Comment"), icon: "comment", run: comment }] : []), "sep");
  }
  if (pane.length) list.push(...pane.map((i): Item => ({ label: i.label, icon: i.icon, title: i.title, run: i.onClick })), "sep");
  list.push({ label: tr("再読み込み", "Reload"), icon: "refresh", run: () => window.location.reload() });
  return list;
}

async function openFileInRoot() {
  const ui = useUi.getState();
  try {
    const target = await rootTarget();
    if (!target) return ui.toast("info", tr("先にプロジェクトを登録してください", "Register a project first"));
    openFilePicker(target);
  } catch (e) {
    ui.toast("error", errorMessage(e));
  }
}

export function ContextMenuHost() {
  const [menu, setMenu] = useState<{ x: number; y: number; items: Item[] } | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onContext = (e: MouseEvent) => {
      const el = e.target instanceof Element ? e.target : null;
      // 入力欄は標準のメニュー（コピー・貼り付け）、モーダルの上では出さない
      if (editable(el) || el?.closest('.modal, [role="dialog"], .palette')) return;
      e.preventDefault();
      // 端末の選択はDOMの選択ではないので、端末に聞く
      const sel = selectionIn(el) || (window.getSelection()?.toString().trim() ?? "");
      setMenu({ x: e.clientX, y: e.clientY, items: items(sel, paneMenuAt(el), commentMenuAction(), tabItems(el)) });
    };
    window.addEventListener("contextmenu", onContext);
    return () => window.removeEventListener("contextmenu", onContext);
  }, []);

  useEffect(() => {
    if (!menu) return;
    const close = (e: Event) => {
      if (e instanceof MouseEvent && e.type === "mousedown" && ref.current?.contains(e.target as Node)) return;
      setMenu(null);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    window.addEventListener("wheel", close, { passive: true });
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("wheel", close);
    };
  }, [menu]);

  // 画面の端で切れないよう、描画後の大きさで位置を直す
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  useEffect(() => {
    if (!menu || !ref.current) return setPos(null);
    const r = ref.current.getBoundingClientRect();
    setPos({ left: Math.max(4, Math.min(menu.x, window.innerWidth - r.width - 4)), top: Math.max(4, Math.min(menu.y, window.innerHeight - r.height - 4)) });
  }, [menu]);
  // 位置が決まって見えるようになってから先頭の項目へフォーカス（隠れている間はフォーカスできず、↑↓が効かなかった）
  useEffect(() => {
    if (pos) ref.current?.querySelector("button")?.focus();
  }, [pos]);

  if (!menu) return null;
  return createPortal(
    <div
      ref={ref}
      role="menu"
      aria-label={tr("メニュー", "Menu")}
      className="menu context-menu"
      style={{ left: pos?.left ?? menu.x, top: pos?.top ?? menu.y, visibility: pos ? "visible" : "hidden" }}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          setMenu(null);
        } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          const buttons = [...e.currentTarget.querySelectorAll("button")];
          const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
          buttons[(i + (e.key === "ArrowDown" ? 1 : -1) + buttons.length) % buttons.length]?.focus();
        } else if (e.key === "Tab") setMenu(null);
      }}
    >
      {menu.items.map((it, i) =>
        it === "sep" ? (
          <div key={i} className="menu-sep" role="separator" />
        ) : (
          <button
            key={i}
            role="menuitem"
            className="menu-item"
            title={it.title}
            onClick={() => {
              setMenu(null);
              it.run();
            }}
          >
            <Icon name={it.icon} size={14} />
            <span className="grow">{it.label}</span>
            {it.hint && <span className="muted">{it.hint}</span>}
          </button>
        ),
      )}
    </div>,
    document.body,
  );
}
