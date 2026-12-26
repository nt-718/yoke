import { useEffect, useState } from "react";
import { openNewWorkForSelected, useUi, type PaletteMode, type Route } from "../navigation/store";
import { focusModeOf, normalKey } from "../../shared/keymap";
import { currentItem, focusEdge, focusExplorer, focusScreenSearch, moveFocus, openFocused } from "../../shared/listnav";
import { wsApply } from "../../features/workspace/store";
import * as WL from "../../features/workspace/layout";
import { runWsCommand } from "../../features/workspace/actions";
import { toggleHints } from "../../features/hints/Hints";
import { toggleAssistant } from "../../features/workspace/panels";
import { nav } from "../navigation/screens";

/** モーダル・パレット・キー一覧が開いている（1文字のショートカットを解釈しない） */
function overlayOpen(): boolean {
  return !!document.querySelector('.modal, .palette, [role="dialog"]');
}

export function useShortcuts() {
  const navigate = useUi((s) => s.navigate);
  const [showcmd, setShowcmd] = useState("");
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
  return showcmd;
}
