// ペインのヘッダー操作（⋯ メニュー・最大化・閉じる）。外部アプリ・分割は ⋯ に入れる。閉じてもCLIは停止しない。
// 狭いペインでは、操作を「⋯」メニューにまとめてタスク名・ブランチの表示幅を確保する（DEC-20261202-consistent-workspace-background）。
import { labels, tr } from "../../shared/i18n";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Icon } from "../../shared/ui";
import * as L from "./layout";
import { wsApply } from "./store";
import { openEditorFor, openShellBeside, requestClosePanes } from "./actions";
import { useEditorLabel } from "./editorName";
import { openFilePicker } from "../viewer/filePickerStore";
import { usePaneMenu, type PaneMenuEntry, type PaneMenuItem } from "./paneMenu";

export type { PaneMenuItem } from "./paneMenu";

export interface PaneCtx {
  tabId: string;
  paneId: string;
  focused: boolean;
  /** 一覧表示またはタブ内に複数のペインがある */
  multi: boolean;
  /** 表示モードに関係なく、ペインの幅が640px以下 */
  compact: boolean;
  zoomed: boolean;
}

const KIND_LABEL: Record<string, string> = labels(() => ({ editor: tr("エディタ", "Editor"), terminal: tr("ターミナル", "Terminal"), finder: "Finder" })); // Finder はアプリの名前なので訳さない（DEC-20261213-consistent-terms）

