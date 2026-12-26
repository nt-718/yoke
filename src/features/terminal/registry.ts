// xtermインスタンスをrun単位で保持する。画面を切り替えてもインスタンスと購読を維持し、CLIを再起動しない。
// 出力はバイト列（UTF-8の分割はxtermが処理）。描画完了ごとにackを返し、Rust側のbounded queueと連動させる。
import { Channel } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { call } from "../../shared/api/ipc";
import { DEFAULT_PALETTE, mix, terminalTheme, type TerminalTheme } from "../../shared/theme/palette";
import { MATCH_LIMIT, type FindOptions } from "../find/match";
import { literalOptionKey } from "./optionKey";
import { tr } from "../../shared/i18n";

export interface TermEntry {
  runId: string;
  term: Terminal;
  fit: FitAddon;
  el: HTMLDivElement;
  attached: boolean;
  attachError: string | null;
  replayed: number;
  detachedReason: string | null;
  listeners: Set<() => void>;
  /** ⌘F を初めて使ったときに作る（DEC-20261201-chat-terminal-search） */
  search: SearchAddon | null;
}

const entries = new Map<string, TermEntry>();
let fontSize = 13;
let fontFamily = "SF Mono, Menlo, Monaco, monospace";
let screenReader = false;
let optionAsMeta = false;

// 端末の配色はアプリのデザイン（palettes.json の ANSI 16色）に合わせる（DEC-20261127-light-and-system-theme・DEC-20261128-color-themes-and-transparency）
let theme: TerminalTheme = terminalTheme(DEFAULT_PALETTE, "dark", false);

/** 端末の配色を切り替える（開いている端末にもすぐ反映する） */
export function setTerminalTheme(t: TerminalTheme) {
  theme = t;
  for (const e of entries.values()) e.term.options.theme = theme;
}

function park(): HTMLElement {
  return document.getElementById("terminal-park")!;
}

function notify(e: TermEntry) {
  for (const l of e.listeners) l();
}

/** 入力の順序を保つ送信キュー（非同期IPCの追い越しを防ぐ）。 */
function makeInputQueue(runId: string) {
  let buffer = "";
  let inflight = false;
  const flush = async () => {
    if (inflight || buffer.length === 0) return;
    inflight = true;
    // 64KiB上限に収まるよう分割
    const chunk = buffer.slice(0, 16000);
    buffer = buffer.slice(chunk.length);
    try {
      await call("session_input", { runId, data: chunk });
    } catch {
      // 終了済みrunへの入力は捨てる（UIは終了状態を表示している）
    } finally {
      inflight = false;
      if (buffer.length) void flush();
    }
  };
  return (data: string) => {
    buffer += data;
    void flush();
  };
}

function makeAcker(runId: string) {
  let pending = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;
  return (n: number) => {
    pending += n;
    if (timer) return;
    timer = setTimeout(() => {
      const bytes = pending;
      pending = 0;
      timer = null;
      call("session_ack", { runId, bytes }).catch(() => {});
    }, 30);
  };
}

export function setTerminalFont(size: number, family: string, reader = false) {
  fontSize = size;
  fontFamily = family;
  screenReader = reader;
  for (const e of entries.values()) {
    e.term.options.fontSize = size;
    e.term.options.fontFamily = family;
    e.term.options.screenReaderMode = reader;
    try {
      e.fit.fit();
    } catch {
      /* 非表示中 */
    }
  }
}

/** ⌥ をメタキー（Esc＋キー）として送る（DEC-20261201-terminal-option-as-meta）。開いている端末にもすぐ反映する */
export function setTerminalOptionAsMeta(v: boolean) {
  optionAsMeta = v;
  for (const e of entries.values()) e.term.options.macOptionIsMeta = v;
}

