import { useEffect, useMemo, useRef, useState } from "react";
import { openNewWorkForSelected, useUi, type PaletteMode, type Route } from "../navigation/store";
import { fuzzyMatch, splitByIndices } from "../../shared/keymap";
import { focusExplorer } from "../../shared/listnav";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { LANG_PREFS, langPrefLabel, tr } from "../../shared/i18n";
import { ADAPTER, effectiveActivity, sessionLabel } from "../../shared/format";
import { THEME_LABEL, type ThemePref } from "../../shared/theme/theme";
import { PALETTE_IDS, PALETTES } from "../../shared/theme/palette";
import { useEditorLabel } from "../../features/workspace/editorName";
import { orderByRecent, readRecent, recentTieBreak } from "../navigation/recent";
import { useWorkspace, openRunInWorkspace } from "../../features/workspace/store";
import * as WL from "../../features/workspace/layout";
import { openFileView, openViewInWorkspace, paneTarget, runWsCommand, type WsCommand } from "../../features/workspace/actions";
import { fileParts, matchFile, quickFileTarget, type ListedFile } from "../../features/viewer/quickFiles";
import { toggleHints } from "../../features/hints/Hints";
import { toggleAssistant } from "../../features/workspace/panels";
import { nav, openAttention } from "../navigation/screens";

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
export function Palette({ initialMode, onClose }: { initialMode: PaletteMode; onClose: () => void }) {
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