/** 作業フォルダ（または変更ファイル）を許可リストの外部アプリで開く。target は "run:<id>" / "project:<id>" / "worktree:<id>"。 */
export function OpenInMenu({ target, path, compact, label }: { target: string; path?: string; compact?: boolean; label?: string }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["settings"], () => call<any>("external_apps"), []);
  // メニューは body へ描く（表の枠の横スクロール・ペインの端で切れないように）。pos があれば開いている
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const open = pos !== null;
  const setOpen = (v: boolean) => {
    if (!v) return setPos(null);
    const r = (ref.current?.querySelector(".openin-caret") ?? ref.current)?.getBoundingClientRect();
    if (r) setPos({ top: Math.min(r.bottom + 4, window.innerHeight - 220), left: Math.max(4, Math.min(r.right - 210, window.innerWidth - 214)) });
  };
  const ref = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const h = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node) && !menu.current?.contains(e.target as Node)) setPos(null);
    };
    const k = (e: KeyboardEvent) => e.key === "Escape" && setPos(null);
    const close = () => setPos(null);
    window.addEventListener("mousedown", h);
    window.addEventListener("keydown", k);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", h);
      window.removeEventListener("keydown", k);
      window.removeEventListener("resize", close);
    };
  }, [open]);
  const apps: any[] = (q.data?.apps ?? []).filter((a: any) => a.available);
  const def = apps.find((a) => a.id === q.data?.defaultEditor);
  const run = async (app: string) => {
    setOpen(false);
    try {
      await call("open_in_app", { target, app, kind: null, path: path ?? null });
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  return (
    <div className="openin" ref={ref}>
      <button
        className="iconbtn openin-main"
        title={def ? tr(`${def.label}で開く（${path ? path : "作業フォルダ"}）`, `Open in ${def.label} (${path ? path : "working folder"})`) : tr("外部アプリで開く", "Open in an external app")}
        onClick={() => (def ? run(def.id) : setOpen(true))}
      >
        <Icon name="external" size={14} />
        {!compact && <span>{label ?? (def ? def.label : tr("開く", "Open"))}</span>}
      </button>
      <button className="iconbtn openin-caret" aria-label={tr("開くアプリを選ぶ", "Choose an app to open with")} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="chevron" size={12} />
      </button>
      {pos && createPortal(
        <div ref={menu} className="menu view-open-menu" role="menu" style={{ top: pos.top, left: pos.left }}>
          {(["editor", "terminal", "finder"] as const).map((kind) => {
            const list = apps.filter((a) => a.kind === kind);
            if (list.length === 0) return null;
            return (
              <div key={kind}>
                <div className="menu-head">{KIND_LABEL[kind]}</div>
                {list.map((a) => (
                  <button key={a.id} role="menuitem" className="menu-item" onClick={() => run(a.id)}>
                    {a.label}
                    {(a.id === q.data?.defaultEditor || a.id === q.data?.defaultTerminal) && <span className="dim small">{tr("既定", "Default")}</span>}
                  </button>
                ))}
              </div>
            );
          })}
          {apps.length === 0 && <div className="menu-head">{tr("アプリなし", "No apps")}</div>}
        </div>,
        document.body,
      )}
    </div>
  );
}

/** ペインのヘッダーで切れないよう、bodyへ描画するメニュー。 */
export function PaneMenu({ items, label = tr("ペインの操作", "Pane actions"), icon = "more", onOpen, className }: { items: PaneMenuEntry[]; label?: string; /** ボタンのアイコン（既定は「⋯」） */ icon?: string; /** 開くとき（項目の元を読み直す） */ onOpen?: () => void; className?: string }) {
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!pos) return;
    menu.current?.querySelector("button")?.focus();
    const close = (e: MouseEvent) => {
      if (!button.current?.contains(e.target as Node) && !menu.current?.contains(e.target as Node)) setPos(null);
    };
    const resize = () => setPos(null);
    window.addEventListener("mousedown", close);
    window.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("resize", resize);
    };
  }, [pos]);
  const count = items.filter((i) => i !== "sep").length;
  return (
    <>
      <button
        ref={button}
        className={`iconbtn ${className ?? ""}`}
        title={label}
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={!!pos}
        onClick={(e) => {
          e.stopPropagation();
          const r = e.currentTarget.getBoundingClientRect();
          const h = Math.min(count * 30 + 20, window.innerHeight - 8);
          if (!pos) onOpen?.();
          setPos(pos ? null : { top: Math.max(4, Math.min(r.bottom + 4, window.innerHeight - h - 4)), left: Math.max(4, Math.min(r.right - 240, window.innerWidth - 244)) });
        }}
      >
        <Icon name={icon} size={icon === "more" ? 14 : 12} />
      </button>
      {pos &&
        createPortal(
          <div
            ref={menu}
            role="menu"
            aria-label={label}
            className="menu view-open-menu pane-menu"
            style={{ top: pos.top, left: pos.left }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                setPos(null);
                button.current?.focus();
              } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                const buttons = [...e.currentTarget.querySelectorAll("button")];
                const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
                buttons[(i + (e.key === "ArrowDown" ? 1 : -1) + buttons.length) % buttons.length]?.focus();
              } else if (e.key === "Tab") setPos(null);
            }}
          >
            {items.map((it, i) =>
              it === "sep" ? (
                <div key={`sep${i}`} className="menu-sep" role="separator" />
              ) : (
                <button
                  key={it.label}
                  role="menuitem"
                  className={`menu-item ${it.danger ? "menu-danger" : ""}`}
                  title={it.title}
                  onClick={() => {
                    setPos(null);
                    it.onClick();
                  }}
                >
                  <Icon name={it.icon} size={14} />
                  <span className="grow">{it.label}</span>
                  {it.hint && <span className="dim small">{it.hint}</span>}
                </button>
              ),
            )}
          </div>,
          document.body,
        )}
    </>
  );
}

/**
 * ペインのヘッダー操作。呼び出し元の操作（extra）・シェル・エディタ・分割は「⋯」メニューへまとめる。
 * 外部アプリはメニューにだけ入れる（見出しの「↗ Cursor」ボタンは DEC-20261205-remove-cursor-button で外した）。
 */