export function getEntry(runId: string): TermEntry {
  const existing = entries.get(runId);
  if (existing) return existing;
  const el = document.createElement("div");
  el.className = "term-host-inner";
  park().appendChild(el);
  const term = new Terminal({
    allowProposedApi: true,
    fontSize,
    fontFamily,
    scrollback: 10000,
    screenReaderMode: screenReader,
    theme,
    // 背景透過（DEC-20261128-color-themes-and-transparency）のとき端末の背景を透明にできるようにする
    allowTransparency: true,
    cursorBlink: true,
    macOptionIsMeta: optionAsMeta,
    macOptionClickForcesSelection: true,
    rightClickSelectsWord: true,
    // 端末出力中のOSC 8リンクはhttp(s)だけを外部ブラウザで開く（確認ダイアログやwindow.openを使わない）
    linkHandler: {
      activate: (_ev, uri) => {
        if (/^https?:\/\//.test(uri)) call("open_external", { url: uri }).catch(() => {});
      },
      allowNonHttpProtocols: false,
    },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  const uni = new Unicode11Addon();
  term.loadAddon(uni);
  term.unicode.activeVersion = "11";
  term.loadAddon(
    new WebLinksAddon((ev, uri) => {
      ev.preventDefault();
      if (/^https?:\/\//.test(uri)) call("open_external", { url: uri }).catch(() => {});
    }),
  );
  term.open(el);
  // 読み上げ名（xtermの既定は英語の "Terminal input"）
  term.textarea?.setAttribute("aria-label", tr("端末の入力", "Terminal input"));
  const entry: TermEntry = { runId, term, fit, el, attached: false, attachError: null, replayed: 0, detachedReason: null, listeners: new Set(), search: null };
  entries.set(runId, entry);

  const send = makeInputQueue(runId);
  term.onData((d) => send(d));
  term.onBinary((d) => {
    const bytes = Array.from(d, (c) => c.charCodeAt(0) & 0xff);
    call("session_input", { runId, binary: bytes }).catch(() => {});
  });
  // アプリのショートカット（⌘K・⌘T・⌘D・⌘W・⌘1〜9・⌥⌘矢印・⌃Tab等）は端末へ送らず、それ以外のCtrl系は端末へ渡す。
  // ここでfalseを返すとxtermは処理せず、イベントはwindowのハンドラ/ネイティブメニューへ進む。
  term.attachCustomKeyEventHandler((ev) => {
    if (ev.type !== "keydown") return true;
    const literal = literalOptionKey(ev, optionAsMeta);
    if (literal) {
      ev.preventDefault();
      term.input(literal);
      return false;
    }
    if (ev.ctrlKey && !ev.metaKey && ev.key === "Tab") return false;
    // ⌃`：チャット表示／端末表示の切替（DEC-20261126-chat-view）
    if (ev.ctrlKey && !ev.metaKey && (ev.key === "`" || ev.code === "Backquote")) return false;
    if (ev.metaKey) {
      const k = ev.key.toLowerCase();
      if (k === "c" && term.hasSelection()) {
        navigator.clipboard?.writeText(term.getSelection()).catch(() => {});
        return false;
      }
      if (/^Digit[0-9]$/.test(ev.code)) return false;
      if (ev.code === "KeyT" || ev.code === "KeyD" || ev.code === "KeyW" || ev.code === "KeyJ") return false;
      // ⌥⌘E：エディタを開く（⌥Eは記号の入力になるため、キーの位置で判定する）
      if (ev.altKey && ev.code === "KeyE") return false;
      if (ev.altKey && ev.key.startsWith("Arrow")) return false;
      // ⌥⌘[ ⌥⌘]：ページの中のタブ（DEC-20261206-keyboard-only-operation。⌥で記号になるため、キーの位置で判定する。JISの ] は Backslash の位置）
      if (ev.altKey && ["BracketLeft", "BracketRight", "Backslash"].includes(ev.code)) return false;
      // ⌘L：ヒント（DEC-20261206-keyboard-only-operation）
      if (ev.code === "KeyL") return false;
      // ⌘P・⇧⌘P（クイックオープン／コマンド）・⌘B（エクスプローラー）もアプリ側で扱う（DEC-20261126-editor-style-controls）
      if (["k", "f", ",", "w", "q", "t", "d", "j", "p", "b", "n", "[", "]", "{", "}", "enter"].includes(k)) return false;
    }
    return true;
  });
  let resizeTimer: ReturnType<typeof setTimeout> | null = null;
  term.onResize(({ rows, cols }) => {
    if (resizeTimer) clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => call("session_resize", { runId, rows, cols }).catch(() => {}), 80);
  });
  attach(entry);
  return entry;
}

function attach(entry: TermEntry) {
  const ack = makeAcker(entry.runId);
  const ch = new Channel<ArrayBuffer | number[]>();
  ch.onmessage = (msg) => {
    const buf = msg instanceof ArrayBuffer ? new Uint8Array(msg) : Uint8Array.from(msg as number[]);
    if (buf.length < 8) return;
    const payload = buf.subarray(8);
    entry.term.write(payload, () => ack(payload.length));
  };
  call<{ replayedBytes: number; exited: boolean }>("session_attach", { runId: entry.runId, onOutput: ch })
    .then((info) => {
      entry.attached = true;
      entry.attachError = null;
      entry.replayed = info.replayedBytes;
      entry.detachedReason = null;
      notify(entry);
    })
    .catch((e) => {
      entry.attached = false;
      entry.attachError = String(e?.message ?? e);
      notify(entry);
    });
}

/** 表示側の応答停止で送信が止まった場合などに再購読する（直近の出力を再送。完全な画面復元ではない）。 */
export function reattach(runId: string) {
  const e = entries.get(runId);
  if (!e) return;
  e.term.reset();
  attach(e);
}

export function markDetached(runId: string, reason: string) {
  const e = entries.get(runId);
  if (!e) return;
  e.detachedReason = reason;
  notify(e);
}

export function mount(runId: string, host: HTMLElement, autoFocus = false): TermEntry {
  const e = getEntry(runId);
  host.appendChild(e.el);
  requestAnimationFrame(() => {
    try {
      e.fit.fit();
    } catch {
      /* noop */
    }
    // 分割表示では、フォーカス中のペインの端末だけがキー入力を受け取る
    if (autoFocus) e.term.focus();
  });
  return e;
}

export function unmount(runId: string) {
  const e = entries.get(runId);
  if (!e) return;
  park().appendChild(e.el);
}

export function refit(runId: string) {
  const e = entries.get(runId);
  if (!e) return;
  try {
    e.fit.fit();
  } catch {
    /* noop */
  }
}

export function focus(runId: string) {
  entries.get(runId)?.term.focus();
}

/** detach=false：別のウィンドウへ渡すとき（DEC-20261218-tab-windows）。購読は渡した先が付け直すので、ここでは外さない */
export function dispose(runId: string, detach = true) {
  const e = entries.get(runId);
  if (!e) return;
  if (detach) call("session_detach", { runId }).catch(() => {});
  e.term.dispose();
  e.el.remove();
  entries.delete(runId);
}

// ---- ⌘F の検索（DEC-20261201-chat-terminal-search） ----

function searchAddon(runId: string): SearchAddon | null {
  const e = entries.get(runId);
  if (!e) return null;
  if (!e.search) {
    e.search = new SearchAddon({ highlightLimit: MATCH_LIMIT });
    e.term.loadAddon(e.search);
  }
  return e.search;
}

/** 一致を探して移る。fresh：語を変えたとき（選択を外して、いちばん下から探す） */
export function search(runId: string, query: string, opts: FindOptions, dir: 1 | -1, fresh: boolean) {
  const a = searchAddon(runId);
  if (!a) return;
  if (fresh) entries.get(runId)?.term.clearSelection();
  // 背景は透過のことがあるので、重ねる色は配色の地の色（cursorAccent）から作る。#RRGGBB だけが使える
  const match = mix(theme.cursorAccent, theme.yellow, 0.32);
  const active = mix(theme.cursorAccent, theme.yellow, 0.6);
  const options = {
    caseSensitive: opts.caseSensitive,
    regex: opts.regex,
    decorations: { matchBackground: match, matchOverviewRuler: match, activeMatchBackground: active, activeMatchBorder: theme.yellow, activeMatchColorOverviewRuler: active },
  };
  if (dir === 1) a.findNext(query, options);
  else a.findPrevious(query, options);
}

/** 強調を消す（選択は残すので、そのまま ⌘C で写せる） */
export function endSearch(runId: string) {
  entries.get(runId)?.search?.clearDecorations();
}

export function onSearchResults(runId: string, f: (index: number, count: number) => void): () => void {
  const d = searchAddon(runId)?.onDidChangeResults((r) => f(r.resultIndex, r.resultCount));
  return () => d?.dispose();
}

/** その要素を含む端末で選んでいる文字（端末の外・未選択なら空） */
export function selectionIn(el: Element | null): string {
  if (!el) return "";
  for (const e of entries.values()) if (e.el.contains(el)) return e.term.getSelection().trim();
  return "";
}

export function hasEntry(runId: string) {
  return entries.has(runId);
}