export function PaneTools({ ctx, target, shellButton = true, extra = [], copy = [], closeButton = true }: { ctx: PaneCtx; target?: string; shellButton?: boolean; extra?: PaneMenuItem[]; /** パスなどのコピー（右クリックにも出す） */ copy?: PaneMenuItem[]; /** 閉じるボタン（false でも ⌘W・タブの × で閉じられる） */ closeButton?: boolean }) {
  const toast = useUi((s) => s.toast);
  const apps = useQuery(["settings"], () => (target ? call<any>("external_apps") : Promise.resolve(null)), [!!target]);
  const editorName = useEditorLabel();
  // 右に開く。同じタブに同じフォルダのシェルがあればそこへ移る（DEC-20261212-shell-beside-chat）
  const openShell = (fresh = false) => {
    wsApply((ws) => L.focusPane(ws, ctx.tabId, ctx.paneId));
    if (target) void openShellBeside(target, { fresh });
  };
  const openEditor = () => {
    wsApply((ws) => L.focusPane(ws, ctx.tabId, ctx.paneId));
    if (target) void openEditorFor(target, "row");
  };
  const splitRow = () => wsApply((ws) => L.splitPane(ws, ctx.tabId, ctx.paneId, "row", null));
  const splitCol = () => wsApply((ws) => L.splitPane(ws, ctx.tabId, ctx.paneId, "col", null));
  const zoom = (
    <button
      className="iconbtn"
      title={ctx.zoomed ? tr("元に戻す (⇧⌘↩)", "Restore (⇧⌘↩)") : tr("最大化 (⇧⌘↩)", "Maximize (⇧⌘↩)")}
      aria-label={ctx.zoomed ? tr("元に戻す", "Restore") : tr("最大化", "Maximize")}
      onClick={() => wsApply((ws) => L.toggleZoom(L.focusPane(ws, ctx.tabId, ctx.paneId)))}
    >
      <Icon name={ctx.zoomed ? "minimize" : "maximize"} size={14} />
    </button>
  );
  const close = (
    <button className="iconbtn" title={tr("ペインを閉じる (⌘W)。エージェントのセッションは停止しません（シェルは終了します）", "Close pane (⌘W). Agent sessions keep running (shells exit)")} aria-label={tr("ペインを閉じる", "Close pane")} onClick={() => void requestClosePanes(ctx.tabId, [ctx.paneId])}>
      <Icon name="close" size={14} />
    </button>
  );
  const list: any[] = (apps.data?.apps ?? []).filter((a: any) => a.available);
  const openWith = (app: string) => call("open_in_app", { target, app, kind: null, path: null }).catch((e) => toast("error", errorMessage(e)));
  // 作業フォルダを外部アプリで開く項目。幅が変わってもメニューの内容は揃える。
  // 以前の「▾」はヘッダー行（overflow: hidden）の中に描いたため切れて見えなかった。メニューへまとめる
  const order = { editor: 0, terminal: 1, finder: 2 } as Record<string, number>;
  const openIn: PaneMenuItem[] = target
    ? list
        .sort((a, b) => (order[a.kind] ?? 9) - (order[b.kind] ?? 9))
        .map((a: any) => ({ label: a.label, icon: "external", onClick: () => void openWith(a.id) }))
    : [];
  const items: PaneMenuEntry[] = [
    ...extra,
    ...(extra.length ? (["sep"] as const) : []),
    ...(target && shellButton
      ? [
          { label: tr("シェル", "Shell"), icon: "terminal", hint: "⌥⌘T", title: tr("右に開きます。このタブに同じフォルダのシェルがあれば、そこへ移ります", "Opens on the right. If this tab already has a shell in the same folder, goes there"), onClick: () => openShell() },
          { label: tr("新しいシェル", "New shell"), icon: "plus", onClick: () => openShell(true) },
          { label: editorName, icon: "code", hint: "⌥⌘E", onClick: openEditor },
        ]
      : []),
    ...(target ? [{ label: tr("ファイル", "File"), icon: "eye", onClick: () => openFilePicker(target) }] : []),
    ...openIn,
    ...(copy.length ? (["sep"] as const) : []),
    ...copy,
    ...(target || copy.length ? (["sep"] as const) : []),
    { label: tr("右に分割", "Split right"), icon: "split-row", hint: "⌘D", onClick: splitRow },
    { label: tr("下に分割", "Split down"), icon: "split-col", hint: "⇧⌘D", onClick: splitCol },
  ];
  const finder = list.find((a: any) => a.kind === "finder");
  usePaneMenu(ctx.paneId, [...copy, ...(target && finder ? [{ label: tr("Finderで表示", "Show in Finder"), icon: "external", onClick: () => void openWith(finder.id) }] : [])]);
  // ヘッダーには「⋯」・最大化（分割時）・閉じるだけを並べる（DEC-20261127-less-screen-duplication・DEC-20261205-remove-cursor-button）
  return (
    <div className="pane-tools">
      <PaneMenu items={items} />
      {(ctx.multi || ctx.zoomed) && zoom}
      {closeButton && close}
    </div>
  );
}
